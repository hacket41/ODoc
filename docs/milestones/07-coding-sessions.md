# 07 Coding sessions

2026-12-24

## What changed
- `odoc start` and `odoc stop`, and `/start` and `/stop`, document one coding session:
  the commits and changes from the start to now, and how long it lasted.
- The Document page has "Start session" and "Stop session" for the project in Settings.
- The session is kept in the project's git folder, so the app and `odoc` share it.

## Why
`project` takes the last 24 hours, so work is documented twice or cut off. A session
holds what was done between two moments the user chose.

## Checked
Tests in `tools` and `cli`. By hand in a scratch project against Gemini: start, a
commit and an uncommitted change, `stop --show`, then `stop`, which wrote a summary.

## Left
- Press the desktop buttons on a real display.
- Changes uncommitted at the start count as part of the session.
