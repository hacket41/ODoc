# Documentation

| Folder | For | What is in it |
| --- | --- | --- |
| [`guide/`](guide) | Users | How to use the [desktop app](guide/desktop.md), the [command line](guide/cli.md) and the [model providers](guide/providers.md) |
| [`architecture/`](architecture) | Developers | [How the crates fit together](architecture/overview.md), and [how to add a provider](architecture/providers.md) |
| [`development/`](development) | Developers | [Building, testing and measuring](development/testing.md) |
| [`progress/`](progress) | Developers | [What is done and what is next](progress/STATUS.md), and notes for each crate |
| [`milestones/`](milestones) | Everyone | [What changed, when and why](milestones/README.md), one file for each milestone |

## Keeping it up to date

- A significant change gets a milestone file, in the same commit. Milestones are
  history: add new ones, leave old ones as they are.
- `progress/` describes the present. Replace what is out of date instead of
  adding to it.
- What a user sees goes in `guide/`, and in the main `README.md` if it is basic.
