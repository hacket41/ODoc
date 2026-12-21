# 06 The `odoc` command line

2026-12-21

## What changed
- `odoc` starts a conversation in the terminal: slash commands with a list that
  narrows down while you type, Tab completion, history, `@file` to add a file, and
  answers that are formatted while they come in. Esc stops them.
- `odoc -p`, `document`, `project`, `notes`, `open` and others for one-off use and
  scripts.
- Settings, keys, vault and notes are the ones of the desktop app.
- It replaces the `app` crate. `app <vault> <model> < session.txt` is now
  `odoc document --vault <vault> --model <model> < session.txt`.
- The empty files in `tools` are gone.

## Why
The old command line could only document a session, and was set up apart from the
desktop app.

## Checked
In a pseudo-terminal against a stand-in service; a wrong key against the real Gemini.
With `qwen3:4b` on a CPU a question had no answer after four minutes: the model reasons
first.

## Left
- Tool calls, so that the model can search the vault and read files by itself.
