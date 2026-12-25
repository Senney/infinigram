# Decisions in the Rust rewrite

Choices made while building it, newest first. The large ones are in `PLAN.md`.

| Decision | Why |
| --- | --- |
| **Fonts are kept as `.ttf` files here** | The same five fonts as `public/fonts`, unpacked from `.woff2`, which the text library cannot read |
| **It lives in `rust/`, beside the current app** | Both can be run and compared from one checkout |
