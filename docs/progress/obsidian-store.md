# obsidian-store

`vault`: `NoteStore` on disk. `index`: index pages. `canvas`: mind map canvas.
`writer`: file writing. `layout`: where a note goes,
`Projects/<project>/<month>/<session>/<category>/<title>.md` (`month_folder` gives a
project's folder for a date), and finding notes at any depth. `write_note` returns the file it wrote.

## Rules
- Generated pages carry `odoc: index`, canvas items have `odoc:` ids, unknown
  frontmatter is kept. Everything else belongs to the user.
- Write with `writer::write_file`.
- A note read from disk keeps its place (`Note::file`); only new notes are placed.
- `init` moves notes from the earlier layouts, flat `<category>/<title>.md` and
  `<project>/<dated session>/<category>/<title>.md` (`layout::earlier_place`), and
  never replaces a file. A note anywhere else was put there by the user and stays.

## State
Done and tested. The demo vault's 10 notes moved under `Projects/` unchanged, on a
copy. Not yet opened in Obsidian itself.
