# ODoc

A desktop agent that documents your coding sessions in an Obsidian vault and
learns from your past mistakes. It runs on local models through
[Ollama](https://ollama.com).

Each session becomes linked notes in four folders:

| Folder | What goes in |
| --- | --- |
| `Coding Patterns` | Patterns you used, and when to use them |
| `Coding Errors` | What went wrong, the cause, the fix and how to prevent it |
| `Things Learned` | What to remember next time |
| `Final Summaries` | What each session was about |

## Start

You need Rust, GTK 4.16 or newer, and Ollama with a model:

```sh
ollama pull qwen3:8b
cargo run --release -p desktop
```

On first start, type or browse to your vault folder. An existing vault works
too: ODoc adds its own folders and pages and does not replace yours. To see the
vault in Obsidian, choose "Open folder as vault" there once.

## Use

- **Document**: paste notes, a log or a diff, or load the recent work of a git
  project (set the project in Settings). Read it over before you send it:
  `.env*`, `*.pem` and `*.key` files are left out, but other secrets are not
  detected.
- **Chat**: ask about your code. Notes that apply are given to the model and
  shown above the answer. A chat can be saved to the vault as notes.
- **Library**: read and search your notes.
- **Mind map**: your notes and their links. The same map is kept as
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
cargo run -p app -- ~/Documents/Vault qwen3:8b < session.txt
```

`OLLAMA_URL` sets another Ollama address.

## Crates

- `agent_core`: notes, recall, the agent and the training dataset
- `llm-ollama`: Ollama client
- `obsidian-store`: vault files, index pages and canvas
- `tools`: reads recent work from git
- `desktop`: GTK app
- `app`: command line
