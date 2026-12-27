# Infinigram

System diagrams you can zoom into without end: architecture, service, component, class, method, code. Or a database, its tables, a column, and the values that column can hold.

![The sample diagram, a small online shop, in the light theme](docs/screenshots/sample-light.png)

![The same diagram in the dark theme, with a box selected and its lines in colour](docs/screenshots/sample-dark.png)

![Zoomed in 78 times, down to the steps and the code of one method](docs/screenshots/sample-deep.png)

It is a desktop app for Windows and Mac, written in Rust. It starts fast, stays smooth with thousands of boxes on screen, and works without internet.

## Use it

Download the [newest stable version](https://github.com/Senney/infinigram/releases/latest). It is not signed with a paid certificate, so your computer will warn you the first time.

**Windows:** run `Infinigram-Setup-….exe`. At the warning, choose "More info", then "Run anyway". It installs for your account only, without administrator rights.

**Mac** (macOS 11 or later, Apple and Intel chips): open `Infinigram-….dmg` and drag Infinigram to Applications. Open it once and dismiss the warning, then go to System Settings, Privacy & Security, and choose "Open Anyway".

**Updates:** the app looks for a newer version when it opens and every four hours, downloads it in the background, and installs it the next time you close the app. A small notice at the top says when one is ready. **Menu** has "Check for updates", and a switch to turn automatic updates off.

**Coming from an earlier version:** versions 0.4.x update themselves to this one, and keep your settings, recent files and unsaved work. Versions up to 0.4.1 cannot update themselves, so install a newer one by hand once.

**Dev versions:** every change is also released straight away, as a version such as `0.4.5-dev.1798192800000`. They are marked "Pre-release" on the [Releases page](https://github.com/Senney/infinigram/releases). A dev version updates itself to the newest dev version, and a stable version only to newer stable ones. To switch from one to the other, download the other kind and install it over the one you have.

There is no Linux download. Build it from source.

## Follow the lines

Click a box to see its lines: blue ones run into it, orange ones run out of it. Lines that join something deeper inside the box count too. The button that counts them, in the panel on the right, opens a list below the outline. Click a name there to fly to that box and see its links in turn.

## Steer a line

Lines find their own way around boxes. To choose the way yourself, click a line, then pull it where you want it. Each pull leaves a dot that the line has to pass. Drag a dot to move it, or double-click it to remove it. **Automatic path** in the panel on the right forgets all the dots.

## Share a diagram

Choose **Menu**, then **Export as interactive HTML**. You get one file that opens in any modern browser, without Infinigram and without internet. People can zoom, find things, follow the outline and read the details, but not change anything. The file holds the whole diagram, at every level, not only what is on your screen.

## Connect Claude

With the app open, choose **Menu**, then **Connect Claude…**

- **Claude Desktop:** press "Add to Claude Desktop", then Install in the window that opens. Or drag `infinigram.mcpb` into Claude Desktop.
- **Claude Code:** copy the command shown and run it once in a terminal.

Nothing else has to be installed: the server that Claude starts is the app's own program. If you connected an earlier version, it keeps working, and connecting again moves it to the new server.

Then ask things like "what talks to the orders database in my open diagram?" or "add a cache next to Checkout", or "make the refunds line go below Billing". The app has to be open. Changes show up in the app as a suggestion, and nothing changes until you press Accept. You can also ask Claude to "export my diagram as HTML", to your Downloads folder or a place you name. Other AI apps that support MCP can run the same server: `infinigram mcp`, with the path that the window shows.

## How fast, and how big

Measured on a 4-core Linux machine without a graphics card, at 1280 by 800. The older column is version 0.4, which was built on Electron.

| | Now | 0.4 |
| --- | --- | --- |
| Start until usable, warm | 160 to 175 ms | about 300 ms |
| Memory with the sample open | about 155 MB | about 410 MB, in 6 processes |
| 10,000 boxes with arrows on screen, a frame while zooming | about 6.5 ms | 120 ms |
| Windows installer | about 8 MB | about 117 MB |

The program itself is about 25 MB on Windows. On a Mac it holds both kinds of chip, so it is about twice that.

## Build from source

You need [Rust](https://rustup.rs) (a current stable version) with the WebAssembly target, and [Node.js](https://nodejs.org) 22 or later. Node only bundles the page that an HTML export holds and runs some tests; the app does not use it.

```
rustup target add wasm32-unknown-unknown
npm install
node crates/page/build.mjs
cargo run --release -p infinigram-app
```

Run `node crates/page/build.mjs` again after a change that should show in exported pages.

- **Windows:** also needs the Visual Studio C++ build tools, which Rust's installer offers.
- **Mac:** also needs the command line tools (`xcode-select --install`).
- **Linux:** a C compiler, and a Vulkan or OpenGL driver. Without a graphics card, Mesa's software drivers will do (`mesa-vulkan-drivers libvulkan1` on Debian and Ubuntu).

To make an installer:

| System | Needs | Command |
| --- | --- | --- |
| Windows | [NSIS](https://nsis.sourceforge.io) 3 on the path | `node installer/build.mjs` |
| Mac | `rustup target add aarch64-apple-darwin x86_64-apple-darwin` | `node installer/build.mjs` |
| Linux, for Windows | `mingw-w64`, `nsis`, `rustup target add x86_64-pc-windows-gnu` | `node installer/build.mjs` |

The result is in `installer/dist/`. It is a preview, "Infinigram Rust preview", which installs beside the released app, has its own settings and never updates itself. With `INFINIGRAM_RELEASE=1` it is the real app. [installer/UPDATES.md](installer/UPDATES.md) has the details.

## Tests

| Command | What it does |
| --- | --- |
| `cargo test --workspace` | The diagram, drawing, editing, panels, files, updates and the MCP server, without opening a window. Build the page first |
| `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | Lints and formatting |
| `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --document-private-items` | The links in the doc comments |
| `node crates/page/tests/page.mjs` | Opens exported pages in a real browser. Run `npx playwright install chromium` once first |
| `node --test installer/test/unit.test.mjs installer/test/version.test.mjs` | Installer names, licences and version numbers |
| `node crates/desk/tests/mcp.mjs`, after `cargo test --workspace` | Talks to the MCP server with a real MCP client. Linux and Mac |

The other scripts in `installer/test/` install the built app for real and are meant for the build machines; each says at its top how to run it.

Much of what is checked is compared with what was recorded before, in [recordings/](recordings/README.md). After a change that is meant to show, that file says how to record it again.

## Where things are

| Folder | What it holds |
| --- | --- |
| `crates/core` | The diagram and every change to it, arrow paths, layout, the SQL reader, and what AI apps can read and suggest. No drawing code |
| `crates/draw` | The few things that can be drawn, and SVG output |
| `crates/scene` | The camera, and drawing a diagram |
| `crates/gpu` | Drawing on the graphics card |
| `crates/editor` | What the mouse, the keys and the commands do, without a window |
| `crates/desk` | Files, settings, updates, MCP, exports |
| `crates/app` | The window, panels, menus and dialogs |
| `crates/page` | The page inside an HTML export, compiled to WebAssembly |
| `assets/` | Icons, fonts, the sample diagram and the app's icon |
| `installer/` | The installers, their tests, and the scripts that number and publish releases |
| `recordings/` | What the tests compare with |

[DECISIONS.md](DECISIONS.md) lists the choices made and why. [ARCHITECTURE.md](ARCHITECTURE.md) covers how it is built, speed and MCP.

## Pull requests

Rust code follows [STYLE.md](STYLE.md).

A pull request that changes how something looks must include one or more screenshots in its description that show the change working. Put the pictures in `docs/screenshots/` and link them from the description.

`cargo run -p infinigram-app --example shots -- <folder>` draws every panel and window, light and dark.

## Publish a new version

**Dev:** merge a pull request, or push to `main`. GitHub Actions tests the app, builds it for Windows and Mac, installs and tests it on both, and puts it on the Releases page as a pre-release. The version is the next patch after the newest stable one, then `-dev.` and the time of the run in milliseconds.

**Stable:** open [the Build workflow](https://github.com/Senney/infinigram/actions/workflows/build.yml) and choose "Run workflow". Keep the branch on `main`, and choose the step from the newest stable version: patch (0.4.4 to 0.4.5), minor (0.4.4 to 0.5.0) or major (0.4.4 to 1.0.0). This builds and tests what is on `main` at that moment, and publishes it as the latest release. The version in `Cargo.toml` plays no part.

Each system's file is published as soon as it is built and tested. The one that is done first creates the release, and the other adds its file, so a release can have one file for a while. Pull requests only run the tests, on Linux and Windows. The Mac tests, the installers and the update from one version to the next are tried after merging, before anything is published. `.github/workflows/build.yml` has the details.
