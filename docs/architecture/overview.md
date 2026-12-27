# How the crates fit together

```
 desktop (GTK)     cli (terminal)
        \            /
         \          /
           engine            settings, keys, providers, pacing
         /    |     \
 llm-hosted   |   llm-ollama     talk to models   (LlmClient)
         \    |     /
          \   |    /  obsidian-store   the vault   (NoteStore)
           agent_core        notes, recall, prompts, the agent
```

`tools` stands apart: it reads git projects and files as material for the agent.

- `agent_core` depends on nothing else here. It reaches models through the
  `LlmClient` trait and disk through `NoteStore`, both in `ports.rs`.
- `engine` puts the parts together. `Settings::agent()` gives a ready agent, or
  says what is missing.
- The interfaces only show things and ask `engine`. They share one settings file:
  each change reads it again first, and the desktop app looks at it again when
  its window is activated.

## Files outside the repository

| File | What |
| --- | --- |
| `~/.config/obsidian-agent/config.json` | Settings |
| `~/.config/obsidian-agent/keys.json` | API keys, readable by the user only |
| The vault | Notes. See the rules in `docs/progress/obsidian-store.md` |
