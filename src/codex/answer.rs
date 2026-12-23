use crate::live::Status;
use crate::transcript::{ANSWER_CHARS, ReverseLines, Transcript, truncate};
use serde_json::Value;
use std::path::Path;

pub(super) fn read(path: &Path, id: &str) -> Transcript {
    let mut t = Transcript {
        path: path.to_owned(),
        title: Some(format!("Thread {}", &id[..8])),
        ..Default::default()
    };
    let Ok(mut file) = std::fs::File::open(path) else {
        return t;
    };
    t.modified_at = file
        .metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|m| m.try_into().ok());
    for line in ReverseLines::new(&mut file) {
        if !line.contains("\"message\"") && !line.contains("\"event_msg\"") {
            continue;
        }
        let Ok(record) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let p = &record["payload"];
        match (record["type"].as_str(), p["type"].as_str()) {
            (Some("event_msg"), Some(kind)) => match kind {
                "task_started" => {
                    t.turn.get_or_insert(Status::Busy);
                }
                "task_complete" => {
                    t.turn.get_or_insert(Status::Idle);
                }
                "turn_aborted" => {
                    t.turn.get_or_insert(Status::Unknown);
                }
                "user_message" if t.last_prompt.is_none() => {
                    t.last_prompt = p["message"].as_str().map(str::to_owned)
                }
                _ => (),
            },
            (Some("response_item"), Some("message")) => {
                if p["role"] == "user" && t.last_prompt.is_none() {
                    t.last_prompt = text(p, true)
                }
                if p["role"] == "assistant"
                    && p["phase"] == "final_answer"
                    && (p["status"].is_null() || p["status"] == "completed")
                    && t.last_answer.is_none()
                {
                    t.last_answer = text(p, false).map(|s| truncate(&s, ANSWER_CHARS))
                }
            }
            _ => (),
        }
        if t.turn.is_some() && t.last_answer.is_some() && t.last_prompt.is_some() {
            break;
        }
    }
    t
}

fn text(p: &Value, user: bool) -> Option<String> {
    let kinds = &p["internal_chat_message_metadata_passthrough"]["content_item_kinds"];
    let result = p["content"]
        .as_array()?
        .iter()
        .enumerate()
        .filter_map(|(i, b)| {
            let text = b["text"].as_str()?.trim();
            if user {
                if b["type"] != "input_text" {
                    return None;
                }
                if let Some(kind) = kinds[i].as_str() {
                    if kind != "user.text" {
                        return None;
                    }
                } else if [
                    "# AGENTS.md instructions",
                    "<environment_context>",
                    "<turn_aborted>",
                    "<subagent_notification>",
                    "<permissions instructions>",
                    "<skill>",
                ]
                .iter()
                .any(|prefix| text.starts_with(prefix))
                {
                    return None;
                }
            } else if b["type"] != "output_text" {
                return None;
            }
            (!text.is_empty()).then_some(text)
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    (!result.is_empty()).then_some(result)
}

#[test]
fn preview_during_another_turn() {
    use serde_json::json;
    use std::fs;
    let path = std::env::temp_dir().join(format!(
        "claustro-answer-{}",
        jiff::Timestamp::now().as_nanosecond()
    ));
    let answer = json!({"type":"response_item","payload":{"role":"assistant","type":"message","phase":"final_answer","status":"completed","content":[{"type":"output_text","text":"é".repeat(6100)}]}});
    let mut rows = vec![
        answer.clone(),
        answer,
        json!({"type":"event_msg","payload":{"type":"task_started"}}),
        json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"request"},{"type":"input_text","text":"context"}],"internal_chat_message_metadata_passthrough":{"content_item_kinds":["user.text","agents_md.instructions"]}}}),
        json!({"type":"response_item","payload":{"type":"message","role":"assistant","phase":"commentary","content":[{"type":"output_text","text":"progress"}]}}),
    ];
    for status in [Status::Busy, Status::Unknown] {
        fs::write(
            &path,
            rows.iter()
                .map(Value::to_string)
                .collect::<Vec<_>>()
                .join("\n")
                + "\n{\"type\":",
        )
        .unwrap();
        let t = read(&path, "12345678");
        assert_eq!(t.last_prompt.as_deref(), Some("request"));
        assert_eq!(t.last_answer, Some("é".repeat(6000) + "…"));
        assert_eq!(t.turn, Some(status));
        rows.push(json!({"type":"event_msg","payload":{"type":"turn_aborted"}}));
    }
    fs::remove_file(&path).unwrap();
    assert!(read(&path, "12345678").last_answer.is_none());
}
