# Changelog

All notable changes to FoxGui are documented in this file.
The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Planned

- Clipboard and IME support for `text_input`; on-demand
  redraw invalidation in the backend runner.

## [0.2.0] - 2026-12-21

### Added

- **`foxgui::prelude`** with the common application types in one
  import, and backend re-exports of its public dependencies:
  `foxgui_backend_wgpu::wgpu` and `foxgui_backend_wgpu::winit`
  are the exact versions the backend is built against, so
  embedders never guess a matching version. The platform helpers
  (`InputAccumulator`, `map_key`, `physical_to_logical`,
  `scroll_to_core`) are exported from the backend root.
  `AppConfig` gained `with_title`/`with_size`/`with_clear_color`/
  `with_font_family`/`with_max_frames` builder methods, and
  `Id::raw()` exposes the raw hash for debugging.
- **`try_run` with structured backend errors**: the wgpu/winit
  runner now reports startup and fatal runtime failures as
  `BackendError` (event loop, window, surface, adapter, device,
  unsupported surface, device lost, validation) instead of
  panicking. `run` remains as a panicking wrapper.

- **Text selection in `text_input`**: Shift+arrows and
  Shift+Home/End extend the selection by grapheme cluster,
  Ctrl/Cmd+A selects all, dragging in the field selects,
  double-click selects a word, Shift+click extends, and a plain
  click clears the selection. Typing, Backspace, and Delete
  replace/remove the selection as a whole; plain arrows collapse
  it to the correct end. The highlight is drawn behind the text
  in the new `Colors::selection` color, and
  `Response::has_selection` reports it. New input plumbing:
  `Input::modifiers` (`Modifiers`: shift/ctrl/alt/super, filled by
  the winit backend from `ModifiersChanged`) and `Key::A`.
  Clipboard and IME are still to come.

- **Grapheme-cluster text cursor**: `text_input`
  arrows, Backspace, and Delete move/remove whole grapheme
  clusters (combining accents, ZWJ emoji, flags, skin tones,
  keycaps, CRLF), and mouse clicks place the cursor on the nearest
  cluster boundary. Segmentation is a small home-grown practical
  subset of UAX #29 in the core (`grapheme.rs`) — no new
  dependency, so the core stays dependency-free; complex-script
  rules are approximated.
- **Bilingual documentation**: `README.md` is now
  English with `README.id.md` as the Indonesian companion (linked
  at the top of both); code doc comments in both crates are in
  English; `CHANGELOG.md` and `CONTRIBUTING.md` are in English as
  public documents; internal `docs/*.md` stay in Indonesian.

- **Closure window style is primary**:
  `gui.window("...").show(|gui| { ... })` is the style taught first
  in the README and the main doctest; `begin()`/`window_end()`
  remain fully supported as a documented alternative.

- **Window widgets & polish**: windows can be collapsed
  (chevron on the right of the title bar or double-clicking the title
  bar; collapsed content is not drawn and not interactive, and
  `begin()` still returns `true`), resized from the right/bottom
  edges and the bottom-right corner with a persistent size and a
  `MIN_WINDOW_SIZE` minimum bound, and have a vertical scrollbar
  (proportional thumb that can be dragged, clicking the track jumps
  by a page) shown only when the content exceeds the viewport.
  Mouse-wheel scrolling is now clamped to the measured content
  bounds. New APIs: `WindowBuilder::initial_position`/`initial_size`
  (initial values that are then owned by the user),
  `WindowBuilder::collapsed`/`default_collapsed`,
  `FoxGui::is_window_collapsed`/`set_window_collapsed`,
  `FoxGui::with_id`/`with_id_index`, and `DrawData::mouse_cursor`
  (`MouseCursor`: the core requests a cursor shape — resize/I-beam —
  and the backend applies it; the winit runner already does).

