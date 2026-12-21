# llm-ollama and llm-hosted

- `llm-ollama`: Ollama's `/api/chat`.
- `llm-hosted`: `provider` lists the services, `client` speaks two protocols:
  OpenAI-style `/chat/completions` (Gemini, Groq, OpenRouter, OpenAI, custom) and
  Anthropic `/messages`.

## Rules
- Hosted requests leave out `temperature`; many models refuse it.
- Keys go in the `Authorization` header only, never in errors or logs, never over
  plain http to another computer. Redirects are off.
- A model that refuses the JSON schema is asked again in words.
- Provider `id`s are stored in the user's settings: never change one.
- Ollama gets `think: false` for documents: 9m40s became 41 s on a CPU.

## State
- Both are tested against stand-in servers; Ollama also with `qwen3:4b`.
- Not tried with a real key: any hosted provider.
- Not tried: `think: false` on an Ollama model without thinking.
- Ollama's own cloud is left out: its docs say it has no structured output.
