//! [`FoxGui`]: the main context that drives the frame lifecycle.
//!
//! A single `FoxGui` instance holds all GUI state (style, active frame
//! input, ID stack, layout stack, interaction state, and draw list).
//! There is no global state, so several instances can live side by
//! side, for example for tests or separate UIs.

use crate::draw::{DrawCommand, DrawData, DrawList, MouseCursor};
use crate::geometry::{Rect, Vec2};
use crate::id::{split_label, Id, IdSet};
use crate::input::{Input, Key, MouseButton};
use crate::layout::{Direction, LayoutFrame};
use crate::response::Response;
use crate::state::{scrollbar_geom, GuiState, WindowFrame};
use crate::style::{Color, Style};
use crate::text::{sanitize_font_size, sanitize_measured, ApproxTextMeasurer, TextMeasurer};

/// The main FoxGui context.
///
/// Usage pattern for each frame:
///
/// 1. [`FoxGui::begin_frame`] with [`Input`] from the backend.
/// 2. Call widgets (`label`, `button`, `window`, ...). Widgets return
///    a [`Response`] immediately; the application reacts right away.
/// 3. [`FoxGui::end_frame`] produces [`DrawData`] for the backend.
///
/// This order is enforced in all builds: calling a widget/layout
/// outside a frame, a double
/// `begin_frame`, or `end_frame` without `begin_frame` panics with a
/// clear message instead of silently going wrong. Pure queries
/// ([`FoxGui::style`], [`FoxGui::measure_text`],
/// [`FoxGui::wants_mouse_input`], etc.) may still be called at any time.
pub struct FoxGui {
    style: Style,
    /// Custom text measurer from the backend; `None` = the built-in
    /// allocation-free approximation. A trait object is used so the
    /// backend's font type does not leak into a generic `FoxGui`
    /// parameter that every user would have to carry; the cost is one
    /// virtual call per measurement.
    text_measurer: Option<Box<dyn TextMeasurer + Send>>,
    input: Input,
    draw_list: DrawList,
    /// Spare draw-list buffer handed back through
    /// [`FoxGui::recycle_draw_data`]. Swapped in at `end_frame`
    /// so its capacity is reused instead of regrown each frame.
    recycled_draw_list: DrawList,
    /// Reusable scratch for grapheme boundaries during text
    /// hit-testing; capacity is retained across frames.
    boundary_scratch: Vec<usize>,
    state: GuiState,
    id_stack: Vec<Id>,
    layout_stack: Vec<LayoutFrame>,
    clip_stack: Vec<Rect>,
    /// Currently open windows, innermost last. Each frame carries the
    /// geometry/collapse status used to finalize window_end.
    window_stack: Vec<WindowFrame>,
    /// Cursor shape requested by a widget this frame.
    mouse_cursor: MouseCursor,
    /// Rects of the windows completed in the last frame, in draw order
    /// (later = on top). Used for occlusion gating: this frame's
    /// hit-tests may only be won by the topmost window under the mouse
    /// according to the previous frame's arrangement (see
    /// `mouse_reaches`).
    prev_windows: Vec<(Id, Rect)>,
    /// Rects of windows already started in the active frame, in draw
    /// order.
    current_windows: Vec<(Id, Rect)>,
    /// Topmost previous-frame window under the mouse, computed
    /// once in `begin_frame` (the mouse position and the previous
    /// arrangement are both fixed for the frame) instead of being
    /// rescanned for every widget in `mouse_reaches`.
    top_window_under_mouse: Option<Id>,
    /// Whether that topmost window has already been started (and
    /// registered) in the active frame. Only ever flips to `true`
    /// within a frame, as windows register.
    top_window_started: bool,
    /// Last `mouse_reaches` result for a window-owned widget:
    /// `(owner, reachable)`. Consecutive widgets usually share an
    /// owner, so this turns the previous-arrangement scan into a
    /// single comparison in the common case. Reset each frame.
    mouse_reach_cache: Option<(Id, bool)>,
    /// Interactive widget Ids already built in the active frame.
    /// A second interactive widget with the same Id in one frame is
    /// an application bug (the two would silently share state), so
    /// registering it panics; see `register_interactive_id`.
    seen_interactive_ids: IdSet,
    frame_active: bool,
    frame_count: u64,
    elapsed_time: f32,
}

impl Default for FoxGui {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for FoxGui {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FoxGui")
            .field("style", &self.style)
            .field("has_custom_text_measurer", &self.text_measurer.is_some())
            .field("input", &self.input)
            .field("frame_active", &self.frame_active)
            .field("frame_count", &self.frame_count)
            .field("elapsed_time", &self.elapsed_time)
            .finish_non_exhaustive()
    }
}

impl FoxGui {
    /// Creates a new context with the default style.
    pub fn new() -> Self {
        Self::with_style(Style::default())
    }

    /// Creates a new context with a given style.
    pub fn with_style(style: Style) -> Self {
        Self {
            style,
            text_measurer: None,
            input: Input::default(),
            draw_list: DrawList::new(),
            recycled_draw_list: DrawList::new(),
            boundary_scratch: Vec::new(),
            state: GuiState::default(),
            id_stack: Vec::new(),
            layout_stack: Vec::new(),
            clip_stack: Vec::new(),
            window_stack: Vec::new(),
            mouse_cursor: MouseCursor::Default,
            prev_windows: Vec::new(),
            current_windows: Vec::new(),
            top_window_under_mouse: None,
            top_window_started: false,
            mouse_reach_cache: None,
            seen_interactive_ids: IdSet::default(),
            frame_active: false,
            frame_count: 0,
            elapsed_time: 0.0,
        }
    }