- **Real text metrics + glyphon font atlas**:
  `CosmicTextMeasurer` in the wgpu backend shares the same
  cosmic-text `FontSystem` as the glyphon renderer and builds
  shaping buffers through the same helper, so the width measured by
  the core layout matches the width that is drawn; line box height
  is `font_size * 1.2` on both sides, and measurement results are
  cached per text+size (512-entry limit). The runner installs it
  automatically before the first frame; the font family is chosen
  via `AppConfig::font_family` (a preference, with cosmic-text font
  fallback if it is not installed). Without system fonts,
  measurement falls back to the core approximation and does not
  panic; there are no bundled fonts. `SharedFontSystem`,
  `FontConfig`, and `LINE_HEIGHT_SCALE` are exported by the backend;
  `WgpuRenderer::with_text`/`text_measurer` are for use outside the
  runner.
- **wgpu + winit backend** (`crates/foxgui-backend-wgpu`):
  window runner + frame loop, translation of winit events into
  `Input` (physical coordinates divided by the DPI scale, scroll,
  keyboard, text), and a wgpu renderer for `DrawData` following
  `docs/backend-contract.md` — rounded rects + inner borders,
  circles, butt-cap lines, effective scissor clipping, exact
  painter's order, linear colors for sRGB targets. Text is drawn
  with glyphon (system fonts). Interactive demo:
  `cargo run -p foxgui-backend-wgpu --example demo_window`.
- **Cargo workspace migration**: the core moved intact to
  `crates/foxgui` (API unchanged, still zero dependencies), with
  shared dependency versions in `workspace.dependencies` (wgpu 30 —
  chosen because glyphon 0.12 depends on it — winit 0.30,
  glyphon 0.12).

- **Written backend contract** in `docs/backend-contract.md`
 : logical
  pixel coordinates with a top-left origin, the division of DPI
  responsibilities, the sRGB color space with straight alpha,
  border/rounding/line/text/clip semantics, draw order, and API
  evolution rules.
- `Input::pixels_per_point` (default `1.0`, sanitized by the core)
  and `DrawData::pixels_per_point`: the backend converts physical
  events to logical ones, the core does not multiply any geometry,
  and the renderer multiplies logical geometry into physical
  geometry exactly once.
- `TextMeasurer` trait + `ApproxTextMeasurer` (`text` module): a
  font backend installs real metrics via
  `FoxGui::set_text_measurer` (closures are also accepted) and all
  widgets use it; the built-in approximation remains the default.
  `FoxGui::measure_text_at` for measuring at a specific size.
- `Color::to_linear_f32_array` for linear pipelines; the `Color`
  documentation now states sRGB + straight alpha explicitly.

- `Rect::intersection` for the intersection of two rects (the basis
  for nested clipping).

### Changed

- **Public API surface narrowed before it freezes**: implementation
  modules in both crates are now crate-private — the public API is
  each crate's root re-exports (plus `foxgui::prelude`), one path
  per type. Backend tessellation types are internal. `Id`'s raw
  field is private (use `Id::raw()` for debugging). `AppConfig`,
  `FontConfig`, and `Modifiers` are `#[non_exhaustive]`:
  construct them via `Default`/constructors/builders
  (`AppConfig::default().with_title(...)`,
  `FontConfig::with_family(...)`, `Modifiers::new(...)`) instead
  of struct literals, so future options are not breaking.
  `Style`/`Colors` deliberately remain exhaustive for
  struct-literal customization. Panic and `#[must_use]` messages
  are in English, like the rest of the public surface.
- `AppConfig` gained a `font_family: Option<String>` field (default
  `None` = system sans-serif). Vertical centering of
  `text_input` text and window titles now uses the measured line
  box height instead of `font_size`, for consistency with a real
  font measurer.
- `DrawCommand`, `Key`, and `MouseButton` are now
  `#[non_exhaustive]`: code that `match`es these enums must include
  a wildcard `_` arm (backends ignore variants they do not know
  yet).
