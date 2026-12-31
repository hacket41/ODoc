# agent_core

- `note`: Markdown in and out. `agent`: document and chat. `recall`: ranking.
  `plain`: removes emojis. `training`: JSONL export. `ports`: `LlmClient`, `NoteStore`.

## Rules
- A note's title is its file name and link target: always use `clean_title`.
- Note sections use `## `; headings from the model are demoted to `### `.
- `schema()` must keep `additionalProperties: false`; hosted services refuse it otherwise.
- In `memory_block` the heading is the title alone: models copy the whole line.
- `document` takes the project from the `# Project <name>` heading of captured work;
  `place` gives a session's new notes that project and the summary's title.
- `DOCUMENT_PROMPT` says the material can hold a coding agent's conversation and
  commit authors: notes say who did what, and failed tools and corrections are mistakes.
- `document` sends `Progress` (reading, writing, each note written, indexing) on a
  channel. Sending never fails the work: nobody has to listen.

## State
- Tried `qwen3:4b` on a CPU with one sample session, about 50 s per run. It holds
  a known mistake and a new one.
- Repeats are counted when the title matches; `known_mistake` also accepts a title
  with " (...)" or " - ..." added. A reworded title still becomes a new note.
- With the current prompt the model recorded both errors in all 3 runs. That is one
  session only; try others.
