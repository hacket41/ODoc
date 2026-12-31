# 10 Coding agent conversations and commit authors

2026-12-31

## What changed
- Captured work names each commit's author: `<hash> <author>: <subject>`, with the
  body and its trailers.
- A session, and `odoc project`, also read the Claude Code conversations held in the
  project over the same time (`tools::agents`): what was asked, what the agent said,
  the tools it ran and the ones that failed. They come after the commits and before
  the diffs.
- Words that look like keys and tokens are left out of the conversations, and so are
  the agent's reasoning and the output of tools that worked.
- The documenting prompt says who did what, and counts failed tools, corrections and
  dropped approaches as mistakes.

## Why
Git shows what changed, not how. Most mistakes happen on the way: a failed build, a
wrong approach, a correction. And with an agent writing code, the notes could not tell
the developer's work from the agent's.

## Checked
Tests in `tools`: authors and trailers in captured work; a conversation read in order,
limited to the project and its subfolders and to the session's time, without reasoning,
meta records, sidechains or tool output that worked, with a key taken out; clipping.
By hand: `odoc project --show` on this repo put this conversation between the commits
and the diffs.

## Left
- Document such a session with a real model and read the notes.
- Logs of other agents.
