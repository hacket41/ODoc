# tools

Material for the agent. `project` reads recent git work, or the work of a coding
session, `files` the files named with an @ in a question.

## Rules
- Both leave out `.env*`, `*.pem` and `*.key`; `files` also follows links to check.
- A session is the file `odoc-session` in the git folder (`git rev-parse --git-path`):
  the start time and HEAD. It goes by the time when that commit is gone.

## State
Done and tested. If chat gets tool calls, they belong here.
