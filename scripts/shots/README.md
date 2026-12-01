# Checking the interface in a headless browser

The Tauri shell cannot be built everywhere, so the interface is checked in a
plain browser with the real core behind it. The core is served by the
command-line tool; the interface is the built site.

## Start the two servers

From the repository's root:

```
cargo build -p boxcad-cli
npm run build
./target/debug/boxcad-cli serve &          # the core, on 127.0.0.1:4175
npx vite preview --port 4174 --strictPort & # the interface, on localhost:4174
```

Rebuild and restart both after changing the core or the interface. `serve`
keeps one design in memory, with a materials library and a laser bed that are
not saved, so restart it for a clean design.

## Run a check

```
node scripts/shots/example.mjs
```

`lib.mjs` has the helpers: `ask` sends a request to the core, `open` opens the
app in a page, `camera` says where a point of the model is on screen, and the
page gets `tool`, `dragTo` and `readout`. `example.mjs` shows them together.
`svg.mjs` turns an exported SVG into a picture.

Playwright and Chrome come from the machine, not from this project. In a
Claude cloud session they are at `/opt/npm-tools/node_modules/playwright` and
`/usr/bin/google-chrome`; elsewhere set `PLAYWRIGHT` and `CHROME`.

## What this does not check

- The Tauri shell: native dialogs, menus, the updater and saving through the
  operating system. A browser's `window.prompt` and `window.confirm` stand in
  for the file and message dialogs; answer them with `page.on("dialog", ...)`.
- How the 3D view looks on a real GPU. It is drawn in software here.

Only `npm run tauri dev` on a real machine checks those.
