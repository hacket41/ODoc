# ODoc

ODoc documents your coding sessions as linked notes in an
[Obsidian](https://obsidian.md) vault, and brings your past mistakes back before
you repeat them. Use it as a desktop app, in the terminal, or both: they share the
same settings and notes.

Each session gets a folder under its project and month, named with the date and
what the session did, and its notes go in four folders inside it. While notes are
written, ODoc lists each one with its file.

```
ODocVault/
  Projects/
    todo-demo/
      2026-12/
        2026-12-24 Fix todo load and 1-based done/
          Coding Errors/Off-by-one indexing in done.md
          Coding Patterns/  Things Learned/  Final Summaries/
    General/      work from no project: pasted text, chats
  ODoc Home.md    with a page for each category, and the mind map canvas
```


| Folder | What goes in |
| --- | --- |
| `Coding Patterns` | Patterns you used, and when to use them |
| `Coding Errors` | What went wrong, the cause, the fix and how to prevent it |
| `Things Learned` | What to remember next time |
| `Final Summaries` | What each session was about |

## Install

You need [Rust](https://rustup.rs), and for the desktop app GTK 4.16 or newer:

| System | GTK |
| --- | --- |
| Arch | `sudo pacman -S gtk4` |
| Fedora | `sudo dnf install gtk4-devel` |
| Debian, Ubuntu | `sudo apt install libgtk-4-dev` (Ubuntu 24.10, Debian 13 or newer) |

Then, in this folder:

```sh
cargo install --path crates/cli        # the command `odoc`
cargo install --path crates/desktop    # the command `odoc-desktop`
```

Both land in `~/.cargo/bin`, which has to be in your `PATH`. To try them without
installing, use `cargo run --release -p desktop` and `cargo run --release -p cli`.

Obsidian itself is only needed to look at the vault there. Choose "Open folder as
vault" once and pick your vault folder.

## Choose a model

ODoc needs a model to write notes and answer questions. Reading and searching notes
works without one.

**Google Gemini, free.** This is where new users start.

1. Get a key at [aistudio.google.com/apikey](https://aistudio.google.com/apikey).
2. Paste it on the first start of the desktop app, or run `odoc login gemini`.

ODoc then starts on `gemini-helium`, which is on the free tier. The free tier has
rate limits, and Google uses what you send there to improve its products.

**On your own computer.** Install [Ollama](https://ollama.com), then:

```sh
ollama pull qwen3:4b
odoc login ollama
```

Nothing leaves your computer then. Without a strong graphics card it is slow. On a
laptop processor `qwen3:4b` documents a session in about a minute, but reasons for
minutes before it answers a question in chat.

Groq, OpenRouter, Anthropic, OpenAI and your own servers work too: see
[model providers](docs/guide/providers.md).

> With a hosted model, what you document and ask is sent to that service, together
> with the notes that match.

## Desktop app

```sh
odoc-desktop
```

On first start, choose the vault folder (`~/ODocVault` unless you pick another) and
paste a key. Notes are plain Markdown files, one per note. An existing vault is fine:
ODoc adds its own folders and pages and does not replace yours.

- **Chat**: ask about your code. Notes that apply are shown above the answer.
- **Document**: paste a log, a diff or notes, or load the recent work of a git
  project, and turn it into notes. "Start session" before you code and "Stop
  session" after documents only what you did in between.
- **Library**: read and search your notes.
- **Mind map**: your notes and how they are linked.
- **Mistakes**: what went wrong before, most frequent first.
- **Settings**: model, theme, fonts, text size, vault and project.

More in the [desktop guide](docs/guide/desktop.md).

## Command line

```sh
odoc
```

starts a conversation. Type a question, `/` for commands, or `@` and a path to add a
file:

```
> why does @src/main.rs hang after the lock?

  From your vault: Mutex held across await
  ...

> /save
```

To document a coding session, start one in the project before you code and stop
it when you are done:

```sh
cd ~/code/thing
odoc start                     # remembers where the project is now
# ... code and commit as usual, in any editor ...
odoc stop                      # turns everything since start into notes
```

`/start` and `/stop` do the same inside `odoc`, and the desktop app sees the same
session.

For one-off use and scripts:

```sh
odoc -p "how did I fix the timezone bug?"
cargo test 2>&1 | odoc -p "what went wrong?"
odoc document session.txt      # turn a file into notes
odoc project                   # turn today's git work into notes
odoc notes tokio               # search
odoc vault                     # where this project's notes are written
odoc vault ~/OtherVault        # write notes to another vault from now on
odoc --help
```

More in the [command line guide](docs/guide/cli.md).

## Settings

| File | What |
| --- | --- |
| `~/.config/obsidian-agent/config.json` | Settings |
| `~/.config/obsidian-agent/keys.json` | API keys, not encrypted, readable only by you |
| `~/.config/obsidian-agent/history.txt` | What you typed in `odoc`, readable only by you |

A key can also come from the environment, such as `GEMINI_API_KEY`.

## Before you send something

Git work leaves out `.env*`, `*.pem` and `*.key` files, and `@` refuses them. Claude Code
conversations in the project are read from `~/.claude/projects`, with words that look like
keys or tokens taken out. Other secrets are not detected, so read the material over
(`odoc stop --show`) before you send it to a hosted service.

## How it learns

1. Mistakes, lessons and patterns that match a question are given to the model.
2. A mistake that comes back is added to its existing note and counted, at most once a
   day. Frequent mistakes rank higher.
3. "Export dataset", or `odoc export`, saves your notes as `Training/odoc-dataset.jsonl`
   for fine-tuning tools such as Unsloth or Axolotl. ODoc does not train models itself.

## When something is wrong

| Message | What to do |
| --- | --- |
| did not accept the API key | Make a new key and set it again: Settings, or `odoc login` |
| the limit is reached | Wait a little, or choose another model. Free tiers have daily limits too |
| can't reach Ollama | Start it with `ollama serve` |
| the model ran out of room | Document a shorter text, or use a larger model |
| Obsidian could not be opened | Open the vault folder in Obsidian once |

## Development

Start with [the documentation](docs/README.md): how the crates fit together, how to add
a provider, how to test, and what has changed.

```sh
cargo test --workspace
```
