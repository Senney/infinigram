# Installers and updates

The update code is in `crates/desk/src/update/`. It behaves as `electron/update.ts` does. It keeps the same `updates.json` and `updates` folder in the same place, so a half-done update is carried on. The installers are made by `installer/`.

## Two kinds of build

`INFINIGRAM_RELEASE=1` makes the real app. Anything else is a preview, to try out beside it.

| | Release | Preview |
| --- | --- | --- |
| Name, install folder, program, Start menu, uninstall key | Infinigram, as today | Infinigram Rust preview |
| Settings folder | `Infinigram`, as today | `Infinigram Rust preview` |
| `.izd` files | Opens them, as today | Only offered under "Open with" |
| Mac bundle id | `app.infinigram` | `app.infinigram.rustpreview` |
| Name in AI apps | `infinigram` | `infinigram-rust-preview` |
| Installer file | `Infinigram-Setup-X.exe`, `Infinigram-X.dmg` | `Infinigram-Rust-preview-…`, also zipped |
| Updates itself | Yes | Never |

`node rust/installer/build.mjs` makes the installer for the system it runs on. On Linux it makes the Windows one, with `mingw-w64` and `nsis`. `INFINIGRAM_VERSION` sets the version, which for a release must be exactly the tag's, without the "v". The result is in `installer/dist/`.

Each installer puts `LICENSES.txt` (icons and fonts) and `THIRD-PARTY-LICENSES.txt` (the Rust libraries in that build) beside the program. The build fails if a library has a licence that is not on the list in `installer/licences.mjs`. An exported page carries a short notice for its WebAssembly.

## Windows

The installer is NSIS, for the current user, with no administrator rights. It takes the same arguments as today's (`/S /UPDATE /RELAUNCH /D=<folder>`) and ends with the same codes: 0 done, 2 given up, 3 the app stayed open for 30 seconds.

**The MCP server.** Claude keeps `infinigram.exe mcp` running, and a running program cannot be deleted. So:

- The window app holds a named mutex from start to end, one per flavour and session. The installer waits for it to go, with today's limits and messages.
- It then renames the old program to `Infinigram.exe.old-N`, which works while it runs, and puts the new one in place. The old one is deleted then, or when the app next starts or is next installed. A running MCP server carries on with the old program.
- The Electron version holds no mutex, so for the move from it the installer also keeps today's test: it tries to delete `Infinigram.exe`.
- The uninstaller cannot leave a file to be deleted at the next restart, as that needs an administrator. It runs `Infinigram.exe --stop-mcp`, which ends the processes that are MCP servers (each holds a mutex that says so) and run this very file, and nothing else.

## Mac

A `.dmg` with `Infinigram.app` and a link to Applications. The program is universal, the bundle is signed ad hoc, and there is no `LSFileQuarantineEnabled` (it would make Gatekeeper stop the next update). It needs macOS 11 or later.

## Moving from the Electron version

**An installed 0.4.x updates itself to the Rust release** with the code it already has, if the release is as follows.

- In the same repository, tagged `vX.Y.Z` or `vX.Y.Z-dev.N`, not a draft. A stable one is not marked pre-release.
- A higher version of the same kind. Stable installs only take stable, dev installs only dev.
- Files named exactly `Infinigram-Setup-X.exe` and `Infinigram-X.dmg`, with GitHub's size and sha256 digest.
- The program inside carries exactly the tag's version. If it thinks it is older, it installs the same update again, three times.

On Windows the installer removes Electron's files from the folder by name (`installer/electron-files.nsh`, taken from the released installer). Anything else a person put there stays.

The data folder stays `%APPDATA%\Infinigram`, `~/Library/Application Support/Infinigram` or `~/.config/Infinigram`. Recent files, unsaved work and update settings carry over. The Rust app clears the finished update from it at its first start. Claude setups made with the old version run `node …/mcp/server.cjs`, so leave that folder alone.

A personal Mac may be stricter than GitHub's about an app without a paid certificate replacing itself. Then the old version stays, and after three tries the notice offers the download page.

## How it is tested

`.github/workflows/rust.yml` runs on the Rust branch. It releases nothing. It keeps the preview installers for 14 days.

| Script in `installer/test/` | What it does |
| --- | --- |
| `unit.test.mjs` | Names, licences, `Info.plist`, zip. Runs anywhere |
| `windows.mjs` | Installs, upgrades and removes both kinds, with the app open and with MCP servers running, also over a made-up Electron folder. On a CI Windows machine, or on Linux under Wine (`xvfb-run`; NSIS installers need `wine32`) |
| `mac.mjs` | Checks both disk images and starts the apps in them |
| `move.mjs` | Installs the newest released Electron version and lets it update itself to the Rust release. CI only |

For tests, `--hidden` starts the app without ever showing its window, and `--shot=<file>` then writes a picture of it.

Under Wine, the released 0.4.4 has updated itself to a Rust release build with its own updater. Real Windows and Mac are only covered by the workflow.

## Not done

- A workflow that publishes the Rust release. It has to set `INFINIGRAM_RELEASE=1` and the tag's version, build on Windows and Mac, and use the two file names above.

## Differences from today

- Redirects are only followed to GitHub's own hosts, over HTTPS. Today any redirect is followed.
- The app calls itself just `Infinigram` to GitHub. Today's sends the browser's long description.
- A waiting update is shown and installed only once it has been checked again after the start.
- Proxies: the environment's, Windows' fixed proxy and the Mac's HTTPS proxy. Automatic (PAC) setups are not read.
- Uninstalling deletes what was installed, by name. Today's deletes every file in the folder.
- Uninstalling leaves the `.izd` key if something else is in it, such as the preview's "Open with" entry.
