# Contributing to FoxGui

Thanks for your interest in contributing! FoxGui is an open-source
project that grows incrementally; small, tidy contributions are
greatly appreciated.

## Getting started

1. Fork the repository and create a branch from `main`.
2. Make sure stable Rust is installed (MSRV: core 1.70,
   backend 1.87).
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
- **Public language is English**: doc comments, panic/error
  messages, `#[must_use]` notes, examples, templates, and the code
  of conduct. Internal documents under `docs/` may stay in
  Indonesian, as may `README.id.md`.

## Versioning, MSRV, and public dependencies

Both crates share one version and are released together, following
Semantic Versioning. Before 1.0:

- Breaking public-API changes ship only in a minor release and are
  called out in `CHANGELOG.md`; patch releases never break the API.
- `#[non_exhaustive]` types may gain variants/fields in any
  release. Prefer marking new config/error/input types
  `#[non_exhaustive]` with a `Default`/constructor/builder path.
- `wgpu` and `winit` are public dependencies of the backend: they
  are re-exported (`foxgui_backend_wgpu::wgpu`/`::winit`) so users
  never guess a matching version. Bumping either to a new major
  version is a breaking change.
- MSRV is core 1.70 / backend 1.87. Raising it is a breaking
  change (minor release, changelog entry), never a patch release.
  CI checks both MSRVs.
- The public API lives at each crate's root (plus
  `foxgui::prelude`); implementation modules stay crate-private,
  so internal reorganization is not a breaking change.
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

## Release checklist (maintainers)

Both crates share one version (`workspace.package.version` in the
root `Cargo.toml`) and are released together.

1. Move the `Unreleased` entries in `CHANGELOG.md` into a dated
   section for the new version; start a fresh `Unreleased` section.
2. Bump `workspace.package.version` and the `foxgui` version
   requirement in `workspace.dependencies` to the same value, and
   update the version mentioned in `README.md` / `README.id.md`.
3. Verify everything is clean:

   ```bash
   cargo fmt --all -- --check
   cargo clippy --workspace --all-targets --locked -- -D warnings
   cargo test --workspace --locked
   RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked
   ```

4. Verify the packages (file lists must include `LICENSE-MIT` and
   no internal files):

   ```bash
   cargo package --list -p foxgui
   cargo package --list -p foxgui-backend-wgpu
   cargo package -p foxgui --locked
   ```

   The backend `.crate` file can only be produced once the core
   crate of the same version exists on crates.io: `cargo package`
   checks that every dependency resolves from the registry, so
   before the first core publish it fails with "no matching
   package named `foxgui` found" even with `--no-verify`. Until
   then, `cargo package --list -p foxgui-backend-wgpu` is the
   file-list/metadata check, and the publish order in step 6 is
   what unblocks it.
5. Commit, then tag `vX.Y.Z` and push the tag. The release
   workflow checks that the tag matches the workspace version,
   re-runs the verification, and creates the GitHub Release.
6. Publish to crates.io in dependency order — core first, then
   the backend (this needs the maintainer's crates.io token):

   ```bash
   cargo publish -p foxgui
   # wait until the new foxgui version is visible on crates.io
   cargo publish -p foxgui-backend-wgpu
   ```
