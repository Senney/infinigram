# Updates

The code is in `crates/desk/src/update/`. It behaves as `electron/update.ts` does. It keeps the same `updates.json` and `updates` folder in the same place, so a half-done update is carried on.

## Moving from the Electron version

**Yes, an installed 0.4.x can update itself to the Rust app** with the code it already has, if the release and the installer meet the list below. This comes from reading both sides. It has not been tried with real installs.

### The release

- In the same repository, tagged `vX.Y.Z` or `vX.Y.Z-dev.N`, not a draft. A stable one is not marked pre-release.
- A higher version of the same kind. Stable installs only take stable, dev installs only dev.
- Files named exactly `Infinigram-Setup-X.exe` and `Infinigram-X.dmg`, with GitHub's size and sha256 digest.
- The program inside must carry exactly the tag's version. If it thinks it is older, it installs the same update again, three times.

### Windows installer

The old app runs `"…\Infinigram-Setup-X.exe" /S /UPDATE [/RELAUNCH] /D=<install folder>`. `/D=` is last, without quotes, and may hold spaces. NSIS does this by itself, so keep `build/windows.nsi` and change what it packs. It must:

- install silently for the current user, with no administrator rights, into the `/D=` folder;
- wait up to 30 seconds for `Infinigram.exe` to close, and leave the old version whole if it does not;
- install the program as `Infinigram.exe` (no console window), and start it when `/RELAUNCH` is given;
- write `Uninstall.exe` beside it. Without that file the Rust app thinks it is a portable copy and never updates again;
- keep the uninstall key `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Infinigram` (with `DisplayVersion`), the file type `.izd` with ProgID `Infinigram.izd`, and the Start menu shortcut `Infinigram.lnk`;
- delete Electron's own files from the folder: `resources`, `locales`, and by name the `.dll`, `.pak`, `.bin`, `.dat`, `.json` and licence files beside the program. Today's script only removes the two folders.

**To change before the second Rust release:** Claude starts `Infinigram.exe mcp` from the install folder. While it runs, the file cannot be deleted, which the script takes to mean the app is open, so the update fails. The window app should hold a named mutex for the installer to wait on; the installer then renames the old program aside instead of deleting it. The first move from Electron is not affected.

### Mac disk image

The old app mounts the image, copies `Infinigram.app` out of it, checks `codesign --verify --deep --strict`, swaps the bundles after it has closed, and runs `open` on the result.

- `Infinigram.app` at the top of the image, and no licence screen on mounting.
- A valid signature over the whole bundle. Ad-hoc (`codesign -s -`), as today, is enough.
- A universal program (Apple and Intel) at `Contents/MacOS/Infinigram`, named by `CFBundleExecutable`.
- Bundle id `app.infinigram`, the `.izd` document type, and no `LSFileQuarantineEnabled` (it would make Gatekeeper stop the next update).
- It opens with no arguments. The bundle keeps whatever name and place the old one had.

A personal Mac may be stricter than GitHub's about an app without a paid certificate replacing itself. Then the old version stays, and after three tries the notice offers the download page.

### Data

The data folder stays `%APPDATA%\Infinigram`, `~/Library/Application Support/Infinigram` or `~/.config/Infinigram`. The Rust app clears the finished update from it at its first start. Claude setups made with the old version run `node …/mcp/server.cjs`, so leave that folder alone.

## What the build must set

- Only builds made to be installed pass `packaged = true`. Others never update.
- The version built into the program is the tag's, not the one in `Cargo.toml`.

## Differences from today

- Redirects are only followed to GitHub's own hosts, over HTTPS. Today any redirect is followed.
- The app calls itself just `Infinigram` to GitHub. Today's sends the browser's long description.
- A waiting update is shown and installed only once it has been checked again after the start.
- Proxies: the environment's, Windows' fixed proxy and the Mac's HTTPS proxy. Automatic (PAC) setups are not read.
