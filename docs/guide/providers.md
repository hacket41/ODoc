# Model providers

Choose one in Settings, or with `odoc login`.

| Name | Id | Cost |
| --- | --- | --- |
| Google Gemini | `gemini` | Free tier. Google uses what you send there to improve its products |
| Ollama | `ollama` | Free, on your own computer or server |
| Groq | `groq` | Free plan with rate limits |
| OpenRouter | `openrouter` | Models ending in `:free` cost nothing, within a daily limit |
| Anthropic Claude | `anthropic` | Paid by use |
| OpenAI | `openai` | Paid by use |
| Self-hosted or other | `custom` | Any server with an OpenAI-style API |

## Gemini on the free tier
Get a key at [aistudio.google.com/apikey](https://aistudio.google.com/apikey). ODoc
starts on `gemini-helium`, or else `gemini-4-hydrogen` or a Flash model. As of December
2026 `gemini-4-carbon` and `gemini-4-neon` are in the list but not on the free tier; see
[Google's prices](https://ai.google.dev/gemini-api/docs/pricing).

When Gemini is busy ODoc tries again twice by itself. A daily limit only passes with time.

## A server of your own
For vLLM, LM Studio, llama.cpp, a company gateway and the like, choose "Self-hosted or
other" and give its address, usually ending in `/v1`:

```sh
odoc login custom      # http://localhost:8000/v1, and a key if it wants one
```

A key is only sent over https, or to this computer.

For Ollama on another computer, choose Ollama and give that address.

## Your own providers
To keep several servers side by side, add them to
`~/.config/obsidian-agent/config.json`. They then appear in both interfaces:

```json
"providers": [
  {
    "id": "lab",
    "name": "Lab server",
    "url": "http://10.0.0.5:8000/v1"
  },
  {
    "id": "gateway",
    "name": "Company gateway",
    "url": "https://ai.example.com/v1",
    "protocol": "anthropic",
    "needs_key": true,
    "key_env": "GATEWAY_KEY",
    "prefer": ["haiku"]
  }
]
```

| Field | |
| --- | --- |
| `id` | A name of your choice, stored in the settings. Keep it |
| `url` | Without `/chat/completions` or `/messages` |
| `protocol` | `openai` (the default), `anthropic` or `ollama` |
| `needs_key` | Whether to insist on a key |
| `key_env` | Environment variable that can hold the key |
| `prefer` | Parts of model names to start with, best first |

Restart the desktop app after editing the file. To build a provider in for everyone,
see [adding a provider](../architecture/providers.md).
