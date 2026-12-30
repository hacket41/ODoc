# 09 Notes shown as they are written, under Projects

2026-12-30

## What changed
- While a session is documented, the command line and the Document page list each
  note as it is written: its kind, title, whether it is new, and its file. The busy
  line says what is happening: reading the session, writing notes, updating the indexes.
- Notes go in `Projects/<project>/<month>/<session>/<category>/<title>.md`, as in
  `Projects/todo-demo/2026-12/2026-12-24 Fix todo load/Coding Errors/Off by one.md`.
  The top of the vault holds only `Projects`, the index pages and the mind map.
- `init` moves notes from `<project>/<dated session>/<category>/` into `Projects/`, and
  removes the folders that are left empty. Only the place changes, never the text.
- `Agent::document` takes a channel for `Progress`; `NoteStore::write_note` returns
  the file it wrote.

## Why
Documenting took minutes with only a timer to look at. Project folders sat beside
ODoc's own pages at the top of the vault, and a busy project's sessions piled up in
one folder.

## Checked
Tests in `agent_core` (progress order), `obsidian-store` (layout, moving both earlier
layouts, user folders left alone) and `cli` (the note line). By hand: on a copy of the
demo vault all 10 notes moved under `Projects/todo-demo/2026-12/` unchanged; `odoc
document` against a stand-in service listed 4 notes as they were written, in a
terminal and in a pipe.

## Left
- Try the Document page on a real display.
- Open the moved vault in Obsidian.