    /// The active style.
    pub fn style(&self) -> &Style {
        &self.style
    }

    /// The active style, mutable; applies to subsequent widgets.
    pub fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }

    /// The active frame's input.
    pub fn input(&self) -> &Input {
        &self.input
    }

    /// Number of frames started since the context was created.
    pub fn frame_count(&self) -> u64 {
        self.frame_count
    }

    /// Total elapsed time (sum of all frames' `delta_time`), in seconds.
    pub fn elapsed_time(&self) -> f32 {
        self.elapsed_time
    }

    /// Whether a keyboard-consuming widget holds keyboard focus
    /// (the backend can use this to decide whether to forward
    /// keystrokes).
    ///
    /// Only `text_input` and `slider`/`slider_int` take keyboard
    /// focus. Clicking a button, checkbox, window title bar or
    /// body, a label, or empty space does not set this value and
    /// releases any previous text/slider focus instead. The value
    /// reflects the last frame built; if the focused widget
    /// disappears from a frame, focus is cleared in that frame's
    /// [`FoxGui::end_frame`], so this value does not stick at `true`
    /// forever.
    pub fn wants_keyboard_input(&self) -> bool {
        self.state.focused.is_some()
    }

    /// Whether the mouse is over / pressing the GUI, so the backend
    /// must not forward the click to the application behind it.
    ///
    /// `true` when the mouse is over an interactive widget, is
    /// pressing a widget, or is inside any window's body — including
    /// a window's empty area, not just its title bar and widgets.
    /// The mouse position and window rects used are from the last
    /// frame built (and windows already started in the active frame),
    /// so the backend should read this value after `end_frame` to
    /// decide routing of the next event.
    pub fn wants_mouse_input(&self) -> bool {
        if self.state.hot.is_some() || self.state.active.is_some() {
            return true;
        }
        let mouse = self.input.mouse_pos;
        self.prev_windows
            .iter()
            .chain(self.current_windows.iter())
            .any(|(_, rect)| rect.contains(mouse))
    }

    /// Clears the current keyboard focus.
    pub fn clear_focus(&mut self) {
        self.state.focused = None;
    }

    // -----------------------------------------------------------------
    // Frame lifecycle
    // -----------------------------------------------------------------

    /// Starts a new frame with input from the backend.
    ///
    /// After this, call widgets, then finish with
    /// [`FoxGui::end_frame`].
    ///
    /// The input is sanitized here at one point: non-finite or
    /// out-of-range `window_size`, `mouse_pos`, `scroll_delta`,
    /// `delta_time`, and `pixels_per_point` values are replaced or
    /// clamped (see the [`Input`] field documentation), so they
    /// never reach layout, scroll state, or [`DrawData`].
    /// `pixels_per_point` is passed through to
    /// [`DrawData::pixels_per_point`]; the core does not use that
    /// factor for any geometry. `keys_pressed` entries are kept
    /// as reported, including key repeats.
    ///
    /// # Panics
    ///
    /// Panics if the previous frame has not been ended with
    /// [`FoxGui::end_frame`].
    pub fn begin_frame(&mut self, mut input: Input) {
        assert!(
            !self.frame_active,
            "FoxGui: begin_frame called twice without end_frame in between"
        );
        // One sanitization point at the frame boundary: invalid
        // numeric input from the application/backend does not
        // propagate into geometry, scroll state, or DrawData.
        // Key repeats in `keys_pressed` are deliberately kept:
        // one entry per press event.
        input.sanitize();
        self.style.sanitize();
        self.mouse_cursor = MouseCursor::Default;
        self.seen_interactive_ids.clear();
        // A fresh left-button press releases keyboard focus unless a
        // keyboard-consuming widget (text input, slider) claims it
        // during this frame. This makes clicks on buttons,
        // checkboxes, window chrome/body, labels, and empty space
        // all release a previously focused text field.
        if input.is_mouse_pressed(MouseButton::Left) {
            self.state.focused = None;
        }
        // `delta_time` is already sanitized to a finite 0.0..=1.0.
        self.elapsed_time += input.delta_time;
        self.frame_count += 1;
        self.input = input;
        self.draw_list.clear();
        self.state.hot = None;
        self.id_stack.clear();
        self.id_stack.push(Id::ROOT);
        self.layout_stack.clear();
        self.layout_stack.push(LayoutFrame::new(
            Direction::Vertical,
            Vec2::ZERO,
            self.input.window_size.x,
        ));
        self.clip_stack.clear();
        self.clip_stack
            .push(Rect::new(Vec2::ZERO, self.input.window_size));
        self.window_stack.clear();
        self.current_windows.clear();
        // Occlusion gating is based on the previous frame's window
        // arrangement and this frame's (now sanitized) mouse
        // position; both are fixed until `end_frame`, so resolve
        // the topmost window under the mouse once here.
        let mouse = self.input.mouse_pos;
        self.top_window_under_mouse = self
            .prev_windows
            .iter()
            .rev()
            .find(|(_, rect)| rect.contains(mouse))
            .map(|(id, _)| *id);
        self.top_window_started = false;
        self.mouse_reach_cache = None;
        self.frame_active = true;
    }

    /// Ends the frame and returns the draw data for the backend.
    ///
    /// Windows forgotten to be closed with `window_end` are closed
    /// automatically so the draw list stays valid (still balance
    /// `begin()` with `window_end()`; automatic closing is a safety
    /// net, not a supported pattern). A widget that is active/focused
    /// but not drawn in this frame loses its active/focus state here,
    /// so conditional UI does not leave interactions stuck.
    ///
    /// # Panics
    ///
    /// Panics if there is no active frame (no `begin_frame` yet, or
    /// `end_frame` was already called for this frame), or if a
    /// `push_id`/`begin_horizontal`/`begin_vertical` was left
    /// unbalanced in this frame — unbalanced stacks are an
    /// application bug and must not leak into the next frame.
    pub fn end_frame(&mut self) -> DrawData {
        assert!(
            self.frame_active,
            "FoxGui: end_frame called without an active begin_frame"
        );
        while !self.window_stack.is_empty() {
            self.close_window();
        }
        // After all windows are closed, only the frame's base
        // scopes may remain. Anything deeper is an unbalanced
        // push_id/begin_horizontal/begin_vertical from application
        // code; panic loudly instead of silently discarding it.
        // Clean up first so the context stays usable if the panic
        // is caught.
        let depths = self.stack_depths();
        if depths != (1, 1, 1) {
            self.layout_stack.clear();
            self.id_stack.clear();
            self.clip_stack.clear();
            self.frame_active = false;
            self.rotate_windows();
            self.state.end_frame_cleanup(self.frame_count);
            panic!(
                "FoxGui: unbalanced push/pop at end_frame                  (id/layout/clip stack depths {depths:?}, expected (1, 1, 1));                  balance every push_id with pop_id and every                  begin_horizontal/begin_vertical with its end_ counterpart                  within the same frame"
            );
        }
        self.layout_stack.clear();
        self.id_stack.clear();
        self.clip_stack.clear();
        self.frame_active = false;
        // This frame's window arrangement becomes the basis for next
        // frame's occlusion gating, and state of vanished widgets is
        // cleaned up.
        self.rotate_windows();
        self.state.end_frame_cleanup(self.frame_count);
        DrawData {
            draw_list: self.take_draw_list(),
            window_size: self.input.window_size,
            pixels_per_point: self.input.effective_pixels_per_point(),
            mouse_cursor: self.mouse_cursor,
        }
    }

    /// Hands a finished frame's [`DrawData`] back so its draw-list
    /// buffer can be reused for a later frame instead of being
    /// dropped and regrown. Optional: backends that simply drop
    /// each frame's data still get a next-frame buffer pre-sized
    /// to the previous frame (see `take_draw_list`), at the cost
    /// of one allocation per frame. Recycling makes that zero in
    /// steady state.
    pub fn recycle_draw_data(&mut self, mut data: DrawData) {
        data.draw_list.clear();
        if data.draw_list.capacity() > self.recycled_draw_list.capacity() {
            self.recycled_draw_list = data.draw_list;
        }
    }

    /// This frame's window arrangement becomes the previous
    /// frame's. Swapping (instead of taking) keeps both buffers'
    /// capacities alive across frames.
    fn rotate_windows(&mut self) {
        std::mem::swap(&mut self.prev_windows, &mut self.current_windows);
        self.current_windows.clear();
        self.top_window_under_mouse = None;
        self.top_window_started = false;
        self.mouse_reach_cache = None;
    }

    /// Removes the finished draw list, leaving a buffer for the
    /// next frame: the recycled one when it is big enough,
    /// otherwise a fresh buffer pre-sized to this frame's
    /// capacity (one allocation instead of the logarithmic
    /// regrowth a zero-capacity buffer would pay while widgets
    /// push commands).
    fn take_draw_list(&mut self) -> DrawList {
        let recycled = std::mem::take(&mut self.recycled_draw_list);
        let spare = if recycled.capacity() >= self.draw_list.len() {
            recycled
        } else {
            DrawList::with_capacity(self.draw_list.capacity())
        };
        std::mem::replace(&mut self.draw_list, spare)
    }

    // -----------------------------------------------------------------
    // ID stack
    // -----------------------------------------------------------------

    /// The Id a widget labeled `label` will have at the current stack
    /// position. Accounts for the `##` separator (see the
    /// [`crate::Id`]).
    pub fn make_id(&self, label: &str) -> Id {
        let parent = self.id_stack.last().copied().unwrap_or(Id::ROOT);
        Id::derive(parent, split_label(label).1)
    }

    /// Pushes a new identity scope. Widgets inside it get Ids derived
    /// from `label`, so the same label in different scopes does not
    /// collide. Balance with [`FoxGui::pop_id`].
    pub fn push_id(&mut self, label: &str) {
        self.assert_frame_active("push_id");
        let id = self.make_id(label);
        self.id_stack.push(id);
    }

    /// Like [`FoxGui::push_id`], but with a numeric index (e.g. for
    /// items in a list/loop).
    pub fn push_id_index(&mut self, index: usize) {
        self.assert_frame_active("push_id_index");
        let parent = self.id_stack.last().copied().unwrap_or(Id::ROOT);
        self.id_stack.push(Id::derive_index(parent, index));
    }

    /// Ends the innermost identity scope.
    ///
    /// # Panics
    ///
    /// Panics outside a frame, or if there is no unbalanced
    /// `push_id` in this frame.
    pub fn pop_id(&mut self) {
        self.assert_frame_active("pop_id");
        assert!(
            self.id_stack.len() > 1,
            "FoxGui: pop_id without a matching push_id in this frame"
        );
        self.id_stack.pop();
    }

    /// Runs a closure inside the identity scope `label` (the closure
    /// form of [`FoxGui::push_id`]; `pop_id` cannot be forgotten).
    pub fn with_id<R>(&mut self, label: &str, content: impl FnOnce(&mut Self) -> R) -> R {
        self.push_id(label);
        let scope = self.id_stack.last().copied();
        let result = content(self);
        assert_eq!(
            self.id_stack.last().copied(),
            scope,
            "FoxGui: unbalanced push_id/pop_id inside with_id closure;              balance every push_id with pop_id inside the closure"
        );
        self.pop_id();
        result
    }

    /// Like [`FoxGui::with_id`], with a numeric index.
    pub fn with_id_index<R>(&mut self, index: usize, content: impl FnOnce(&mut Self) -> R) -> R {
        self.push_id_index(index);
        let scope = self.id_stack.last().copied();
        let result = content(self);
        assert_eq!(
            self.id_stack.last().copied(),
            scope,
            "FoxGui: unbalanced push_id/pop_id inside with_id_index closure;              balance every push_id with pop_id inside the closure"
        );
        self.pop_id();
        result
    }

    // -----------------------------------------------------------------
    // Layout
    // -----------------------------------------------------------------

    /// Current layout cursor position: where the next widget is placed.
    pub fn cursor_pos(&self) -> Vec2 {
        self.layout_stack
            .last()
            .map(|frame| frame.cursor)
            .unwrap_or(Vec2::ZERO)
    }

    /// Moves the layout cursor manually. Non-finite components
    /// keep the current cursor component instead of poisoning
    /// subsequent geometry.
    pub fn set_cursor_pos(&mut self, pos: Vec2) {
        self.ensure_layout();
        if let Some(frame) = self.layout_stack.last_mut() {
            frame.cursor = Vec2::new(
                if pos.x.is_finite() {
                    pos.x.clamp(-1_000_000.0, 1_000_000.0)
                } else {
                    frame.cursor.x
                },
                if pos.y.is_finite() {
                    pos.y.clamp(-1_000_000.0, 1_000_000.0)
                } else {
                    frame.cursor.y
                },
            );
            let pos = frame.cursor;
            // Synchronize the origin so remaining_width and used
            // width are computed from this manual position (S5).
            frame.start_x = pos.x;
            frame.start_y = pos.y;
        }
    }

    /// Width still available on the current row/column.
    pub fn available_width(&self) -> f32 {
        self.layout_stack
            .last()
            .map(|frame| frame.remaining_width())
            .unwrap_or(0.0)
    }

    /// Adds empty space equal to the default spacing.
    pub fn spacing(&mut self) {
        let amount = match self.current_direction() {
            Direction::Vertical => self.style.item_spacing.y,
            Direction::Horizontal => self.style.item_spacing.x,
        };
        self.add_space(amount);
    }

    /// Adds empty space of `amount` pixels along the active layout
    /// direction. A non-finite `amount` adds nothing.
    pub fn add_space(&mut self, amount: f32) {
        self.ensure_layout();
        let amount = if amount.is_finite() {
            amount.clamp(-1_000_000.0, 1_000_000.0)
        } else {
            0.0
        };
        let direction = self.current_direction();
        if let Some(frame) = self.layout_stack.last_mut() {
            match direction {
                Direction::Vertical => frame.cursor.y += amount,
                Direction::Horizontal => frame.cursor.x += amount,
            }
        }
    }

    /// Lays out the widgets in the closure horizontally (side by side).
    ///
    /// ```no_run
    /// # use foxgui::{FoxGui, Input};
    /// # let mut gui = FoxGui::new();
    /// # gui.begin_frame(Input::default());
    /// gui.horizontal(|gui| {
    ///     gui.button("Kiri");
    ///     gui.button("Kanan");
    /// });
    /// # let _ = gui.end_frame();
    /// ```
    pub fn horizontal<R>(&mut self, content: impl FnOnce(&mut Self) -> R) -> R {
        self.begin_horizontal();
        let result = content(self);
        self.end_horizontal();
        result
    }

    /// Lays out the widgets in the closure vertically (stacked).
    /// This is the default direction; useful for grouping inside a
    /// horizontal row.
    pub fn vertical<R>(&mut self, content: impl FnOnce(&mut Self) -> R) -> R {
        self.begin_vertical();
        let result = content(self);
        self.end_vertical();
        result
    }

    /// Starts a horizontal row manually. Balance with
    /// [`FoxGui::end_horizontal`]. The closure form
    /// [`FoxGui::horizontal`] is preferred because it cannot be left
    /// unclosed.
    pub fn begin_horizontal(&mut self) {
        self.ensure_layout();
        let (cursor, available) = match self.layout_stack.last() {
            Some(frame) => (frame.cursor, frame.remaining_width()),
            None => (Vec2::ZERO, self.input.window_size.x),
        };
        self.layout_stack
            .push(LayoutFrame::new(Direction::Horizontal, cursor, available));
    }

    /// Ends a horizontal row and advances the parent cursor downward.
    pub fn end_horizontal(&mut self) {
        let Some(frame) = self.pop_layout(Direction::Horizontal) else {
            return;
        };
        let used_width = (frame.cursor.x - frame.start_x - self.style.item_spacing.x).max(0.0);
        // An empty row does not add vertical spacing (S5).
        if used_width > 0.0 || frame.row_height > 0.0 {
            self.advance_parent(Vec2::new(used_width, frame.row_height));
        }
    }

    /// Starts a vertical column manually. Balance with
    /// [`FoxGui::end_vertical`].
    pub fn begin_vertical(&mut self) {
        self.ensure_layout();
        let (cursor, available) = match self.layout_stack.last() {
            Some(frame) => (frame.cursor, frame.remaining_width()),
            None => (Vec2::ZERO, self.input.window_size.x),
        };
        self.layout_stack
            .push(LayoutFrame::new(Direction::Vertical, cursor, available));
    }

    /// Ends a vertical column and advances the parent cursor.
    pub fn end_vertical(&mut self) {
        let Some(frame) = self.pop_layout(Direction::Vertical) else {
            return;
        };
        let used_height = (frame.cursor.y - frame.start_y - self.style.item_spacing.y).max(0.0);
        // A vertical column consumes its content width, not the full
        // available width, when inside a horizontal row (S5).
        if used_height > 0.0 || frame.max_content_width > 0.0 {
            self.advance_parent(Vec2::new(frame.max_content_width, used_height));
        }
    }

    // -----------------------------------------------------------------
    // Text measurement
    // -----------------------------------------------------------------

    /// Installs a text measurer from the font backend, replacing the
    /// built-in approximation for all widgets from the next
    /// measurement on. Call once when the backend is ready (may be
    /// outside a frame); the measurer lives as long as this context.
    ///
    /// The measurer is stored as a trait object so the backend's font
    /// type does not become a generic `FoxGui` parameter; an
    /// `Fn(&str, f32) -> Vec2` closure is also accepted (see
    /// [`TextMeasurer`]). The `Send` bound keeps `FoxGui` movable
    /// across threads as before.
    pub fn set_text_measurer(&mut self, measurer: impl TextMeasurer + Send + 'static) {
        self.text_measurer = Some(Box::new(measurer));
    }

    /// Like [`FoxGui::set_text_measurer`], for a measurer already in
    /// trait-object form (e.g. chosen by the backend at runtime).
    pub fn set_text_measurer_boxed(&mut self, measurer: Box<dyn TextMeasurer + Send>) {
        self.text_measurer = Some(measurer);
    }

    /// Removes the custom measurer and returns to the built-in
    /// approximation ([`ApproxTextMeasurer`]).
    pub fn clear_text_measurer(&mut self) {
        self.text_measurer = None;
    }

    /// Whether a custom text measurer is currently installed.
    pub fn has_custom_text_measurer(&self) -> bool {
        self.text_measurer.is_some()
    }

    /// Measures text at the active font size (`style.font_size`).
    ///
    /// Uses the custom measurer if installed, otherwise the built-in
    /// approximation of `0.6 * font_size` per character (`0.35` for
    /// spaces) with height `font_size` — deterministic and good
    /// enough for MVP layout, but not accurate for real fonts. The
    /// result is the advance width (`x`) and line box height (`y`)
    /// in logical pixels, already sanitized (never NaN/negative).
    /// A pure query: may be called outside a frame.
    pub fn measure_text(&self, text: &str) -> Vec2 {
        self.measure_text_at(text, self.style.font_size)
    }

    /// Like [`FoxGui::measure_text`], at a given `font_size` (logical
    /// pixels). A non-finite/non-positive `font_size` is treated as
    /// `0.0`.
    pub fn measure_text_at(&self, text: &str, font_size: f32) -> Vec2 {
        let font_size = sanitize_font_size(font_size);
        let measured = match &self.text_measurer {
            Some(measurer) => measurer.measure(text, font_size),
            None => ApproxTextMeasurer.measure(text, font_size),
        };
        sanitize_measured(measured, font_size)
    }

    // -----------------------------------------------------------------
    // Internal: used by the widgets in this crate
    // -----------------------------------------------------------------

    pub(crate) fn current_direction(&self) -> Direction {
        self.layout_stack
            .last()
            .map(|frame| frame.direction)
            .unwrap_or(Direction::Vertical)
    }

    /// Lifecycle guard: operations that build UI are only valid
    /// inside a frame. A violation is an application programming bug,
    /// so it panics with a clear message in all builds instead of
    /// silently creating stacks and discarding drawing.
    pub(crate) fn assert_frame_active(&self, action: &str) {
        assert!(
            self.frame_active,
            "FoxGui: {action} called outside a frame; \
             call begin_frame() first and finish with end_frame()"
        );
    }

    /// Ensures an active layout frame is available. The
    /// layout/id/clip stacks are only created by `begin_frame`;
    /// calling this outside a frame panics via
    /// [`FoxGui::assert_frame_active`].
    pub(crate) fn ensure_layout(&mut self) {
        self.assert_frame_active("widget/layout");
        debug_assert!(
            !self.layout_stack.is_empty(),
            "FoxGui: layout stack is empty inside an active frame"
        );
    }

    /// Whether UI construction is currently inside a collapsed window
    /// (or a window inside a collapsed window). Suppressed content is
    /// not drawn, not interactive, and does not advance the layout;
    /// application code inside it still runs and `begin()` still
    /// returns `true`.
    pub(crate) fn is_suppressed(&self) -> bool {
        self.window_stack
            .iter()
            .any(|frame| frame.collapsed || frame.suppressed)
    }

    /// Requests a mouse cursor shape for this frame. The backend
    /// applies it from `DrawData::mouse_cursor`.
    pub(crate) fn request_cursor(&mut self, cursor: MouseCursor) {
        self.mouse_cursor = cursor;
    }

    /// Allocates a widget area from the active layout.
    pub(crate) fn allocate(&mut self, size: Vec2) -> Rect {
        self.ensure_layout();
        if self.is_suppressed() {
            return Rect::new(self.cursor_pos(), Vec2::ZERO);
        }
        let spacing = self.style.item_spacing;
        match self.layout_stack.last_mut() {
            Some(frame) => frame.allocate(size, spacing),
            None => Rect::new(Vec2::ZERO, size),
        }
    }

    pub(crate) fn push_layout_frame(&mut self, frame: LayoutFrame) {
        self.layout_stack.push(frame);
    }

    pub(crate) fn pop_layout_frame(&mut self) -> Option<LayoutFrame> {
        self.layout_stack.pop()
    }

    fn pop_layout(&mut self, expected: Direction) -> Option<LayoutFrame> {
        self.assert_frame_active("end_horizontal/end_vertical");
        assert!(
            self.layout_stack.len() > 1,
            "FoxGui: end_horizontal/end_vertical without a matching begin in this frame"
        );
        let frame = self.layout_stack.pop()?;
        assert_eq!(
            frame.direction, expected,
            "FoxGui: unbalanced layout direction (begin and end do not pair up)"
        );
        Some(frame)
    }

    fn advance_parent(&mut self, content_size: Vec2) {
        let spacing = self.style.item_spacing;
        if let Some(parent) = self.layout_stack.last_mut() {
            match parent.direction {
                Direction::Vertical => {
                    parent.cursor.x = parent.start_x;
                    parent.cursor.y += content_size.y + spacing.y;
                }
                Direction::Horizontal => {
                    parent.cursor.x += content_size.x + spacing.x;
                    parent.row_height = parent.row_height.max(content_size.y);
                }
            }
        }
    }

    pub(crate) fn draw(&mut self, command: DrawCommand) {
        if self.is_suppressed() {
            return;
        }
        self.draw_list.push(command);
    }

    /// Draws without collapsed suppression. Only for a window's own
    /// chrome (scrollbar) when the window is being closed, after its
    /// window frame has been popped from the stack.
    pub(crate) fn draw_unsuppressed(&mut self, command: DrawCommand) {
        self.draw_list.push(command);
    }

    /// Draws a text command at the active font size. The string
    /// is only copied into the command when it will actually be
    /// drawn: content inside a collapsed window (suppressed)
    /// allocates nothing here.
    pub(crate) fn draw_text(&mut self, pos: Vec2, text: &str, color: Color) {
        if self.is_suppressed() {
            return;
        }
        self.draw_list.push(DrawCommand::Text {
            pos,
            text: text.to_string(),
            color,
            font_size: self.style.font_size,
        });
    }

    /// Takes the reusable grapheme-boundary scratch buffer. The
    /// caller fills it, uses it, and hands it back with
    /// [`FoxGui::restore_boundary_scratch`] so its capacity
    /// survives to the next hit-test.
    pub(crate) fn take_boundary_scratch(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.boundary_scratch)
    }

    pub(crate) fn restore_boundary_scratch(&mut self, scratch: Vec<usize>) {
        if scratch.capacity() > self.boundary_scratch.capacity() {
            self.boundary_scratch = scratch;
        }
    }

    /// Takes this frame's typed text out of the input so the
    /// focused text field can process it without cloning. Must
    /// be handed back with [`FoxGui::restore_typed_text`] before
    /// any other widget (or application code) reads the input.
    pub(crate) fn take_typed_text(&mut self) -> String {
        std::mem::take(&mut self.input.text_input)
    }

    pub(crate) fn restore_typed_text(&mut self, text: String) {
        self.input.text_input = text;
    }

    /// Like [`FoxGui::take_typed_text`], for the pressed-key list.
    pub(crate) fn take_keys_pressed(&mut self) -> Vec<Key> {
        std::mem::take(&mut self.input.keys_pressed)
    }

    pub(crate) fn restore_keys_pressed(&mut self, keys: Vec<Key>) {
        self.input.keys_pressed = keys;
    }

    /// Pushes a new clip. The effective clip is the *intersection* of
    /// `rect` with the current clip, and that effective rect is what
    /// is emitted as [`DrawCommand::PushClip`], so core hit-testing
    /// and backend drawing always agree on the visible area.
    pub(crate) fn push_clip(&mut self, rect: Rect) {
        let effective = self.current_clip().intersection(rect);
        self.clip_stack.push(effective);
        self.draw(DrawCommand::PushClip { rect: effective });
    }

    pub(crate) fn pop_clip(&mut self) {
        // Only emit PopClip when a clip is actually being closed, so
        // PushClip/PopClip pairs always balance.
        if self.clip_stack.len() > 1 {
            self.clip_stack.pop();
            self.draw(DrawCommand::PopClip);
        }
    }

    /// The current effective clip: the intersection of all active
    /// clips (the stack stores the intersection result at each level).
    pub(crate) fn current_clip(&self) -> Rect {
        self.clip_stack
            .last()
            .copied()
            .unwrap_or_else(|| Rect::new(Vec2::ZERO, self.input.window_size))
    }

    pub(crate) fn push_window_context(&mut self, frame: WindowFrame) {
        self.window_stack.push(frame);
    }

    /// Current depths of the (id, layout, clip) stacks.
    pub(crate) fn stack_depths(&self) -> (usize, usize, usize) {
        (
            self.id_stack.len(),
            self.layout_stack.len(),
            self.clip_stack.len(),
        )
    }

    pub(crate) fn open_window_count(&self) -> usize {
        self.window_stack.len()
    }

    /// Number of windows whose state is already known. Basis for the
    /// cascade position: sequentially opened windows no longer all
    /// start at the same point (S4).
    pub(crate) fn known_window_count(&self) -> usize {
        self.state.windows.len()
    }

    /// Closes the innermost window: measures its content height,
    /// clamps scroll to the content bounds, draws the scrollbar if
    /// needed, then pops its layout/clip/ID scope. Used by
    /// `window_end` and automatic closing in `end_frame`.
    pub(crate) fn close_window(&mut self) {
        let Some(frame) = self.window_stack.pop() else {
            return;
        };
        // The window pushed exactly one id scope, one layout frame,
        // and one clip. If the stacks are not exactly one deeper
        // than at window entry, application code left a push/pop
        // unbalanced inside the window (or popped the window's own
        // scope); panic here, where the bug is, instead of letting
        // it shift the identity/layout of everything after the
        // window. This applies equally to collapsed and suppressed
        // windows, whose content still runs.
        let depths = self.stack_depths();
        let expected = (
            frame.stack_depths.0 + 1,
            frame.stack_depths.1 + 1,
            frame.stack_depths.2 + 1,
        );
        assert_eq!(
            depths, expected,
            "FoxGui: unbalanced push/pop inside window (id/layout/clip stack              depths {depths:?}, expected {expected:?}); balance every push_id              with pop_id and every begin_horizontal/begin_vertical with its              end_ counterpart before window_end"
        );
        let layout = self.pop_layout_frame();
        if !frame.collapsed && !frame.suppressed {
            if let Some(layout) = layout {
                // Content height includes top+bottom padding. The
                // layout cursor already includes trailing spacing
                // after the last widget, so subtract one vertical
                // spacing.
                let spacing_y = self.style.item_spacing.y;
                let content_top = frame.rect.min.y + frame.title_height + frame.padding.y;
                let extent = (layout.cursor.y - spacing_y) - (content_top - frame.scroll_y);
                let content_height = (extent + frame.padding.y * 2.0).max(0.0);
                let viewport = (frame.rect.height() - frame.title_height).max(0.0);
                let max_scroll = (content_height - viewport).max(0.0);
                if let Some(state) = self.state.windows.get_mut(&frame.id) {
                    state.content_height = content_height;
                    state.scroll_y = state.scroll_y.clamp(0.0, max_scroll);
                }
            }
        }
        self.pop_clip();
        self.id_stack.pop();
        // The scrollbar is drawn last (on top of the content) and
        // outside the content clip, but still inside the parent
        // window's clip. If this frame is the first to measure long
        // content, its geometry is computed from the newly measured
        // content height so the scrollbar appears this frame too.
        if !frame.collapsed && !frame.suppressed {
            let scrollbar = frame.scrollbar.or_else(|| {
                let state = self.state.windows.get(&frame.id)?;
                let viewport = (frame.rect.height() - frame.title_height).max(0.0);
                (state.content_height > viewport).then(|| {
                    scrollbar_geom(
                        frame.rect,
                        frame.title_height,
                        state.content_height,
                        viewport,
                        state.scroll_y,
                    )
                })
            });
            if let Some(scrollbar) = scrollbar {
                let colors = self.style.colors;
                self.draw_unsuppressed(DrawCommand::Rect {
                    rect: scrollbar.track,
                    color: colors.frame_bg,
                    rounding: self.style.rounding,
                    border_width: 0.0,
                    border_color: crate::style::Color::TRANSPARENT,
                });
                self.draw_unsuppressed(DrawCommand::Rect {
                    rect: scrollbar.thumb,
                    color: if frame.scrollbar_active {
                        colors.accent
                    } else if frame.scrollbar_hot {
                        colors.button_hovered
                    } else {
                        colors.button
                    },
                    rounding: self.style.rounding,
                    border_width: 0.0,
                    border_color: crate::style::Color::TRANSPARENT,
                });
            }
        }
    }

    /// Records the rect of a window just started in the active frame,
    /// in draw order. This arrangement becomes `prev_windows` at the
    /// end of the frame.
    pub(crate) fn register_window(&mut self, id: Id, rect: Rect) {
        // No de-duplication scan: a second window with the same Id
        // in one frame already panicked in
        // `register_interactive_id` before reaching this point, so
        // `id` cannot already be present.
        if self.top_window_under_mouse == Some(id) {
            self.top_window_started = true;
        }
        self.current_windows.push((id, rect));
    }

    /// Whether the mouse can currently "reach" a widget owned by
    /// window `owner` (`None` = a loose widget outside any window),
    /// or is blocked by another window covering it.
    ///
    /// FoxGui's occlusion model:
    /// gating is based on the *previous frame's* window arrangement,
    /// because in immediate mode this frame's draw order is not yet
    /// known when the first widget is processed, while the
    /// application needs the `Response` right away. The rules:
    ///
    /// - If no previous-frame window is under the mouse, every widget
    ///   can be reached.
    /// - A widget inside a window can only be reached if its window
    ///   is the topmost window under the mouse, or its window just
    ///   appeared this frame (not yet in the previous arrangement).
    /// - A loose widget can only be reached if the topmost window
    ///   under the mouse was already started (and closed) earlier in
    ///   this frame, meaning the widget is drawn *on top of* that
    ///   window. A loose widget drawn before the window sits below it
    ///   and is blocked.
    ///
    /// The consequence is a one-frame lag for a window that just
    /// appeared or just moved over another widget; from the next
    /// frame on, gating is exact. Among loose widgets overlapping
    /// each other without windows, the first one processed wins the
    /// interaction (first-wins).
    pub(crate) fn mouse_reaches(&mut self, owner: Option<Id>) -> bool {
        let Some(top) = self.top_window_under_mouse else {
            return true;
        };
        match owner {
            Some(owner_id) if owner_id == top => true,
            Some(owner_id) => {
                // Reachable only if the owner just appeared this
                // frame (not in the previous arrangement). The
                // answer is fixed for the frame, so cache the
                // last owner checked.
                if let Some((cached, reachable)) = self.mouse_reach_cache {
                    if cached == owner_id {
                        return reachable;
                    }
                }
                let reachable = !self.prev_windows.iter().any(|(id, _)| *id == owner_id);
                self.mouse_reach_cache = Some((owner_id, reachable));
                reachable
            }
            None => self.top_window_started,
        }
    }

    /// Like [`FoxGui::mouse_reaches`], with the widget's owner taken
    /// from the innermost currently open window.
    pub(crate) fn mouse_reaches_current(&mut self) -> bool {
        self.mouse_reaches(self.window_stack.last().map(|frame| frame.id))
    }

    pub(crate) fn state(&self) -> &GuiState {
        &self.state
    }

    pub(crate) fn state_mut(&mut self) -> &mut GuiState {
        &mut self.state
    }

    pub(crate) fn is_active(&self, id: Id) -> bool {
        self.state.active == Some(id)
    }

    pub(crate) fn is_focused(&self, id: Id) -> bool {
        self.state.focused == Some(id)
    }

    /// Registers an interactive widget Id for this frame.
    ///
    /// Two interactive widgets (button, checkbox, slider, text
    /// input, window) with the same Id in one frame would silently
    /// share hover/active/focus and persistent state, so the second
    /// registration panics with a message naming the label and the
    /// ways to disambiguate (`##suffix`, `push_id`, `with_id_index`).
    /// Non-interactive widgets (label, separator) do not register.
    /// Widgets inside a collapsed window are not interactive this
    /// frame and do not register either; their persistent state is
    /// still retained (see `GuiState::mark_state_seen`).
    pub(crate) fn register_interactive_id(&mut self, id: Id, label: &str) {
        if self.is_suppressed() {
            return;
        }
        assert!(
            self.seen_interactive_ids.insert(id),
            "FoxGui: duplicate widget id for label {label:?} (id {:#x}) in the same frame; \
             interactive widgets must have distinct identities — use a ##unique suffix \
             (e.g. \"Save##first\"), push_id/with_id scopes, or with_id_index for list items",
            id.0
        );
    }

    /// Interaction logic shared by clickable widgets that do not
    /// consume the keyboard (button, checkbox, window chrome):
    /// hover, press (becomes active), and click (pressed then
    /// released over the same widget). Pressing one releases any
    /// keyboard focus held by a text input or slider.
    pub(crate) fn interact(&mut self, id: Id, rect: Rect) -> Response {
        self.interact_inner(
            id,
            rect,
            self.window_stack.last().map(|frame| frame.id),
            false,
        )
    }

    /// Like [`FoxGui::interact`], for keyboard-consuming widgets
    /// (text input, slider): pressing one also takes keyboard focus.
    pub(crate) fn interact_keyboard(&mut self, id: Id, rect: Rect) -> Response {
        self.interact_inner(
            id,
            rect,
            self.window_stack.last().map(|frame| frame.id),
            true,
        )
    }

    /// Like [`FoxGui::interact`], but the owning window is given
    /// explicitly. Used by a window's chrome, which interacts
    /// before its window enters the window stack.
    pub(crate) fn interact_in_window(&mut self, id: Id, rect: Rect, owner: Option<Id>) -> Response {
        self.interact_inner(id, rect, owner, false)
    }

    fn interact_inner(
        &mut self,
        id: Id,
        rect: Rect,
        owner: Option<Id>,
        takes_keyboard_focus: bool,
    ) -> Response {
        if self.is_suppressed() {
            // Inside a collapsed window: no hover, no click, no
            // focus, and not recorded as interactively seen — so
            // stale active/focus is cleaned up at the end of the
            // frame. Persistent state is still retained for as long
            // as the widget keeps being built while suppressed.
            self.state.mark_state_seen(id, self.frame_count);
            return Response::new(id, rect);
        }
        self.state.mark_seen(id, self.frame_count);
        let mouse = self.input.mouse_pos;
        let inside = rect.contains(mouse) && self.current_clip().contains(mouse);
        // A widget that is active (being dragged) can always be
        // reached by the mouse, including when the mouse moves over
        // another window: drag capture.
        let reachable = self.state.active == Some(id) || (inside && self.mouse_reaches(owner));
        // First-wins: a widget processed earlier this frame that has
        // already won hover (e.g. a window's scrollbar/resize/
        // collapse, interacted with before the content) cannot be
        // taken over by a later overlapping widget.
        let hot_taken = matches!(self.state.hot, Some(hot) if hot != id);
        let hovered = inside
            && reachable
            && !hot_taken
            && (self.state.active.is_none() || self.state.active == Some(id));
        if hovered {
            self.state.hot = Some(id);
        }

        let mut response = Response::new(id, rect);
        response.set_hovered(hovered);

        if hovered && self.input.is_mouse_pressed(MouseButton::Left) && self.state.active.is_none()
        {
            self.state.active = Some(id);
            // Only keyboard-consuming widgets take keyboard focus;
            // pressing anything else releases it.
            self.state.focused = takes_keyboard_focus.then_some(id);
        }

        if self.state.active == Some(id) {
            if self.input.is_mouse_released(MouseButton::Left) {
                response.set_clicked(inside);
                self.state.active = None;
            } else if !self.input.is_mouse_down(MouseButton::Left) {
                // The button is no longer held but the release event
                // was missed (e.g. window focus was lost): clear the
                // active state.
                self.state.active = None;
            }
        }

        // `focused` means keyboard focus, which only
        // keyboard-consuming widgets can hold.
        response.set_focused(takes_keyboard_focus && self.state.focused == Some(id));
        response
    }
}
