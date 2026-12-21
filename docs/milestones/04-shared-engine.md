# 04 Shared engine and provider registry

2026-12-21

## What changed
- New crate `engine`: settings, API keys, the list of providers and the agent
  built from them. The desktop app and the command line both use it.
- Google Gemini is the provider for new users, on a model from its free tier.
  Settings that use Ollama are carried over and stay on Ollama.
- A provider is an entry in a list. Users can add their own in the settings file.
- `llm-hosted` has one file for each kind of API, behind the `Dialect` trait.
- A busy service (429, 5xx) is asked again twice before it counts as an error.

## Why
Ollama was a special case in every place that dealt with models, and the command
line had its own way to find a model. Adding a provider meant changing all of them.

Gemini 4 models no longer have "flash" in their names. The old rule for a first
model would have picked a previous generation.

## Checked
- Tests with stand-in servers for both dialects, retries and old settings files.
- Which Gemini models are free: ai.google.dev/gemini-api/docs/pricing, 2026-12-21.

## Left
- Try Gemini with a real key.
