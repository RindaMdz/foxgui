# Contributing to FoxGui

Thanks for your interest in contributing! FoxGui is an open-source
project that grows incrementally; small, tidy contributions are
greatly appreciated.

## Getting started

1. Fork the repository and create a branch from `main`.
2. Make sure stable Rust is installed (MSRV 1.70).
3. Run the tests before and after your changes:

   ```bash
   cargo test --workspace
   cargo run -p foxgui --example hello_world
   ```

## Code standards

Before opening a pull request, make sure everything is clean:

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Principles this project upholds:

- **Core with no external dependencies** and no `unsafe`
  (`#![forbid(unsafe_code)]`). Backends live in separate crates.
- **No global state.** GUI state is owned by the `FoxGui` instance.
- **Minimal but expressive public API**, idiomatic Rust, and
  documented (doc comments in English, identifiers in English).
- **Documentation language:** doc comments are written in English;
  `README.md` is in English with `README.id.md` as its Indonesian
  companion; internal documents under `docs/` may stay in
  Indonesian.
- **Window style:** the closure style is the primary way to fill a
  window — `gui.window("Title").show(|gui| { ... })`. The
  `begin()`/`window_end()` pair remains supported, but new code,
  examples, and documentation should prefer `show(...)`.
- **Readability over premature optimization.** Avoid abstractions
  that are not needed yet.
- Original design: do not copy code or APIs from other GUI
  libraries.

## Adding a widget

1. Create a new file in `crates/foxgui/src/widgets/` and register it
   in `crates/foxgui/src/widgets/mod.rs`.
2. A widget is a method on `FoxGui` that: computes its size,
   allocates an area (`self.allocate(...)`), processes input
   (`self.interact(id, rect)`), records draw commands, and returns a
   `Response`. See `button.rs` for the smallest example.
3. Widget values are owned by the application (`&mut` parameters),
   not by the library.
4. Add a frame-simulation integration test in
   `crates/foxgui/tests/`.

## Pull requests

- Explain *why* the change is needed, not just *what* it does.
- One topic per PR; large changes should be discussed in an issue
  first.
- Update `CHANGELOG.md` in the `Unreleased` section for
  user-visible changes.
- All contributors follow [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).
