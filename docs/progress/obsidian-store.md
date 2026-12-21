# obsidian-store

`vault`: `NoteStore` on disk. `index`: index pages. `canvas`: mind map canvas.
`writer`: file writing.

## Rules
- Generated pages carry `odoc: index`, canvas items have `odoc:` ids, unknown
  frontmatter is kept. Everything else belongs to the user.
- Write with `writer::write_file`.

## State
Done and tested. Not yet opened in Obsidian itself.
