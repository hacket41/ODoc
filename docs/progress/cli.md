# cli

The `odoc` program. `main`: arguments. `session`: the conversation, and what
arguments and slash commands share. `commands`: the slash commands. `editor`: the
input line. `banner`: the lettering at the start. `answer`: shows an answer while it comes in. `render`: Markdown to the
terminal. `setup`: lists and fields.

## Rules
- A new slash command goes in `COMMANDS` and in `run`. Help, completion and the list
  under the prompt follow from it.
- `render` prints a row for good once it can't change. The test compares every way a
  reply can be cut into pieces; keep it passing.
- Text from models and files must not reach the terminal with control codes in it.
- In a pipe: no colours, no questions, only the result on standard output.
- Don't use crossterm's `EventStream`. When dropped it cuts short the next question
  for the cursor position, and the prompt lands on top of the text.
- Only the terminal's sixteen colours, so it fits any theme.

## State
- A conversation opens with large ODoc lettering in cyan, or the name in one line
  when the terminal is narrower than 36 columns.
- Documenting lists each note as it is written, with its file below it, above the
  busy line (`answer::steps`); in a pipe the same lines, without colours.
- `odoc vault` and `/where` show the vault and the month folder where notes of the
  current project go; `odoc vault <folder>` and `/vault` change the vault for good.
- `start` and `stop`, as commands and slash commands, document a coding session.
  `stop` closes it only once notes are written.
- Driven in a pseudo-terminal against a stand-in service: first start, questions with
  files, stop, save, project, model and key selection, pipes.
- With `qwen3:4b` on a CPU, a question was stopped after four minutes of reasoning.
- The model can't use tools: it does not read files by itself, run commands or edit
  code. It sees what you type, `@files` and the notes that match.
