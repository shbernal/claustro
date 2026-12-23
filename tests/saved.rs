use claustro::live::Key;
use std::path::PathBuf;

use claustro::live::{Kind, LiveSession, Status};
use claustro::saved::{self, Candidate, State, Store};
use claustro::transcript::Transcript;
use jiff::Timestamp;

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("claustro-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn ts(secs: i64) -> Timestamp {
    Timestamp::from_second(secs).unwrap()
}

fn live(id: &str, name: &str) -> LiveSession {
    LiveSession {
        writer: None,
        pid: 100,
        key: Key::claude(id),
        name: name.to_owned(),
        cwd: PathBuf::from("/tmp/project"),
        kind: Kind::Interactive,
        status: Status::Idle,
        started_at: ts(1_790_000_000),
        active_at: ts(1_790_000_000),
        version: None,
        host: None,
        pane: None,
        transcript: Some(Transcript {
            title: Some("A title".to_owned()),
            last_answer: Some("The answer.".to_owned()),
            ..Transcript::default()
        }),
    }
}

#[test]
fn round_trip_and_update() {
    let dir = TempDir::new("round-trip");
    let mut store = Store::load(&dir.0).unwrap();
    assert!(store.entries.is_empty());
    store.save(
        &live("aaaa-1", "alpha"),
        Some("check\nthis".to_owned()),
        ts(10),
    );
    store.write().unwrap();

    let mut store = Store::load(&dir.0).unwrap();
    let entry = store.get(&Key::claude("aaaa-1")).unwrap();
    assert_eq!(entry.note, "check\nthis");
    assert_eq!(entry.title.as_deref(), Some("A title"));
    assert_eq!(entry.saved_at, ts(10));

    // Saving again updates the note but keeps the save time.
    store.save(&live("aaaa-1", "alpha"), Some("done".to_owned()), ts(20));
    store.save(&live("aaaa-1", "alpha"), None, ts(30));
    assert_eq!(store.entries.len(), 1);
    let entry = store.get(&Key::claude("aaaa-1")).unwrap();
    assert_eq!(
        (entry.note.as_str(), entry.saved_at, entry.updated_at),
        ("done", ts(10), ts(30))
    );

    assert!(store.unsave(&Key::claude("aaaa-1")).is_some());
    store.write().unwrap();
    assert!(Store::load(&dir.0).unwrap().entries.is_empty());
}

#[test]
fn write_is_atomic_and_leaves_no_temp_file() {
    let dir = TempDir::new("atomic");
    let mut store = Store::load(&dir.0).unwrap();
    store.save(&live("aaaa-1", "alpha"), None, ts(10));
    store.write().unwrap();
    let files: Vec<String> = std::fs::read_dir(&dir.0)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(files, ["saved.json"]);
}

#[test]
fn unparsable_store_is_reported_not_overwritten() {
    let dir = TempDir::new("broken");
    std::fs::create_dir_all(&dir.0).unwrap();
    std::fs::write(dir.0.join("saved.json"), "{ broken").unwrap();
    let error = Store::load(&dir.0).unwrap_err();
    assert!(format!("{error:#}").contains("does not parse"), "{error:#}");
    assert_eq!(
        std::fs::read_to_string(dir.0.join("saved.json")).unwrap(),
        "{ broken"
    );
}

#[test]
fn derived_states() {
    let dir = TempDir::new("states");
    let mut store = Store::load(&dir.0).unwrap();
    store.save(&live("run-1", "running"), None, ts(30));
    store.save(&live("park-1", "parked"), None, ts(20));
    store.save(&live("gone-1", "gone"), None, ts(10));
    let running = [live("run-1", "running")];
    let views = saved::views(&store.entries, &running, &[], |id| {
        (id.session_id == "park-1").then(Transcript::default)
    });
    let states: Vec<(&str, State)> = views
        .iter()
        .map(|v| (v.entry.name.as_str(), v.state))
        .collect();
    assert_eq!(
        states,
        [
            ("running", State::Running),
            ("parked", State::Parked),
            ("gone", State::Gone)
        ]
    );
    assert!(views[0].live.is_some());
    assert_eq!(
        views[0].transcript.as_ref().unwrap().last_answer.as_deref(),
        Some("The answer.")
    );
}

