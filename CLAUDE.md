# ODoc

Desktop app (Rust, GTK4) and command line that document coding sessions as linked notes in an
Obsidian vault and recall past mistakes. Models run on Ollama or at a hosted
provider. See `README.md` for usage.

## Where to look
Start with `docs/progress/STATUS.md`: what is done, what is next. Then read only
the file for the folder you are changing.

| Folder | Progress and notes |
| --- | --- |
| `crates/agent_core` | `docs/progress/agent_core.md` |
| `crates/engine` | `docs/progress/engine.md` |
| `crates/llm-ollama`, `crates/llm-hosted` | `docs/progress/llm.md` |
| `crates/obsidian-store` | `docs/progress/obsidian-store.md` |
| `crates/tools` | `docs/progress/tools.md` |
| `crates/desktop` | `docs/progress/desktop.md` |
| `crates/cli` | `docs/progress/cli.md` |

## Commands
```sh
cargo run -p desktop
cargo run -p cli                      # the `odoc` command line
cargo test --workspace
cargo clippy --workspace --all-targets
```

## Rules everywhere
- `agent_core` depends on no other crate here; reach models and disk through `ports`.
- Never overwrite what the user wrote in the vault.
- No emojis or picture glyphs in the interface, notes or docs.
- Add a test for each change to notes, recall, vault files, the canvas or a model client.

## Commits
- Commit after every major change, as `type:message`, for example
  `refactor:remove GPUI migrate to GTK`. Types: feat, fix, refactor, docs, chore.
- Tests pass before each commit. Work on a branch, not on `main`. Don't push.
- Commits, pushes and pull requests carry only the user's name (`git config user.name`).
  No `Co-Authored-By` trailer, no "Generated with" line, no other author or committer.
  The hooks in `.githooks/` enforce this; in a fresh clone run
  `git config core.hooksPath .githooks`.
- In the same commit, update `STATUS.md` and the file of the folder you changed.
  Keep them short: replace what is out of date instead of adding to it.
- A significant change also gets a file in `docs/milestones/`. `docs/README.md` says
  what goes where.
