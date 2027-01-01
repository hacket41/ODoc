# Command line

`odoc` uses the settings and the vault of the desktop app. On first start it asks for a
vault folder and a model.

## Conversation

```sh
odoc
```

| Type | |
| --- | --- |
| A question | Notes that match are given to the model and named above the answer |
| `@src/main.rs` | Adds that file to the question. Up to 60 kB, text only, no `.env*`, `*.pem` or `*.key` |
| `/` | Lists the commands. The start of a name is enough: `/mi` runs `/mistakes` |

| Key | |
| --- | --- |
| Tab | Completes commands, note titles after `/open`, and paths |
| Alt+Enter, Ctrl+J | New line |
| Up, Ctrl+R | Earlier questions |
| Esc, Ctrl+C | Stops an answer |
| Ctrl+D | Leaves |

| Command | |
| --- | --- |
| `/save` | Turns the conversation into notes |
| `/document <file>` | Turns a file into notes |
| `/start [folder]` | Begins a coding session in a git project, the current folder if none is named |
| `/stop [folder]` | Turns the work since `/start` into notes and ends the session. Asks first |
| `/project [folder]` | Turns the last day of git work into notes. Asks first, and can show what would be sent |
| `/notes [words]` | Lists or searches notes |
| `/open <title>` | Shows a note. Part of the title is enough |
| `/mistakes` | Past mistakes, most frequent first |
| `/model [name]` | Chooses a model |
| `/login [provider]` | Chooses a provider and sets its key |
| `/vault [folder]` | Uses another vault |
| `/where [folder]` | Shows the vault and the folder where notes of the project go |
| `/export` | Saves the notes as a dataset for fine-tuning |
| `/status` | Shows the settings in use |
| `/new` | Starts a new conversation |
| `/exit` | Leaves |

The model sees what you type, the files you add and the notes that match. It does not
read other files, run commands or change your code.

## Coding sessions

```sh
odoc start              # in the project, before you code
odoc stop               # after: commits and changes since start become notes
odoc stop --show        # prints what would be sent, sends nothing, keeps the session
```

A session is kept in the project's `.git` folder, not among its files, and lasts
until it is stopped, across restarts. The desktop app shows and stops the same
session. If you say no when asked, or stop the answer, the session keeps running.
Changes that were already uncommitted at the start are counted as part of it.

What is sent: the commits, each with its author, the changes and the new files, and,
when you code with Claude Code, its conversations in the project during the session.
From those it keeps what you asked, what the agent said, the tools it ran and the ones
that failed, each cut short. Its reasoning and the output of tools that worked are left
out, and so is anything that looks like a key or token. `odoc project` does the same
for the last day.

## One-off use

```sh
odoc -p "question"               # answers and stops
git diff | odoc -p "any mistakes I made before?"
odoc document session.txt        # or pipe text in
odoc project ~/code/thing        # --show prints the material and sends nothing
odoc notes tokio mutex
odoc open "Mutex held across await"
odoc mistakes
odoc models
odoc status
odoc vault                       # the vault and where this project's notes go
odoc vault ~/OtherVault          # use another vault from now on
```

In a pipe there are no colours and no questions, and errors go to standard error with
exit code 1. `odoc project` then sends without asking.

Long material is cut to its start and end, 32 000 characters in all.

## Another vault, provider or model for one run

```sh
odoc --vault ~/other --provider ollama --model qwen3:4b
```

These don't change your settings. In the environment:

| Variable | |
| --- | --- |
| `ODOC_PROVIDER`, `ODOC_MODEL` | As the options |
| `GEMINI_API_KEY`, `GROQ_API_KEY`, `OPENROUTER_API_KEY`, `ANTHROPIC_API_KEY`, `OPENAI_API_KEY`, `ODOC_API_KEY` | Keys. A saved key wins |
| `OLLAMA_URL`, `ODOC_API_URL` | Address of Ollama, and of "Self-hosted or other" |
| `NO_COLOR` | No colours |
