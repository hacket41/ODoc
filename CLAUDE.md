# ODoc

Desktop agent (Rust, GTK4, Ollama) that documents coding sessions as linked notes
in an Obsidian vault and recalls past mistakes. See `README.md` for usage.

## Crates
- `agent_core`: `note` (Markdown in and out), `agent` (document, chat), `recall`
  (ranking), `training` (JSONL export), `ports` (`LlmClient`, `NoteStore` traits)
- `llm-ollama`: `LlmClient` over Ollama's `/api/chat`
- `obsidian-store`: `NoteStore` on disk, index pages, mind map canvas
- `tools`: `project` reads recent git work; the other modules are empty stubs
- `desktop`: GTK app. `app.rs` shared state and async bridge, `theme.rs` palettes and
  backdrop, `ui/` one file per page, `style/app.css`
- `app`: command line, reads a session from stdin

## Commands
```sh
cargo run -p desktop
cargo run -p app -- <vault-folder> <model> < session.txt
cargo test --workspace
cargo clippy --workspace --all-targets
```

## Rules
- `agent_core` depends on no other crate here; reach models and disk through `ports`.
- Never overwrite what the user wrote: generated pages carry `odoc: index`, canvas
  items have `odoc:` ids, unknown frontmatter is kept. Write with `writer::write_file`.
- A note's title is its file name and link target: always use `clean_title`.
- Note sections use `## `; headings from the model are demoted to `### `.
- Never block the GTK thread: use `app::spawn` with `finish`, and `run_job` for model calls.
- Don't hold a `RefCell` borrow across `update_config`, `emit` or an `.await`.
- Colours come from the palettes in `theme.rs`: dark brown and black, or cream.
  Check both modes.
- Add a test for each change to notes, recall, vault files or the canvas.

## Commits
- Commit after every major change, as `type:message`, for example
  `refactor:remove GPUI migrate to GTK`. Types: feat, fix, refactor, docs, chore.
- Tests pass before each commit. Work on a branch, not on `main`.
- Update Status below in the same commit as the major change.

## Status
Updated 2026-12-21, branch `dev/documenting-agent` (not merged or pushed).
- Done: documenting, recall, vault and canvas, git capture, all GTK pages, dataset
  export, command line.
- Checked by mouse in a headless GTK session, dark and light: mind map (drag, pan,
  zoom, fit, filters, open a note) and the folder picker (GTK's own dialog, not the
  desktop portal's).
- Replies cut off at the token limit are reported (`llm-ollama`), tested with a
  stand-in server only.
- Not tested yet: a real Ollama model, the folder picker through a desktop portal,
  opening notes and the canvas in Obsidian.
- Next: try a real model (`qwen3:4b` or `qwen3:8b`) and tune the prompts in
  `agent.rs`. After that, fill or remove the empty stubs in `tools`.
