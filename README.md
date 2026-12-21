# FoxGui

**English** | [Bahasa Indonesia](README.id.md)

A clean, modular, human-friendly *immediate-mode* GUI library for
Rust — inspired by the general immediate-mode GUI concept, with an
original FoxGui API design.

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
![MSRV](https://img.shields.io/badge/MSRV-core%201.70%20%7C%20backend%201.87-orange.svg)

> **Status: MVP + backend prototype (v0.2.0).** The GUI core is
> fully functional and tested, and the first official backend
> (`foxgui-backend-wgpu`, wgpu + winit) can open a real window with
> interactive widgets. The core stays completely separate from any
> backend: its output is a *draw list* your chosen backend draws,
> and the headless examples print the draw commands.

## The basic idea

There is no widget tree stored by the library. Every frame, the
application redescribes its UI and reacts immediately to widget
interaction results. Widget values (bool, numbers, strings) stay
owned by your application.

```rust
use foxgui::{FoxGui, Input};

let mut gui = FoxGui::new();
let mut enabled = true;

// `input` normally comes from a platform backend (winit, SDL, ...).
// Here we use empty input so the example runs headless.
let input = Input::default();
gui.begin_frame(input);

// The closure `show(...)` form is FoxGui's primary window style:
// it is impossible to forget to close the window.
gui.window("Demo Window").show(|gui| {
    gui.label("Hello from FoxGui!");

    if gui.button("Click Me").clicked() {
        println!("Button clicked");
    }

    gui.checkbox("Enabled", &mut enabled);
});

// The draw list goes to your renderer backend.
let draw_data = gui.end_frame();
assert!(!draw_data.is_empty());
```

The example above is identical to the main doctest in
`crates/foxgui/src/lib.rs`, so `cargo test` always verifies that it
compiles and runs. The `begin()`/`window_end()` pair remains fully
supported as an alternative style for control flow that does not
fit a closure, and is also a doctest in the same file.

## Features

- **Frame lifecycle** — `begin_frame(input)` → build UI →
  `end_frame()` produces `DrawData`.
- **Basic input** — mouse position, mouse buttons
  (pressed/released/held), keyboard, typed text, scroll, delta
  time, window size. A platform backend translates events into the
  `Input` struct; the core does not depend on winit/SDL/etc.
- **Widgets** — `label`, `button`, `checkbox`, `slider` (plus
  `slider_int`), `text_input` (click to focus, typing,
  Backspace/Delete, cursor, Home/End), `separator`, and `window`
  (draggable title bar, collapse via chevron/double-click,
  edge/corner resize, content clipping, vertical scrollbar plus
  mouse-wheel scrolling clamped to the content bounds). Clicking a
  checkbox label toggles it, clicking a text-input label focuses
  it, and clicking a slider label only focuses it — the value
  changes only when a drag starts on the track.
- **Layout** — vertical by default, `gui.horizontal(|gui| { ... })`
  for side-by-side, spacing, padding, and a manually settable
  layout cursor.
- **ID system** — deterministic hash of the label plus an ID stack
  (`push_id`/`pop_id`), including the `##` separator that splits
  display text from identity: `"Save##a"` and `"Save##b"` look the
  same but are different widgets. Two interactive widgets with the
  same Id in one frame panic with a message naming the label
  instead of silently sharing state; the same label in different
  scopes is fine.
- **Internal state** — hovered/active/focused widgets, text cursor
  positions, and window positions, all per `FoxGui` instance (no
  global state). Only `text_input` and sliders take keyboard
  focus; clicking anything else releases it, so
  `wants_keyboard_input()` is only `true` while a keyboard
  consumer is focused. Active/focused widgets that disappear next
  frame (conditional UI) are cleaned up automatically, persistent
  state of content inside a collapsed window is retained while it
  keeps being built, and state for long-unseen widgets/windows is
  dropped so it does not leak memory.
- **Window occlusion** — the topmost window under the mouse wins
  clicks and scroll; clicks on a window body do not fall through
  to the application (`wants_mouse_input()`), and widgets under a
  window receive no interaction. Gating uses the previous frame's
  window arrangement, so there is a one-frame lag for windows that
  just appeared or moved.
- **Draw commands** — rects (including rounded corners and
  borders), circles, lines, text, and clipping
  (`PushClip`/`PopClip`) in painter's order. `PushClip` carries
  the effective clip already intersected by the core with its
  parent, the same clip used for hit-testing.
- **Style** — RGBA colors, font size, spacing, padding, rounding,
  borders; changeable any time via `gui.style_mut()`.
- **Response** — every widget returns a `Response` with
  `clicked()`, `hovered()`, `changed()`, `focused()`, and
  `rect()`.
- **Input correctness** — AltGr characters (Ctrl+Alt) are typed
  text, not shortcuts; key repeats batched into one frame all
  apply; non-finite input values are sanitized at `begin_frame`
  so NaN/inf never reaches draw commands; unbalanced
  `push_id`/layout scopes panic instead of leaking; and widgets
  inside a collapsed window never mutate application values.

## Design principles

- KISS and separation of concerns: UI data, input, layout, draw
  commands, and rendering are strictly separated.
- The core has **no external dependencies at all**, no `unsafe`
  (`#![forbid(unsafe_code)]`), and no global state.
- The public API is as small as possible while staying expressive,
  and idiomatic Rust (ownership and borrowing, consuming builders,
  layout closures).
- Readability over premature optimization.

## Repository structure

FoxGui is a Cargo workspace with two crates:

- **`crates/foxgui`** — the core: layout, interaction, state, draw
  list. **Zero external dependencies**, no `unsafe`, no global
  state.
- **`crates/foxgui-backend-wgpu`** — the first official backend: a
  wgpu renderer for `DrawData` (shapes + glyphon/system-font text)
  and winit integration translating events into `Input`,
  following the exact contract in
  [`docs/backend-contract.md`](docs/backend-contract.md)
  (in Indonesian).

```text
foxgui/
├── Cargo.toml              # workspace (shared dependency versions)
├── README.md  README.id.md  LICENSE  CONTRIBUTING.md  CHANGELOG.md
├── docs/
│   ├── architecture.md
│   └── backend-contract.md # exact contract for backend authors
└── crates/
    ├── foxgui/             # core, zero dependencies
    │   ├── src/            # context, input, layout, draw, widgets, ...
    │   ├── examples/       # headless examples (hello_world, demo, ...)
    │   └── tests/          # frame-simulation integration tests
    └── foxgui-backend-wgpu/
        ├── src/            # app, platform, renderer, text (real measurer)
        └── examples/
            └── demo_window.rs  # a real window, interactive widgets
```

The reasoning behind the architecture is in
[`docs/architecture.md`](docs/architecture.md) (in Indonesian).

## Trying it

Requires stable Rust. The core alone has MSRV 1.70; the wgpu
backend needs Rust >= 1.87 (a wgpu 30 requirement).

Real window demo (wgpu + winit):

```bash
cargo run -p foxgui-backend-wgpu --example demo_window
```

Headless core examples (no window/GPU) and tests:

```bash
cargo run -p foxgui --example hello_world
cargo run -p foxgui --example basic_widgets
cargo run -p foxgui --example demo
cargo test --workspace
```

## Limitations & next steps

- **The backend is still a prototype.** One window, continuous
  redraw bounded by vsync while visible, no MSAA. Frames that
  cannot be presented are skipped with backoff and do not consume
  input; startup/fatal failures are reported by `try_run` as
  `BackendError`.
- **Text uses real font metrics.** The wgpu backend draws text
  with glyphon/cosmic-text (system fonts, glyphon's internal
  atlas) and the runner automatically installs a
  `CosmicTextMeasurer` sharing one `FontSystem` with the renderer,
  so the width layout measures is the width drawn; measurements
  are cached per text+size. The font family can be chosen via
  `AppConfig::font_family`. If the machine has no system fonts,
  measurement falls back to the core's deterministic approximation
  (`ApproxTextMeasurer`, still the core default without a backend)
  and text may not draw — no font is bundled.
- **The backend contract is locked** (coordinates/DPI, sRGB
  colors, draw-command semantics, lifecycle guards, text
  measurement) in
  [`docs/backend-contract.md`](docs/backend-contract.md) and
  implemented by the wgpu + winit backend.
- Single-line text input with selection (Shift+arrows, drag,
  double-click word, Ctrl/Cmd+A), but without clipboard or IME yet.
  The cursor moves and deletes by grapheme cluster (combining
  accents, ZWJ emoji, flags, skin tones, keycaps, CRLF) using a
  small home-grown segmentation in the core — a practical subset
  of UAX #29, not a full implementation, so the core stays
  dependency-free.
- Not yet: window close, menus, tables, docking, multi-line text,
  and accessibility.

## Versioning & stability

FoxGui follows [Semantic Versioning](https://semver.org/). Both
crates share one version and are released together. While the
version is below 1.0, the API may still evolve:

- **Breaking changes** (removed/renamed public items, changed
  signatures or semantics, new fields on exhaustive structs such
  as `Style`/`Colors`) ship only in a **minor** release
  (0.2 → 0.3) and are called out in
  [CHANGELOG.md](CHANGELOG.md). Patch releases (0.2.0 → 0.2.1)
  never break the public API.
- Types marked `#[non_exhaustive]` (input/draw enums, `Input`,
  `DrawData`, `Modifiers`, backend `AppConfig`/`FontConfig`,
  `BackendError`, ...) may gain variants or fields in any release;
  construct them via `Default`/constructors/builders and match
  enums with a wildcard arm.
- **Public dependencies:** `wgpu` and `winit` types appear in the
  backend's public API, so the backend re-exports the exact
  versions it is built against as `foxgui_backend_wgpu::wgpu` and
  `foxgui_backend_wgpu::winit` — use those instead of declaring
  your own dependency. Bumping either to a new major version is a
  breaking change (minor release before 1.0). The core crate has
  no dependencies at all.
- **MSRV:** core 1.70, backend 1.87. Raising the MSRV is treated
  as a breaking change (minor release before 1.0) and noted in
  the changelog; it is never raised in a patch release.

The public API lives at each crate's root (plus
`foxgui::prelude` for the common application types); implementation
modules are crate-private.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). All contributors are
expected to follow the [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).

## License

MIT — see [LICENSE](LICENSE).
