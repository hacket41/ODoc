# 05 Fast and minimal desktop app

2026-12-21

## What changed
- One flat surface in neutral colours instead of a card on painted waves. No
  shadows, one accent colour.
- Text font, code font and text size can be chosen in Settings.
- The mind map has small dots and thin lines, drawn by the graphics card. It moves
  when something happens and then rests. Names that would overlap fade out.
- Answers appear at an even pace and are laid out while they are written. The
  view follows the end until you scroll up.
- The library makes only the lines on screen. Pages update when they are opened.
- Ctrl+1 to Ctrl+6 open the pages, Ctrl+F searches the library.
- Development builds are optimised.

## Why it was slow

| Cause | Now |
| --- | --- |
| The map and the backdrop were painted on the processor, the map 30 times a second even at rest | Render nodes for the map, no backdrop, no work at rest |
| Every note became a row of widgets, all remade for every letter typed in the search | A list view that reuses its rows |
| Every piece of an answer set the whole text again, and Markdown came as a jump at the end | Finished parts stay, only the last paragraph is redone |
| Every page was rebuilt for every change to the vault | Only the page on screen |
| `cargo run` made an unoptimised build | `opt-level = 1`, and 2 for dependencies |

## Measured
On a Radeon 680M:

- 300 dots and 500 lines at 1600x1000, time to hand a frame to GTK's Vulkan
  renderer: 47 ms painted with Cairo, 53 ms as paths, 2 ms as turned rectangles.
- The finished map with 500 notes and 1500 lines at 1920x1080: 2 ms on the
  processor and about 3.5 ms on the graphics card.

## Checked
Pictures of every page in both themes, under the Catppuccin GTK theme, and a
conversation with a stand-in service. See `docs/development/testing.md`.

## Left
- Use it by hand on a real display.
