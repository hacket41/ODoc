# tools

Material for the agent. `project` reads recent git work, or the work of a coding
session, `agents` the Claude Code conversations in the project over the same time,
`files` the files named with an @ in a question.

## Rules
- Both leave out `.env*`, `*.pem` and `*.key`; `files` also follows links to check.
- A session is the file `odoc-session` in the git folder (`git rev-parse --git-path`):
  the start time and HEAD. It goes by the time when that commit is gone.
- Name a project with `project::name`, which works from the full path, so `.` works too.
- Commits are given as `<hash> <author>: <subject>`, with their body and trailers, so
  notes can say who did the work.

- `agents` reads `$CLAUDE_CONFIG_DIR/projects` or `~/.claude/projects`, in the folder
  named after the project's path and its subfolders, and keeps only records whose `cwd`
  is in the project. Prompts, replies, tool runs and failed tools; no reasoning, no
  output of tools that worked. Words like keys and tokens become `[secret]`. At most
  12 000 characters, the start and end kept. It goes after the commits, before the diffs,
  so the clipping in `agent_core` keeps it.

## State
Done and tested; `agents` also tried on this repo's own log. Only Claude Code is read;
other agents' logs would go in `agents` too. If chat gets tool calls, they belong here.
