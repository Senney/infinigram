# Installers and updates

The update code is in `crates/desk/src/update/`. It behaves as the Electron version's did, and keeps the same `updates.json` and `updates` folder in the same place, so that a half-done update is carried on. The installers are made by `installer/`.

## Two kinds of build

`INFINIGRAM_RELEASE=1` makes the real app. Anything else is a preview, to try out beside it.

| | Release | Preview |
| --- | --- | --- |
| Name, install folder, program, Start menu, uninstall key | Infinigram, as before | Infinigram Rust preview |
| Settings folder | `Infinigram`, as before | `Infinigram Rust preview` |
| `.izd` files | Opens them, as before | Only offered under "Open with" |
| Mac bundle id | `app.infinigram` | `app.infinigram.rustpreview` |
| Name in AI apps | `infinigram` | `infinigram-rust-preview` |
| Installer file | `Infinigram-Setup-X.exe`, `Infinigram-X.dmg` | `Infinigram-Rust-preview-…`, also zipped |
| Updates itself | Yes | Never |

`node installer/build.mjs` makes the installer for the system it runs on. On Linux it makes the Windows one, with `mingw-w64` and `nsis`. `INFINIGRAM_VERSION` sets the version, which for a release must be exactly the tag's, without the "v". The result is in `installer/dist/`.

Each installer puts `LICENSES.txt` (icons and fonts) and `THIRD-PARTY-LICENSES.txt` (the Rust libraries in that build) beside the program. The build fails if a library has a licence that is not on the list in `installer/licences.mjs`. An exported page carries a short notice for its WebAssembly.

## Windows

The installer is NSIS, for the current user, with no administrator rights. It takes the same arguments as the Electron version's (`/S /UPDATE /RELAUNCH /D=<folder>`) and ends with the same codes: 0 done, 2 given up, 3 the app stayed open for 30 seconds.

**The MCP server.** Claude keeps `infinigram.exe mcp` running, and a running program cannot be deleted. So:

- The window app holds a named mutex from start to end, one per flavour and session. The installer waits for it to go, with the Electron version's limits and messages.
- It then renames the old program to `Infinigram.exe.old-N`, which works while it runs, and puts the new one in place. The old one is deleted then, or when the app next starts or is next installed. A running MCP server carries on with the old program.
- The Electron version holds no mutex, so for the move from it the installer also keeps the old test: it tries to delete `Infinigram.exe`.
- The uninstaller cannot leave a file to be deleted at the next restart, as that needs an administrator. It runs `Infinigram.exe --stop-mcp`, which ends the processes that are MCP servers (each holds a mutex that says so) and run this very file, and nothing else.

## Mac

A `.dmg` with `Infinigram.app` and a link to Applications. The program is universal, the bundle is signed ad hoc, and there is no `LSFileQuarantineEnabled` (it would make Gatekeeper stop the next update). It needs macOS 11 or later.

## Moving from the Electron version

**An installed 0.4.x updates itself to the Rust release** with the code it already has. For that, a release has to be as follows, which `.github/workflows/build.yml` sees to.

- In the same repository, tagged `vX.Y.Z` or `vX.Y.Z-dev.N`, not a draft. A stable one is not marked pre-release.
- A higher version of the same kind. Stable installs only take stable, dev installs only dev.
- Files named exactly `Infinigram-Setup-X.exe` and `Infinigram-X.dmg`, with GitHub's size and sha256 digest.
- The program inside carries exactly the tag's version. If it thinks it is older, it installs the same update again, three times.

On Windows the installer removes Electron's files from the folder by name (`installer/electron-files.nsh`, taken from the released installer). Anything else a person put there stays.

The data folder stays `%APPDATA%\Infinigram`, `~/Library/Application Support/Infinigram` or `~/.config/Infinigram`. Recent files, unsaved work and update settings carry over. The Rust app clears the finished update from it at its first start. Claude setups made with the old version run `node …/mcp/server.cjs`, so leave that folder alone.

A personal Mac may be stricter than GitHub's about an app without a paid certificate replacing itself. Then the old version stays, and after three tries the notice offers the download page.

## How it is tested

`.github/workflows/build.yml` runs these on every push to `main` and when it is run by hand, always with the release build. On a pull request it only runs the tests of the code, and the first row.

| Script in `installer/test/` | What it does |
| --- | --- |
| `unit.test.mjs`, `version.test.mjs` | Names, licences, `Info.plist`, zip, version numbers. Run anywhere |
| `windows.mjs` | Installs, upgrades and removes the app, with it open and with MCP servers running. Takes a release or a preview installer. On a CI Windows machine, or on Linux under Wine (`xvfb-run`; NSIS installers need `wine32`) |
| `mac.mjs` | Checks the disk image and starts the app in it |
| `update.mjs` | A release updates itself to a newer one, from a pretend release page: when the app closes, and with "Restart now". The app's update code is run by `crates/desk/examples/update.rs`. On CI, or under Wine |
| `last-release.sh` | Runs `update.mjs` from the newest published version of the same kind to the new build. CI only |

For tests, `--hidden` starts the app without ever showing its window, and `--shot=<file>` then writes a picture of it.

The move from the Electron version was tested on Windows and Mac before the first Rust release: the last Electron version updated itself with its own updater and kept recent files and unsaved work. It is no longer tested. Once nobody has an Electron version installed, `electron-files.nsh` and the old test for a running app can go.

## Differences from the Electron version

- Redirects are only followed to GitHub's own hosts, over HTTPS. The Electron version followed any redirect.
- The app calls itself just `Infinigram` to GitHub. The Electron version sent the browser's long description.
- A waiting update is shown and installed only once it has been checked again after the start.
- Proxies: the environment's, Windows' fixed proxy and the Mac's HTTPS proxy. Automatic (PAC) setups are not read.
- Uninstalling deletes what was installed, by name. The Electron version's deleted every file in the folder.
- Uninstalling leaves the `.izd` key if something else is in it, such as the preview's "Open with" entry.
