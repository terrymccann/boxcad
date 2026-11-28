# Box CAD

A desktop CAD program for designing laser-cut boxes from flat panels.
Stack: Tauri 2, a Rust core library with a command-line tool, and TypeScript
with Three.js for the interface.

## Where the plan lives

Read these before writing code. If they disagree, the spec wins.

1. Product spec (source of truth): https://claude.ai/artifact/KQDMQZeuCGymTdhZVwjqC7
2. Phase 1 handoff (where phase 0 ended, what is carried over, phase 1 scope,
   how the code is tested): https://claude.ai/artifact/7BQ2dcYeWp93Y1J2pywnpm
3. First build handoff (decisions made, design values, LayerCut reading list):
   https://claude.ai/artifact/KhAXHdJwHixDp1oSU8tFK9
4. Interface mockups: https://claude.ai/artifact/LQPdYriSSbH8e2puHJD9xP
   Use the four floating-layout artboards. Ignore the one named "Workspace";
   that layout was rejected.
5. `terrymccann/layercut`, read-only, as reference only.

## Layout

```
crates/boxcad-core/   geometry and document model, no UI dependency
crates/boxcad-cli/    command-line tool for tests and sweeps
src-tauri/            the Tauri shell
ui/                   TypeScript and Three.js interface
.github/workflows/    CI and, later, release and publish
```

## Rules

- **One branch per task.** Never commit to the default branch. Push the branch;
  Terry opens the pull request, merges it and pulls. Wait for him to say it is
  merged before starting work that depends on it.
- **Core first.** Geometry lives in `boxcad-core` and is reachable from the
  command-line tool. The interface only calls the core; it never computes cut
  geometry itself.
- **Tests with every geometry change.** Each joint, offset or export change
  comes with a core test. Sweep the command-line tool over a range of sizes and
  thicknesses before calling geometry done.
- **Never copy LayerCut code wholesale.** Read it, understand it, and write
  Box CAD's own version. Third-party libraries LayerCut uses may be used
  directly.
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
- He reviews by looking. Show the interface early; send screenshots or mockups
  rather than descriptions.
- Put a clear recommendation with its trade-off in front of him, and record
  the decision in the spec.
- He prefers a choice over automatic behavior when an action changes his design.
- His machine is an Intel MacBook Pro. He runs `npm run tauri dev` to try a
  build.
