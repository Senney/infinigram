# Decisions in the Rust rewrite

Choices made while building it, newest first. The large ones are in `PLAN.md`.

| Decision | Why |
| --- | --- |
| **HTML exports use the Rust code as WebAssembly, drawing with the browser's canvas** | Keeps one drawing engine, and the file well under 1 MB. The page's security rule has to allow WebAssembly. It still cannot go online |
| **Icons and outlines up to 384 pixels are kept as small pictures on the graphics card, not as triangles** | One record each, edges like a browser's, and no darker spots where lines overlap. Larger ones are triangles |
| **The reference moved to the current app after its three refactors** | The Rust code follows the same division into places, arrows and drawing. Arrows now reach the sides of slanted shapes |
| **Fonts are kept as `.ttf` files here** | The same five fonts as `public/fonts`, unpacked from `.woff2`, which the text library cannot read |
| **It lives in `rust/`, beside the current app** | Both can be run and compared from one checkout |

## Builds to try out keep to themselves

A build without `INFINIGRAM_RELEASE=1` keeps its settings in a folder called "Infinigram Rust preview" and never updates itself. It can run beside the released app without mixing up unsaved work. The Windows one is made on Linux with `cargo build --release -p infinigram-app --target x86_64-pc-windows-gnu`, after `node rust/crates/page/build.mjs`, and needs `mingw-w64`.

## Installers wait

Installers and the release workflow are left until a person has tried a plain build. `UPDATES.md` lists what they must provide. One thing to solve there: Claude may keep the program running as its MCP server, and Windows then cannot replace the file.