#[test]
fn resolution() {
    let keys = ["abc123", "abd456", "xyz789"].map(Key::claude);
    let c = |key, name, pid| Candidate { key, name, pid };
    let candidates = [
        c(&keys[0], "web-1", Some(41)),
        c(&keys[1], "web-1", Some(42)),
        c(&keys[2], "api", None),
    ];
    assert_eq!(saved::resolve("abd456", &candidates).unwrap(), 1);
    assert_eq!(saved::resolve("42", &candidates).unwrap(), 1);
    assert_eq!(saved::resolve("api", &candidates).unwrap(), 2);
    assert_eq!(saved::resolve("abc", &candidates).unwrap(), 0);

    let error = saved::resolve("web-1", &candidates)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("ambiguous") && error.contains("abc123") && error.contains("abd456"),
        "{error}"
    );
    let error = saved::resolve("ab", &candidates).unwrap_err().to_string();
    assert!(error.contains("ambiguous"), "{error}");
    assert!(saved::resolve("nope", &candidates).is_err());
}

#[test]
fn saved_names_follow_the_running_session() {
    let dir = TempDir::new("follow-names");
    let mut store = Store::load(&dir.0).unwrap();
    store.save(&live("aaaa-1", "alpha-35"), None, ts(10));
    store.save(&live("bbbb-2", "bravo-01"), None, ts(10));

    assert!(!store.follow_names(&[live("aaaa-1", "alpha-35")]));
    assert!(store.follow_names(&[live("aaaa-1", "alpha-b9")]));
    assert_eq!(store.get(&Key::claude("aaaa-1")).unwrap().name, "alpha-b9");
    assert_eq!(
        store.get(&Key::claude("aaaa-1")).unwrap().updated_at,
        ts(10)
    );
    assert_eq!(store.get(&Key::claude("bbbb-2")).unwrap().name, "bravo-01");
}

#[test]
fn adopts_a_saved_list_from_the_old_directory_once() {
    let root = std::env::temp_dir().join(format!("claustro-adopt-{}", std::process::id()));
    let (legacy, dir) = (root.join("old"), root.join("new"));
    std::fs::create_dir_all(&legacy).unwrap();
    std::fs::write(legacy.join("saved.json"), "{\"entries\": []}").unwrap();
    assert_eq!(
        saved::adopt(&legacy, &dir).unwrap(),
        Some(legacy.join("saved.json"))
    );
    assert!(dir.join("saved.json").is_file());
    assert!(!legacy.exists());
    assert_eq!(saved::adopt(&legacy, &dir).unwrap(), None);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn legacy_and_same_id_across_providers() {
    let dir = TempDir::new("providers");
    let mut store = Store::load(&dir.0).unwrap();
    let mut session = live("abc123", "same");
    store.save(&session, Some("first".into()), ts(1));
    store.write().unwrap();
    let mut json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&store.path).unwrap()).unwrap();
    json["entries"][0]
        .as_object_mut()
        .unwrap()
        .remove("provider");
    std::fs::write(&store.path, json.to_string()).unwrap();
    let mut store = Store::load(&dir.0).unwrap();
    session.key.provider = claustro::live::Provider::Codex;
    store.save(&session, None, ts(2));
    store.set_note(&session.key, "second".into(), ts(3));
    store.write().unwrap();
    let store = Store::load(&dir.0).unwrap();
    assert_eq!(store.get(&Key::claude("abc123")).unwrap().note, "first");
    assert_eq!(store.get(&session.key).unwrap().note, "second");
    let candidates: Vec<_> = store
        .entries
        .iter()
        .map(|e| Candidate {
            key: &e.key,
            name: &e.name,
            pid: None,
        })
        .collect();
    for q in ["same", "abc", "abc123"] {
        assert!(saved::resolve(q, &candidates).is_err())
    }
    assert_eq!(saved::resolve("codex:abc", &candidates).unwrap(), 1);
}
