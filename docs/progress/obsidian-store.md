# obsidian-store

`vault`: `NoteStore` on disk. `index`: index pages. `canvas`: mind map canvas.
`writer`: file writing. `layout`: where a note goes,
`<project>/<session>/<category>/<title>.md`, and finding notes at any depth.

## Rules
- Generated pages carry `odoc: index`, canvas items have `odoc:` ids, unknown
  frontmatter is kept. Everything else belongs to the user.
- Write with `writer::write_file`.
- A note read from disk keeps its place (`Note::file`); only new notes are placed.
- `init` moves notes from the old flat `<category>/<title>.md` and never replaces a file.

## State
Done and tested. Not yet opened in Obsidian itself.
