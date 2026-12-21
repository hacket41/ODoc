# llm-ollama and llm-hosted

- `llm-ollama`: Ollama's `/api/chat`.
- `llm-hosted`: `client` does the talking; `openai` and `anthropic` are the two
  kinds of API, behind the `Dialect` trait. The list of services is in `engine`.

## Rules
- Hosted requests leave out `temperature`; many models refuse it.
- Keys go in the `Authorization` header only, never in errors or logs, never over
  plain http to another computer. Redirects are off.
- A model that refuses the JSON schema is asked again in words.
- Gemini answers 400, not 401, to a wrong key.
- Ollama gets `think: false` for documents: 9m40s became 41 s on a CPU. Not in chat:
  there `qwen3:4b` ignores it and reasons aloud in the answer.

## State
- Both are tested against stand-in servers; Ollama also with `qwen3:4b`.
- Not tried with a real key: any hosted provider.
- Chat with `qwen3:4b` on a CPU is too slow to use: it writes 11 tokens a second and
  reasons first, over four minutes for a question of one line.
- Not tried: `think: false` on an Ollama model without thinking.
- Ollama's own cloud is left out: its docs say it has no structured output.
