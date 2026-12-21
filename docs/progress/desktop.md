# desktop

`app.rs`: shared state and async bridge. `config.rs`: settings, and API keys in
`keys.json` (mode 600). `theme.rs`: palettes and backdrop. `ui/`: one file per page.
`style/app.css`.

## Rules
- Never block the GTK thread: use `app::spawn` with `finish`, and `run_job` for model calls.
- Don't hold a `RefCell` borrow across `update_config`, `emit` or an `.await`.
- Colours come from the palettes in `theme.rs`; category colours from `kind_color`.
  Check both modes.
- Styles load above the user's `~/.config/gtk-4.0/gtk.css`. Test with such a theme
  too: a class name it also uses (`.card`, `.title`) needs its colour set here.
- Text buttons, no icons: icon themes swap the pictures.
- The mind map moves only while on screen, and not with GTK animations turned off.

## State
- Checked by mouse in headless GTK (Broadway) with the Catppuccin Mocha theme:
  all pages but Welcome, theme switch, provider choice, chat with a stand-in service.
- Broadway's browser script crashes when the theme is switched on the Settings page.
  The app is fine: reload the browser page.
