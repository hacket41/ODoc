# Status

Updated 2027-01-01, branch `dev/documenting-agent`.

## Works
Documenting, recall, vault and canvas, git capture with commit authors, Claude Code conversations in a session, coding sessions (`odoc start`
and `stop`, and on the Document page), the desktop app, the `odoc` command line (opens with ODoc lettering),
local and hosted models, dataset export. New vaults go in `~/ODocVault` by default, with notes in
`Projects/<project>/<month>/<date and session>/<category>/`; `odoc vault` and `/where` show
that folder for the current project, and `odoc vault <folder>` changes the vault. The command line and the
Document page list each note as it is written, with its file. History is in
[`docs/milestones`](../milestones/README.md).

## Continue here
1. Try Gemini chat and its rate limits. Documenting a session with a real key worked.
2. Use the desktop app by hand on a real display, the session buttons too (see `desktop.md`).
3. Document more real sessions and tune `DOCUMENT_PROMPT` (see `agent_core.md`).
4. Tool calls in chat: search the vault, read files.

## Not tested yet
- Documenting a session that has Claude Code conversations, with a real model.
- Hosted providers other than Gemini with a real key.
- The folder picker through a desktop portal.
- Opening notes and the canvas in Obsidian.
- The Document page listing notes as they are written, on a real display.
