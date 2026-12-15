# From the repo root: cargo build --release && assets/demo/setup.sh && vhs assets/demo/demo.tape && assets/demo/setup.sh down
Output assets/demo/demo.gif

Set Shell "bash"
Set FontSize 15
Set Width 1280
Set Height 720
Set Padding 18
Set Margin 24
Set MarginFill "#7C8597"
Set WindowBar Colorful
Set BorderRadius 10
Set Theme "Catppuccin Mocha"
Set TypingSpeed 60ms
Set Framerate 24

Hide
Type "source .tmp/demo-sandbox/env.sh && clear"
Enter
Sleep 500ms
Show

Type "claustro"
Sleep 400ms
Enter
Sleep 2s

# Walk the Live list
Down
Sleep 900ms
Down
Sleep 1.2s

# Save the webhook session with a note
Type "s"
Sleep 600ms
Type "read before writing the migration"
Sleep 500ms
Enter
Sleep 1.5s

# Park it: save, kill the (placeholder) process, close its pane
Type "K"
Sleep 1.5s
Type "y"
Sleep 2s

# Saved tab: the note and the last answer
Tab
Sleep 1.2s
Up
Sleep 2.5s
PageDown
Sleep 3s

Type "q"
Sleep 300ms
