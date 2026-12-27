# 08 Notes by project and session

2026-12-24

## What changed
- New vaults go in `~/ODocVault`.
- Notes go in `<project>/<session>/<category>/<title>.md`. The session folder is named
  after the summary, which starts with the date. Work from no project goes in `General`.
- Notes record `project` and `session` in their frontmatter. A note seen again is
  updated where it is, so it stays with the session it was first written in.
- Notes are found at any depth in a category folder, so a vault the user rearranged
  still loads. `init` moves notes from the old flat layout and keeps their text.
- `odoc start .` names the project after its folder; before, it was `.`.

## Why
Four flat folders mix every project and day. One folder per session keeps what was
written together in one place, in date order.

## Checked
Tests in `agent_core` and `obsidian-store`. By hand: the 7 notes of a demo session
moved into `todo-demo/`, then a new session against Gemini wrote its notes into a new
session folder and left a known pattern where it was.

## Left
- Open the vault in Obsidian and check the graph colours and the canvas.
- Moving a note by hand in Obsidian is kept; renaming its category folder is not.
