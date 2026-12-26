# Rust style

This code follows the [Google Rust Style Guide](https://google.github.io/styleguide/rustguide.html), and through it the [Rust Style Guide](https://doc.rust-lang.org/nightly/style-guide/) and the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/). It is application code, so where the guide lets applications choose the simpler way, the simpler way wins. Rules marked for Chrome, Android or Fuchsia only do not apply.

The lints in `Cargo.toml` and `clippy.toml` check what can be checked. The rest is up to whoever writes and reviews:

| Rule | Here |
| --- | --- |
| Functions are called through their module | `kinds::is_leaf(kind)`, with `use infinigram_core::kinds`. Exceptions: `pt` and `rect`, which are literals in all but name, like egui's `pos2` and `vec2` |
| Types and traits are imported, and used without a path | `Regex`, not `regex::Regex`. Common names keep their module: `io::Error`, `fmt::Result`, `wgpu::Buffer` |
| A trait used in one function is imported in that function | `use std::fmt::Write as _;` as its first line |
| One `use` imports from one module, never with `*` | `*` only for `super::*` in a test module inside the file, and for an enum in a function about that enum |
| `lib.rs` and `mod.rs` hold declarations and re-exports | Code goes in a file named after its main item |
| Names are whole words | Except coordinates and sizes (`x`, `y`, `w`, `h`, `dx`), an index `i`, and a short closure's parameter |
| Lifetimes of types have names that say what is borrowed | `Scene<'diagram>`, not `Scene<'a>` |
| Fields have names | No tuples or tuple structs with more than one field, except within a few lines of each other |
| A `bool` parameter is clear where it is called | `set_dark(true)` is. `begin(w, h, 2.0, true)` is not, and takes an enum |
| A panic says why it cannot happen | `expect("the root is never removed")`, not `unwrap()`. Better still, a pattern that needs no panic |
| Errors are types that implement `Error` | `Option` where there is nothing to explain |
| No reaching into a poisoned lock, no `catch_unwind` | Checked by `clippy.toml` |
| Every `unsafe` block says why it is sound | `// SAFETY:` above it, and `# Safety` on an unsafe function |
| Public items are documented, with `# Errors` and `# Panics` | Comments say what the code cannot |
| A loop is a `for` when it changes something | No `for_each`, no long chain in the head of a `for` |
| An exception to a lint is `#[expect(…, reason = "…")]` | On the smallest item that needs it |

`rustfmt` cannot check on stable Rust that each `use` imports from one module. With a nightly toolchain, this puts it right:

```
cargo +nightly fmt --all -- --config imports_granularity=Module,hex_literal_case=Lower,format_macro_matchers=true
```
