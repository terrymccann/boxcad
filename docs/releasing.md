# Releasing Box CAD

Building is automatic. Making a release public is always a step Terry takes by
hand. Claude never types, reads or stores a key, password or token: Terry
creates each one and runs `gh secret set` himself.

## How a release moves

1. `scripts/bump.sh X.Y.Z` on the day of the release. It sets the version and
   stamps the release date that licenses are checked against. Commit on a
   branch, merge, pull.
2. Terry tags: `git tag -a vX.Y.Z -m "<release notes>"`, then
   `git push origin vX.Y.Z`. The tag's message becomes the release notes. A
   hyphen in the tag (`v0.2.0-beta.1`) makes it a pre-release.
3. `release.yml` checks the tag against the version, the updater key and the
   release date, runs the tests, then builds, signs and notarizes the Mac app
   into a **draft** GitHub release.
4. Terry downloads the installer from the draft and tests it.
5. Terry publishes: `gh workflow run publish.yml -f tag=vX.Y.Z`. That copies the
   files to the download server and, for a full release, updates the download
   link and `latest.json`, which is what offers the update to installed copies.

A pre-release is uploaded under `releases/<tag>/` and touches neither the
download link nor `latest.json`, so it is a safe dry run of the whole pipeline.

## What must exist first

| What | Where it lives |
| --- | --- |
| Updater key pair | Private half and its password: repository secrets `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Public half: `plugins.updater.pubkey` in `src-tauri/tauri.conf.json` |
| Apple signing and notarization | Repository secrets `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID` |
| Download server | A Cloudflare R2 bucket behind `downloads.boxcad.app`. On a GitHub environment named `release`: secrets `R2_ACCOUNT_ID`, `R2_ACCESS_KEY_ID`, `R2_SECRET_ACCESS_KEY`; variables `R2_BUCKET`, `DOWNLOAD_BASE_URL` |
| License signing key | Terry's alone, outside this repository. Only its public half is in `crates/boxcad-core/src/license.rs` |

Losing the updater's private key means installed copies can never update.
Losing the license private key means no new licenses for that key. Both are
backed up outside the repository.

## Windows

Only the Mac app is built. The Windows job in `release.yml` runs once the
repository variable `WINDOWS_SIGNING` is `true`, because an unsigned Windows
installer is never shipped. Before turning it on, put the real signing account
and certificate profile into `src-tauri/release-windows.conf.json`.

## Building a release locally

`npm run tauri build` needs the updater key in the shell, because the build
signs the update. `npm run tauri dev` does not.

```
export TAURI_SIGNING_PRIVATE_KEY="$(cat ~/.tauri/boxcad.key)"
read -s "TAURI_SIGNING_PRIVATE_KEY_PASSWORD?Updater key password: " && export TAURI_SIGNING_PRIVATE_KEY_PASSWORD
```
