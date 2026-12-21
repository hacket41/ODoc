# ODoc

A desktop agent that documents your coding sessions in an Obsidian vault and
learns from your past mistakes. It uses a model on your computer through
[Ollama](https://ollama.com), or a hosted one.

Each session becomes linked notes in four folders:

| Folder | What goes in |
| --- | --- |
| `Coding Patterns` | Patterns you used, and when to use them |
| `Coding Errors` | What went wrong, the cause, the fix and how to prevent it |
| `Things Learned` | What to remember next time |
| `Final Summaries` | What each session was about |

## Start

You need Rust, GTK 4.16 or newer, and either Ollama with a model or an API key:

```sh
ollama pull qwen3:4b   # not needed for a hosted model
cargo run --release -p desktop
```

On first start, type or browse to your vault folder. An existing vault works
too: ODoc adds its own folders and pages and does not replace yours. To see the
vault in Obsidian, choose "Open folder as vault" there once.

## Hosted models

A model on a computer without a strong GPU is slow. In Settings, under AI model,
you can choose a hosted one instead and paste an API key:

| Service | Cost |
| --- | --- |
| Google Gemini | Free tier; Google uses what you send there to improve its products |
| Groq | Free plan with rate limits |
| OpenRouter | Models ending in `:free` cost nothing, within a daily limit |
| Anthropic Claude, OpenAI | Paid by use |
| Other | Any server with an OpenAI-style API |

What you document and ask, with the notes that match, is then sent to that service.
With Ollama on this computer nothing leaves it. Keys are stored unencrypted in
`~/.config/obsidian-agent/keys.json`, which only your user can read.

## Use

- **Document**: paste notes, a log or a diff, or load the recent work of a git
  project (set the project in Settings). Read it over before you send it:
  `.env*`, `*.pem` and `*.key` files are left out, but other secrets are not
  detected.
- **Chat**: ask about your code. Notes that apply are given to the model and
  shown above the answer. A chat can be saved to the vault as notes.
- **Library**: read and search your notes.
- **Mind map**: your notes and their links, in motion. Drag, scroll to zoom, click a note. The same map is kept as
  `ODoc Mind Map.canvas` in the vault. Cards you move there stay put.
- **Training**: your mistakes, most frequent first.

## How it learns

1. Mistakes, lessons and patterns that match a question are added to the prompt.
2. A mistake that comes back is added to its existing note and counted, at most
   once a day. Frequent mistakes rank higher.
3. Training exports `Training/odoc-dataset.jsonl`, a chat dataset for
   fine-tuning tools such as Unsloth or Axolotl. ODoc does not change model
   weights itself.

## Command line

```sh
cargo run -p app -- ~/Documents/Vault qwen3:4b < session.txt
ODOC_PROVIDER=gemini GEMINI_API_KEY=... cargo run -p app -- ~/Documents/Vault <model> < session.txt
```

`OLLAMA_URL` sets another Ollama address.

## Crates

- `agent_core`: notes, recall, the agent and the training dataset
- `llm-ollama`: Ollama client
- `llm-hosted`: hosted services
- `obsidian-store`: vault files, index pages and canvas
- `tools`: reads recent work from git
- `desktop`: GTK app
- `app`: command line