- `Input`, `DrawData`, and `DrawSummary` are now
  `#[non_exhaustive]`: `Input` is constructed from
  `Input::default()`/`Input::new(...)` and then its fields are
  modified, rather than via a struct literal. This allows new
  fields to be added without a further breaking change.
- **Lifecycle guards enforced in all builds**: widgets
  outside a frame, double `begin_frame`, `end_frame` without
  `begin_frame`, `window_end` without an open window, and
  unbalanced `pop_id`/layout now panic with a clear message, not
  just `debug_assert`. `WindowBuilder`, `Button`, and `Label` are
  now `#[must_use]`, and the `begin() == false` contract is defined
  (nothing is pushed, `window_end` must not be called).

### Fixed

- **Hot-path performance**: text hit-testing (click/drag in a
  `text_input`) now binary-searches grapheme boundaries instead of
  measuring every prefix — a click in a 504-character field takes
  ~15 measurer calls instead of ~509, with identical cursor
  placement. Grapheme boundary iteration no longer allocates, and
  an idle focused 1,000-character field allocates 3 times per frame
  instead of 44. A typical UI frame allocates 13 times instead of
  27 (12 with the new `FoxGui::recycle_draw_data`, which backends
  can use to return the draw-list buffer for reuse; the wgpu
  backend does). Suppressed content no longer allocates strings.
  In the wgpu backend, vertex serialization performs no per-vertex
  allocations (649 → 0 for one bordered rounded rect), all segments
  are recorded into one command encoder with one `queue.submit`
  per frame, the vertex buffer is persistent and only grows, and
  shaped text is cached (bounded) so unchanged text is not
  re-shaped every frame. Window titles are borrowed instead of
  copied per frame, so a `WindowBuilder` can no longer outlive the
  title string it was created from.
- **Skipped frames no longer consume input**: the runner acquires
  the surface texture before running the UI frame. When a frame
  cannot be presented (occluded/minimized window, surface timeout,
  outdated/lost surface), the UI closure is not called and
  accumulated clicks, keys, text, and scroll are held for the next
  presented frame. Outdated/lost surfaces are reconfigured or
  recreated and acquisition is retried once. While frames keep
  being skipped, redraws back off exponentially (16 ms up to
  250 ms) and the event loop waits, so an occluded window no
  longer busy-loops. A GPU validation error or lost device stops
  the runner with a `BackendError` instead of being silently
  discarded forever.

- **AltGr text and key repeats**: characters produced with AltGr
  (Ctrl+Alt, as Windows reports it) are inserted as typed text
  instead of being swallowed as a shortcut, in both the core and
  the winit backend; plain Ctrl/Cmd shortcuts still never leak
  into text, and AltGr+A does not trigger select-all.
  `keys_pressed` now keeps one entry per press event including
  repeats, so two Backspaces batched into one frame delete twice
  and repeated slider arrows step per event.
- **Input sanitization at one point**: `begin_frame` sanitizes
  `window_size`, `mouse_pos`, `scroll_delta`, `delta_time`, and
  `pixels_per_point` (clamped to `0.1..=16.0`), and explicit
  window positions are sanitized like sizes, so NaN/inf can no
  longer reach layout, scroll state, or `DrawData`. A NaN scroll
  delta no longer resets a window's scroll position. Reasonable
  values pass through unchanged.
- **Unbalanced push/pop stacks panic**: a `push_id` or
  `begin_horizontal`/`begin_vertical` left open inside a window
  panics at `window_end` (including collapsed/suppressed
  windows), and one left open at the top level panics at
  `end_frame`, instead of silently shifting the identity/layout
  of everything after it. Scopes opened before a window and
  closed after it remain valid.
- **Suppressed widgets do not mutate values**: sliders inside a
  collapsed window no longer clamp the application's value (or
  report `changed`) while invisible; clamping applies from the
  first visible frame and reports `changed` then. Slider
  `changed` now means the value really moved, however small.

