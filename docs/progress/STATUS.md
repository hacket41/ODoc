# Status

Updated 2026-12-27, branch `dev/documenting-agent` (merged into `main` as PR #1).

## Works
Documenting, recall, vault and canvas, git capture, coding sessions (`odoc start`
and `stop`, and on the Document page), the desktop app, the `odoc` command line (opens with ODoc lettering),
local and hosted models, dataset export. New vaults go in `~/ODocVault` by default, with notes in
`<project>/<date and session>/<category>/`. History is in
[`docs/milestones`](../milestones/README.md).

## Continue here
1. Try Gemini chat and its rate limits. Documenting a session with a real key worked.
2. Use the desktop app by hand on a real display, the session buttons too (see `desktop.md`).
3. Document more real sessions and tune `DOCUMENT_PROMPT` (see `agent_core.md`).
4. Tool calls in chat: search the vault, read files.

## Not tested yet
- Hosted providers other than Gemini with a real key.
- The folder picker through a desktop portal.
- Opening notes and the canvas in Obsidian.
