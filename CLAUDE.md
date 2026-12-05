# Box CAD

A desktop CAD program for designing laser-cut boxes from flat panels.
Stack: Tauri 2, a Rust core library with a command-line tool, and TypeScript
with Three.js for the interface.

## Where the plan lives

Read these before writing code. If they disagree, the spec wins.

1. Product spec (source of truth): https://claude.ai/artifact/KQDMQZeuCGymTdhZVwjqC7
   Its two tables, "Decisions made during phase 0" and "Decisions made during
   phase 1", are the newer word wherever they differ from the text above them.
2. Phase 2 handoff (where phase 1 ended, what is built, rules that carry over,
   what is owed, phase 2 scope, how the code is tested):
   https://claude.ai/artifact/R6KKnLqD9quRBJ6sQT2nCj
3. Phase 1 handoff (where phase 0 ended; the release pipeline):
   https://claude.ai/artifact/7BQ2dcYeWp93Y1J2pywnpm
4. First build handoff (decisions made, design values, LayerCut reading list):
   https://claude.ai/artifact/KhAXHdJwHixDp1oSU8tFK9
5. Interface mockups: https://claude.ai/artifact/LQPdYriSSbH8e2puHJD9xP
   Use the four floating-layout artboards. Ignore the one named "Workspace";
   that layout was rejected.
6. `terrymccann/layercut`, read-only, as reference only.

These are Claude Docs. Read them with the docs connector, not by fetching the
link. `docs/user-guide-notes.md` says how each built feature behaves, and
`docs/releasing.md` how a release is made.

## Layout

```
crates/boxcad-core/   geometry and document model, no UI dependency
crates/boxcad-cli/    command-line tool for tests and sweeps
src-tauri/            the Tauri shell
ui/                   TypeScript and Three.js interface
.github/workflows/    CI, release and publish
scripts/bump.sh       sets the version everywhere
scripts/shots/        helpers for checking the interface in a headless browser
scripts/sweep.sh      the 900-box sweep, and sweep-baseline.txt, the record it is checked against
scripts/sweep-corners.sh   the sweep of corners between turned walls, at every polygon angle
scripts/sweep-polygons.sh  the sweep of boxes on floors of three to twelve equal sides
docs/                 user guide notes, and how a release is made
```

## Rules

- **One branch per task.** Never commit to the default branch. Push the branch
  and create the pull request, with a description. Terry opens it, merges it
  and pulls. Wait for him to say it is merged before starting work that
  depends on it.
- **Change only what is asked.** If a request seems to need a wider change,
  ask first and list exactly what would change.
- **Core first.** Geometry lives in `boxcad-core` and is reachable from the
  command-line tool. The interface only calls the core; it never computes cut
  geometry itself.
- **Every action is a request.** Whatever the interface can do, it does by
  sending a `Request` to the core and reading the snapshot that comes back.
  Build nothing that only the interface can reach: an MCP connector that lets
  an AI build boxes through the same requests is a possible later feature.
- **Tests with every geometry change.** Each joint, offset or export change
  comes with a core test. Sweep the command-line tool over a range of sizes and
  thicknesses before calling geometry done.
- **Never copy LayerCut code wholesale.** Read it, understand it, and write
  Box CAD's own version. Third-party libraries LayerCut uses may be used
  directly.
- **A joint ready to cut comes with a test cut.** Tell Terry what to cut and
  what to measure.
- **Project file versions.** When the file's layout changes, raise
  `file::VERSION`, add a migration step and a new fixture with its test. Never
  edit an old fixture.
- **Do not run `cargo fmt`.** The Rust code is formatted by hand, with long
  lines, and `cargo fmt` rewrites every file. Keep `cargo clippy` at zero
  warnings instead.
- **Never force-push, and never rewrite a pushed branch.** Fix a mistake with a
  new commit.
- **Units.** Millimeters internally, everywhere. Inches are a display setting.
- **Names for sizes.** A flat piece, whether a panel or a sheet of material, has
  a thickness, a width and a length, however it sits in space. Height is only
  for an assembled box: box width, box length, box height. Use these words in
  everything the user reads.
- **Touch-ready.** No feature may depend on right-click or hover, and controls
  are at least 44 px.
- **No secrets in the session.** Claude never types, reads or stores passwords,
  signing keys or API tokens. Terry creates them and runs `gh secret set`
  himself.
- **Releases are Terry's to publish.** Builds may run automatically; making a
  release public is a manual step he takes.
- **Version in one place.** `package.json` holds the version; the Tauri config
  and Cargo files follow it through a bump script, `scripts/bump.sh`.

## Working with Terry

- Each phase is done one step per branch. After each step, stop and give him
  complete, copy-pasteable instructions for anything he must do, and say what
  he should see when it works. Terse instructions frustrate him.
- "Merged" means merged and tried: he merges, pulls and runs the app before he
  replies. Confirm with `git fetch` and `git log origin/main` all the same.
- Every set of pull instructions includes `npm install`.
- He reviews by looking. Show the interface early; send screenshots or mockups
  rather than descriptions, and show a screenshot of any interface change
  before asking him to pull. `scripts/shots/` has the helpers for taking them.
- The Tauri shell cannot be built in a cloud session, so his run of
  `npm run tauri dev` is the first run of the real app. Say so each time.
- Each step that changes what the user sees updates `docs/user-guide-notes.md`.
- Put a clear recommendation with its trade-off in front of him, and record
  the decision in the spec, in the decisions table for the phase. Do not
  reopen a decision recorded there.
- He prefers a choice over automatic behavior when an action changes his design.
- His machine is an Intel MacBook Pro. He runs `npm run tauri dev` to try a
  build.
