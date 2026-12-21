# Building, testing and measuring

```sh
cargo build --workspace
cargo test --workspace
cargo clippy --workspace --all-targets
```

The tests need no network, no model and no display.

## Pictures of every page
An ignored test opens each page and saves it as a PNG. Broadway, which comes with
GTK, stands in for a display, so no window opens. It draws only while a browser is
connected, and stops when the theme is switched, so use one run for each theme.

```sh
gtk4-broadwayd :7 &
firefox --headless --no-remote --profile "$(mktemp -d)" http://127.0.0.1:8087 &
sleep 3
ODOC_SCREENS=/tmp/screens XDG_CONFIG_HOME=/tmp/config GDK_BACKEND=broadway BROADWAY_DISPLAY=:7 \
  cargo test -p desktop screens -- --ignored
```

- `/tmp/screens` has to exist.
- `XDG_CONFIG_HOME` keeps your own settings out of it. Put an
  `obsidian-agent/config.json` there with a `vault_path` and a `theme`. Without
  one you get the Welcome page. Link your `gtk-4.0` folder there too, to test
  with your GTK theme.
- `ODOC_ASK="a question"` also sends that question to the model in those
  settings, and takes pictures of the answer.

## Time of a frame of the mind map
On a real display. Opens no window.

```sh
cargo test --release -p desktop time_of -- --ignored --nocapture
```

One frame at 60 Hz is 16 ms. "Draw and copy" includes copying the picture back,
which the app never does; take off the time of the empty frame.
