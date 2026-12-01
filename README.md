# Box CAD

A desktop CAD program for designing laser-cut boxes from flat panels.

## Run it

You need Node, Rust and, on a Mac, the Xcode command-line tools.

```
npm install
npm run tauri dev
```

## Layout

| Folder | What it holds |
| --- | --- |
| `crates/boxcad-core` | The document model and all cut geometry. No UI dependency. |
| `crates/boxcad-cli` | A command-line tool over the core, for tests and sweeps. |
| `src-tauri` | The Tauri shell: the window, and commands that call the core. |
| `ui` | The interface, in TypeScript. |

## Checks

```
cargo test -p boxcad-core -p boxcad-cli
npm run build
```

## Command-line tool

```
cargo run -p boxcad-cli -- sample panel.boxcad    # write a one-panel project
cargo run -p boxcad-cli -- box tray.boxcad --width 240 --length 160 --height 60 --dividers 2 --crossing 1
                                                  # a box, with dividers each way; --floor-thickness and
                                                  # --divider-thickness cut those from a second material
cargo run -p boxcad-cli -- info tray.boxcad       # open it, check it, list its panels, joints and warnings
cargo run -p boxcad-cli -- export tray.boxcad tray.svg       # or tray.lbrn2: one file per sheet, ready to cut;
                                                              # --bed 400x300 lays parts out for a laser bed
cargo run -p boxcad-cli -- fit-test strip.svg --thickness 3  # the fit test strip for a material that thick
```

`cargo run -p boxcad-cli -- help` lists every command and option.

To work on the interface in a web browser, with the real core behind it:

```
cargo run -p boxcad-cli -- serve    # in one Terminal window
npm run dev                         # in another, then open http://localhost:5174
```

`scripts/shots/` has helpers for checking the interface this way in a headless
browser and taking screenshots; its README says how.

A project is a `.boxcad` file: versioned JSON that describes the design.

What each feature does, in the words the user guide will use, is in
`docs/user-guide-notes.md`.

## Licenses

The app checks license keys offline against a public key built into
`crates/boxcad-core/src/license.rs`. The matching private key is Terry's alone
and never belongs in this repository.

```
cargo run -p boxcad-cli -- license new-key ~/boxcad-keys     # once: creates the private key file, prints the public key
cargo run -p boxcad-cli -- license issue --key ~/boxcad-keys/boxcad-license-private.key \
    --name "Ada Maker" --email ada@example.com --updates-until 2027-11-28
cargo run -p boxcad-cli -- license check BOXCAD1-...
```

## Version

`package.json` holds the version. Change it with `scripts/bump.sh 0.2.0`, which
also updates the Cargo workspace and stamps today as the release date that
licenses are checked against.

How a release is built and published is in `docs/releasing.md`.

The rules for working in this repository are in `CLAUDE.md`.
