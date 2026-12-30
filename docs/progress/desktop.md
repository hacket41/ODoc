# desktop

`app.rs`: shared state and async bridge. `theme.rs`: palettes and fonts. `ui/`:
one file per page, `ui/mindmap/` with `layout` (motion) and `canvas` (drawing).
`style/app.css`.

## Rules
- Never block the GTK thread: use `app::spawn` with `finish`, and `run_job` for model calls.
- Don't hold a `RefCell` borrow across `update_config`, `emit` or an `.await`.
- A page fills itself with `when_seen`, not with `listen`: off screen it should do nothing.
- Draw with render nodes. Cairo and `append_stroke` run on the processor and took
  25 times as long. Keep shaped text; shaping is slow too.
- Motion is counted in seconds, not frames, and a tick callback ends when all is
  at rest. Skip motion when GTK animations are off.
- In CSS, animate only opacity and transform. Sizes are in em, so they follow the text size.
- Colours come from the palettes in `theme.rs`; category colours from `kind_color`.
  Check both modes.
- Styles load above the user's `~/.config/gtk-4.0/gtk.css`. Test with such a theme
  too: a class name it or GTK also uses (`.sidebar`, `.card`) brings its own colours.
- Text buttons, no icons: icon themes swap the pictures.

## State
- Document lists each note as it is written, with its file, and then the session
  folder. Built, not tried on a display.
- Document has "Start session" and "Stop session", on the project from Settings. Stop
  fills the field; the session closes when that is documented. Built, not tried on a
  display.
- Checked in pictures under Broadway with the Catppuccin theme: all pages in both
  modes, and a streamed answer from a stand-in service.
- Not tried by hand on a real display since the redesign: dragging and zooming the
  map, the font lists, the folder picker.