- **Duplicate interactive Ids are now detected**: building two
  interactive widgets (button, checkbox, slider, text input,
  window) with the same Id in one frame panics with a message
  naming the label and how to disambiguate (`##unique` suffix,
  `push_id`/`with_id` scopes, `with_id_index`), instead of the
  two widgets silently sharing hover/active/focus and persistent
  state. The same label in different scopes remains fine, and
  non-interactive widgets (label, separator) may repeat freely.
- **Keyboard focus belongs to keyboard consumers only**: only
  `text_input` and `slider`/`slider_int` take keyboard focus.
  Clicking a button, checkbox, window title bar or body, a label,
  or empty space releases any previous text/slider focus, so
  `wants_keyboard_input()` no longer stays `true` after clicking
  around the GUI. `Response::focused` is now always `false` for
  non-keyboard widgets.
- **Suppressed and programmatic window state is retained**:
  `set_window_collapsed` before a window first appears is no
  longer forgotten after an empty frame, and windows/widgets
  inside a collapsed window keep their position, scroll, collapse
  state, and text cursor for as long as they keep being built,
  while active/keyboard focus is still cleared when content
  becomes suppressed. State that stops being built entirely is
  still collected after the retention period.

- Four critical correctness issues, each with a regression test in
  `tests/critical_regressions.rs`:
  - **K1** — `active`/`focused` state no longer gets stuck when a
    widget disappears from the next frame (conditional UI); cleanup
    is based on the last-seen frame in `end_frame`, including
    garbage collection of window/text-cursor state after 3600
    unseen frames.
  - **K2** — Window occlusion/z-order model: the topmost window
    under the mouse wins clicks and scrolling (gating based on the
    previous frame's window ordering), widgets under a window are
    blocked, and `wants_mouse_input()` is correct over a window
    body.
  - **K3** — Nested clips are now intersected; `PushClip` emits the
    effective clip and its semantics for backends are defined
    explicitly, and push/pop pairs are always balanced.
  - **K4** — Sliders do not panic on reversed/NaN/inf ranges and do
    not produce NaN draw commands (sanitization semantics are
    documented); `slider_int` uses integer/`f64` arithmetic so
    values above 2^24 do not change silently without interaction.

- Slider/text label areas: clicking a slider label no
  longer jumps the value to the maximum (the label only gives
  focus; the value changes only if the drag starts on the track),
  clicking a `text_input` label gives focus without changing the
  text/cursor, and hover is consistent across the whole widget rect
  including the label. Clicking a checkbox label still toggles it.
- Windows opened in sequence now cascade (from
  already-known windows, not ones currently open), and title-bar
  dragging is clamped so the title bar always remains reachable
  within the draw area.
- Numeric style values are sanitized in
  `begin_frame` (negative/NaN fonts no longer produce negative
  geometry), vertical columns inside a horizontal row consume their
  content width, empty horizontal rows add no spacing, and
  `set_cursor_pos` synchronizes the layout start point.
- The limitation that custom widgets can
  only compose built-in widgets is now stated explicitly.

## [0.1.0] - 2026-12-21

First MVP release.

### Added

- Single-crate immediate-mode GUI core, with no external
  dependencies, no `unsafe`, and no global state.
- Frame lifecycle `begin_frame` / `end_frame` with `DrawData`
  output.
- Platform-agnostic input: mouse, keyboard, text, scroll, delta
  time, window size.
- Widgets: label, button, checkbox, slider, slider_int, text_input,
  separator, window (draggable title bar, clipping, scroll).
- Cursor-based vertical/horizontal layout, spacing, and padding.
- ID system with deterministic hashing, an ID stack, and the `##`
  separator.
- Style: RGBA colors, font size, spacing, rounding, borders.
- Draw commands: rounded rect + border, circle, line, text,
  clipping.
- `Widget` trait for custom widgets via `gui.add(...)`.
- Headless examples: `hello_world`, `basic_widgets`, `demo`.
- Unit tests, frame-simulation integration tests, and doctests.
