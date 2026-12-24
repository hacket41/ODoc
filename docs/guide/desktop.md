# Desktop app

Start it with `odoc-desktop`, or `cargo run --release -p desktop` from the source.

## Pages

| Page | Key | |
| --- | --- | --- |
| Chat | Ctrl+1 | Enter sends, Shift+Enter makes a new line. "Save to vault" turns the conversation into notes |
| Document | Ctrl+2 | Paste anything, or "Load recent project work" for the last day of the git project in Settings. Read it over, then press Document. See coding sessions below |
| Library | Ctrl+3 | Ctrl+F searches titles, tags and text. Links in a note open the other note |
| Mind map | Ctrl+4 | See below |
| Mistakes | Ctrl+5 | Most frequent first. Export the dataset for fine-tuning here |
| Settings | Ctrl+6, Ctrl+, | |

The model is at the top of the window. "Stop" next to it ends an answer; what was
written so far stays.

## Coding sessions
1. Choose the project folder in Settings.
2. On Document, press "Start session", then code and commit as usual.
3. Press "Stop session". The work since the start is put in the field. Read it over
   and press Document. The session ends once the notes are written.

`odoc start` and `odoc stop` use the same session.

## Mind map
- Drag the background to move, scroll to zoom, "Fit" to see everything.
- Point at a dot to see what it is linked to. Click it to read the note.
- Drag a dot to rearrange the map.
- Larger dots are mistakes that came back.
- Names that would overlap are hidden. Zoom in, or point at the dot.
- The category names at the top show and hide a category.

The same map is kept as `ODoc Mind Map.canvas` in the vault. Cards that you move in
Obsidian stay where you put them.

## Appearance
In Settings: dark or light, the text size, and any installed font for text and for
code. Lists of fonts can be searched. "Default" goes back.

To turn motion off, turn off animations in your desktop's settings.

## If it is slow
- Use a release build: `cargo install`, or `cargo run --release`.
- Slow answers come from the model. A hosted one is faster than a local one without a
  strong graphics card.
