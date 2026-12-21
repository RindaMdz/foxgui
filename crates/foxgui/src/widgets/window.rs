//! Window/panel widget: draggable title bar, collapse, resize from
//! edges/corners, content clipping, and a vertical scrollbar.
//!
//! Two usage styles:
//!
//! ```no_run
//! # use foxgui::{FoxGui, Input};
//! # let mut gui = FoxGui::new();
//! # gui.begin_frame(Input::default());
//! // Begin/end style (as in the README example):
//! if gui.window("Demo").begin() {
//!     gui.label("Hello");
//!     gui.window_end();
//! }
//! // Closure style (cannot forget to close):
//! gui.window("Demo 2").show(|gui| {
//!     gui.label("Hello again");
//! });
//! # let _ = gui.end_frame();
//! ```
//!
//! ## Window interaction
//!
//! - **Move**: drag the title bar. The position is clamped so the
//!   title bar can always be grabbed again inside the draw area.
//! - **Collapse**: click the chevron button at the right of the
//!   title bar, or double-click the title bar. When collapsed only
//!   the title bar is shown; `begin()` still returns `true`,
//!   `window_end()` is still required, and content built inside is
//!   not drawn and not interactive. Collapse state is persistent per
//!   window Id and can be set programmatically via
//!   [`WindowBuilder::collapsed`]/[`WindowBuilder::default_collapsed`]
//!   and [`FoxGui::set_window_collapsed`].
//! - **Resize**: drag the right edge, bottom edge, or bottom-right
//!   corner. Size is persistent per window Id with a minimum bound
//!   of [`MIN_WINDOW_SIZE`]; the cursor shape follows the hovered
//!   zone via `DrawData::mouse_cursor`. When collapsed only the
//!   width can be changed.
//! - **Scroll**: mouse wheel over the topmost window, or the
//!   vertical scrollbar shown when content exceeds the content area
//!   — the thumb can be dragged, clicking the track jumps one page.
//!   Scroll is always clamped to the content bounds; content that
//!   fits cannot be scrolled and shows no scrollbar.
//!
//! [`WindowBuilder::position`]/[`WindowBuilder::size`] are explicit
//! values used as-is every frame (user drags do not persist); use
//! [`WindowBuilder::initial_position`]/[`WindowBuilder::initial_size`]
//! for initial values only, afterwards owned by the user.

use crate::context::FoxGui;
use crate::draw::{DrawCommand, MouseCursor};
use crate::geometry::{Rect, Vec2};
use crate::id::{split_label, Id};
use crate::input::MouseButton;
use crate::layout::{Direction, LayoutFrame};
use crate::state::{scrollbar_geom, WindowFrame, WindowState, SCROLLBAR_WIDTH};

/// Default window size.
const DEFAULT_SIZE: Vec2 = Vec2::new(340.0, 260.0);
/// Minimum window size from resizing.
pub const MIN_WINDOW_SIZE: Vec2 = Vec2::new(160.0, 90.0);
/// Content pixels shifted per one unit of `scroll_delta`.
const SCROLL_PIXELS_PER_UNIT: f32 = 24.0;
/// Half the thickness of an edge resize zone (the zone extends this
/// far inside and outside the window border).
const RESIZE_GRIP_HALF: f32 = 4.0;
/// Maximum time between two title bar presses to count as a double
/// click.
const DOUBLE_CLICK_SECONDS: f32 = 0.4;
/// Maximum position distance between two title bar presses for a
/// double click.
const DOUBLE_CLICK_DISTANCE: f32 = 6.0;

/// Window builder returned by [`FoxGui::window`].
/// Consumed by [`WindowBuilder::begin`] or [`WindowBuilder::show`];
/// dropping it without either draws nothing, so the compiler warns
/// via `#[must_use]`.
#[derive(Debug)]
#[must_use = "WindowBuilder draws nothing until begin() or show() is called"]
pub struct WindowBuilder<'a> {
    gui: &'a mut FoxGui,
    /// Borrowed, not copied: the builder is consumed by
    /// `begin()`/`show()` within the same frame the title was
    /// passed in, so owning a `String` would allocate per window
    /// per frame for nothing.
    title: &'a str,
    position: Option<Vec2>,
    size: Option<Vec2>,
    initial_position: Option<Vec2>,
    initial_size: Option<Vec2>,
    collapsed: Option<bool>,
    default_collapsed: bool,
}

impl<'a> WindowBuilder<'a> {
    /// Explicit window position. If given, this position is used
    /// as-is every frame (title bar drags will not persist).
    /// Without it, the initial position cascades and can be dragged
    /// by the user.
    pub fn position(mut self, position: Vec2) -> Self {
        self.position = Some(position);
        self
    }

    /// Explicit window size, used as-is every frame (user resizing
    /// will not persist). For an initial size only, use
    /// [`WindowBuilder::initial_size`].
    pub fn size(mut self, size: Vec2) -> Self {
        self.size = Some(size);
        self
    }

    /// Initial window position, only used when the window first
    /// appears; afterwards the position is owned by the user (can be
    /// dragged).
    pub fn initial_position(mut self, position: Vec2) -> Self {
        self.initial_position = Some(position);
        self
    }

    /// Initial window size, only used when the window first appears;
    /// afterwards the size is owned by the user (can be resized).
    pub fn initial_size(mut self, size: Vec2) -> Self {
        self.initial_size = Some(size);
        self
    }

    /// Sets the collapsed status programmatically every frame
    /// (controlled mode): this value is re-enforced each frame, so a
    /// user chevron click/double click only applies for one frame.
    /// For an initial value only, use
    /// [`WindowBuilder::default_collapsed`].
    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = Some(collapsed);
        self
    }

    /// Initial collapsed status, only used when the window first
    /// appears; afterwards the user controls it via the chevron or
    /// double-clicking the title bar.
    pub fn default_collapsed(mut self, collapsed: bool) -> Self {
        self.default_collapsed = collapsed;
        self
    }

    /// Opens the window. Returns `true` if content should be built —
    /// including when the window is collapsed: content is still built
    /// by application code but is not drawn and not interactive, and
    /// [`FoxGui::window_end`] must still be called.
    ///
    /// **The `false` contract** (binding from now on, before any path
    /// returns it): `false` means the window was not opened — no
    /// layout, clip, ID scope, or window state was pushed, content
    /// must not be drawn, and [`FoxGui::window_end`] **must not** be
    /// called. That is why the official pattern puts `window_end()`
    /// *inside* `if begin() { ... }`:
    ///
    /// ```no_run
    /// # use foxgui::{FoxGui, Input};
    /// # let mut gui = FoxGui::new();
    /// # gui.begin_frame(Input::default());
    /// if gui.window("Demo").begin() {
    ///     gui.label("Hello");
    ///     gui.window_end();
    /// }
    /// # let _ = gui.end_frame();
    /// ```
    ///
    /// # Panics
    ///
    /// Panics if called outside a frame, or if another window (or
    /// interactive widget) with the same Id was already built this
    /// frame (see [`crate::Id`]).
    pub fn begin(self) -> bool {
        let Self {
            gui,
            title,
            position,
            size,
            initial_position,
            initial_size,
            collapsed,
            default_collapsed,
        } = self;
        gui.begin_window(
            title,
            WindowOptions {
                position,
                size,
                initial_position,
                initial_size,
                collapsed,
                default_collapsed,
            },
        )
    }

    /// Opens the window, runs the content closure, then closes it.
    ///
    /// Returns the closure's result, or `None` if the window was not
    /// opened (`begin()` returned `false`; the closure is not run and
    /// there is nothing to close). When the window is collapsed the
    /// closure still runs, but widgets inside it are not drawn and
    /// not interactive.
    ///
    /// # Panics
    ///
    /// Panics if called outside a frame, or if another window (or
    /// interactive widget) with the same Id was already built this
    /// frame (see [`crate::Id`]).
    pub fn show<R>(self, content: impl FnOnce(&mut FoxGui) -> R) -> Option<R> {
        let Self {
            gui,
            title,
            position,
            size,
            initial_position,
            initial_size,
            collapsed,
            default_collapsed,
        } = self;
        if gui.begin_window(
            title,
            WindowOptions {
                position,
                size,
                initial_position,
                initial_size,
                collapsed,
                default_collapsed,
            },
        ) {
            let result = content(gui);
            gui.window_end();
            Some(result)
        } else {
            None
        }
    }
}

/// Builder options forwarded to `begin_window`.
pub(crate) struct WindowOptions {
    position: Option<Vec2>,
    size: Option<Vec2>,
    initial_position: Option<Vec2>,
    initial_size: Option<Vec2>,
    collapsed: Option<bool>,
    default_collapsed: bool,
}

impl FoxGui {
    /// Starts a window builder titled `title`. The title is
    /// borrowed for the builder's lifetime (no copy is made);
    /// consume the builder with `begin()` or `show()` while the
    /// title string is alive, as in the usual
    /// `gui.window("Demo").show(...)` pattern.
    pub fn window<'a>(&'a mut self, title: &'a str) -> WindowBuilder<'a> {
        WindowBuilder {
            gui: self,
            title,
            position: None,
            size: None,
            initial_position: None,
            initial_size: None,
            collapsed: None,
            default_collapsed: false,
        }
    }

    /// Whether the window titled `title` (in the current Id scope) is
    /// collapsed. `false` if the window has never appeared.
    pub fn is_window_collapsed(&self, title: &str) -> bool {
        let id = self.make_id(title);
        self.state()
            .windows
            .get(&id)
            .is_some_and(|state| state.collapsed)
    }

    /// Sets the collapsed status of the window titled `title` (in the
    /// current Id scope) programmatically. Takes effect from the next
    /// frame that window is built; a window that has never appeared
    /// remembers this value as its initial status, including across
    /// frames in which it is not built yet (subject to the same
    /// long-term retention limit as other window state).
    pub fn set_window_collapsed(&mut self, title: &str, collapsed: bool) {
        let id = self.make_id(title);
        // Refresh retention so an empty frame does not immediately
        // collect this programmatic state.
        let frame = self.frame_count();
        self.state_mut().mark_state_seen(id, frame);
        let cascade = 20.0 + 24.0 * (self.known_window_count() % 8) as f32;
        let state = self.state_mut().windows.entry(id).or_insert(WindowState {
            pos: Vec2::new(cascade, cascade),
            size: DEFAULT_SIZE,
            scroll_y: 0.0,
            collapsed,
            content_height: 0.0,
        });
        state.collapsed = collapsed;
    }

    /// Closes the most recently opened window whose `begin()` returned
    /// `true` (including a collapsed window).
    ///
    /// # Panics
    ///
    /// Panics outside a frame, or if no window is currently open in
    /// this frame (including after a `begin()` that returned
    /// `false` — see its contract in [`WindowBuilder::begin`]).
    pub fn window_end(&mut self) {
        self.assert_frame_active("window_end");
        assert!(
            self.open_window_count() > 0,
            "FoxGui: window_end without an open window in this frame"
        );
        self.close_window();
    }

    pub(crate) fn begin_window(&mut self, title: &str, options: WindowOptions) -> bool {
        self.ensure_layout();
        // Stack depths before this window pushes its own scopes;
        // checked again in `close_window` for balance.
        let stack_depths = self.stack_depths();
        let parent_suppressed = self.is_suppressed();
        let (display, _) = split_label(title);
        let id = self.make_id(title);
        let title_height = self.style().frame_height() + 4.0;
        let mouse = self.input().mouse_pos;
        let pressed = self.input().is_mouse_pressed(MouseButton::Left);
        let down = self.input().is_mouse_down(MouseButton::Left);
        let released = self.input().is_mouse_released(MouseButton::Left);

        // --- Persistent state: position, size, collapse, scroll ---
        // Cascade from the number of already-known windows, not the
        // currently open ones, so sequential windows do not stack
        // exactly on the same point (S4).
        let cascade = 20.0 + 24.0 * (self.known_window_count() % 8) as f32;
        let (mut pos, mut size, mut collapsed, content_height) = {
            let state = self.state_mut().windows.entry(id).or_insert(WindowState {
                pos: options
                    .initial_position
                    .unwrap_or(Vec2::new(cascade, cascade)),
                size: options.initial_size.unwrap_or(DEFAULT_SIZE),
                scroll_y: 0.0,
                collapsed: options.default_collapsed,
                content_height: 0.0,
            });
            if let Some(explicit) = options.position {
                state.pos = explicit;
            }
            if let Some(explicit) = options.size {
                state.size = explicit;
            }
            if let Some(controlled) = options.collapsed {
                state.collapsed = controlled;
            }
            state.size = sanitize_window_size(state.size);
            state.pos = sanitize_window_pos(state.pos, Vec2::new(cascade, cascade));
            // A scroll offset poisoned by earlier invalid input
            // must not stick; finite values are clamped later
            // against the content bounds.
            if !state.scroll_y.is_finite() {
                state.scroll_y = 0.0;
            }
            if !state.content_height.is_finite() || state.content_height < 0.0 {
                state.content_height = 0.0;
            }
            (state.pos, state.size, state.collapsed, state.content_height)
        };

        if parent_suppressed {
            // Window inside a collapsed window: not drawn, not
            // interactive, not registered for occlusion. The stacks
            // are still pushed so begin/end balance. Its persistent
            // state (position, size, scroll, collapse) is retained
            // for as long as it keeps being built while suppressed.
            let frame = self.frame_count();
            self.state_mut().mark_state_seen(id, frame);
            let rect = Rect::new(pos, Vec2::new(size.x, title_height));
            self.push_clip(rect);
            self.push_id(title);
            self.push_layout_frame(LayoutFrame::new(Direction::Vertical, pos, size.x));
            self.push_window_context(WindowFrame {
                id,
                rect,
                title_height,
                collapsed,
                suppressed: true,
                padding: self.style().window_padding,
                scroll_y: 0.0,
                scrollbar: None,
                scrollbar_hot: false,
                scrollbar_active: false,
                stack_depths,
            });
            return true;
        }

        // A second window with the same Id this frame would share
        // position/scroll/collapse state; reject it like any other
        // duplicate interactive Id.
        self.register_interactive_id(id, title);
        let visible_height = if collapsed { title_height } else { size.y };
        let rect_now = Rect::new(pos, Vec2::new(size.x, visible_height));
        let viewport_height = (size.y - title_height).max(0.0);
        let max_scroll = (content_height - viewport_height).max(0.0);
        let scrollbar = if !collapsed && max_scroll > 0.0 {
            Some(scrollbar_geom(
                rect_now,
                title_height,
                content_height,
                viewport_height,
                self.scroll_of(id).clamp(0.0, max_scroll),
            ))
        } else {
            None
        };

        // --- Chrome interaction, before content ---
        // Hit-test priority order (first-wins): resize corner,
        // scrollbar, resize edges, collapse button, title bar. All
        // are interacted with here so they win over content widgets
        // overlapping near the edges.
        let corner_id = Id::derive(id, "##resize-corner");
        let right_id = Id::derive(id, "##resize-right");
        let bottom_id = Id::derive(id, "##resize-bottom");
        let scrollbar_id = Id::derive(id, "##scrollbar");
        let collapse_id = Id::derive(id, "##collapse");
        // Chrome Ids are interactive too: register them so a user
        // widget whose identity collides with one is reported as a
        // duplicate instead of silently sharing interaction state.
        if !collapsed {
            self.register_interactive_id(corner_id, title);
            self.register_interactive_id(bottom_id, title);
        }
        if scrollbar.is_some() {
            self.register_interactive_id(scrollbar_id, title);
        }
        self.register_interactive_id(right_id, title);
        self.register_interactive_id(collapse_id, title);

        let right = pos.x + size.x;
        let bottom = pos.y + visible_height;
        let grip = RESIZE_GRIP_HALF;
        let corner_rect = Rect::from_xywh(
            right - grip * 2.0,
            bottom - grip * 2.0,
            grip * 3.0,
            grip * 3.0,
        );
        let right_rect = Rect::from_xywh(
            right - grip,
            pos.y,
            grip * 2.0,
            (visible_height - grip * 2.0).max(0.0),
        );
        let bottom_rect = Rect::from_xywh(
            pos.x,
            bottom - grip,
            (size.x - grip * 2.0).max(0.0),
            grip * 2.0,
        );

        // Resize zones: corner, then scrollbar, then edges. When
        // collapsed only the width can be changed.
        let mut resize_hover: Option<MouseCursor> = None;
        if !collapsed {
            let corner = self.interact_in_window(corner_id, corner_rect, Some(id));
            if corner.hovered() || self.is_active(corner_id) {
                resize_hover = Some(MouseCursor::ResizeDiagonal);
            }
            self.update_resize_drag(corner_id, true, true, mouse, pressed, down, &mut size);
        }

        // Scrollbar: drag the thumb / click the track to jump a page.
        let mut scrollbar_hot = false;
        let mut scrollbar_active = false;
        if let Some(geom) = scrollbar {
            let response = self.interact_in_window(scrollbar_id, geom.track, Some(id));
            scrollbar_hot = response.hovered();
            scrollbar_active = self.is_active(scrollbar_id);
            if response.hovered() && pressed {
                if geom.thumb.contains(mouse) {
                    self.state_mut().scrollbar_drag =
                        Some((scrollbar_id, mouse.y - geom.thumb.min.y));
                } else {
                    // Track click: jump one page toward the click.
                    let delta = if mouse.y < geom.thumb.min.y {
                        -viewport_height
                    } else {
                        viewport_height
                    };
                    self.set_scroll(id, self.scroll_of(id) + delta, max_scroll);
                }
            }
            if self.is_active(scrollbar_id) && down {
                if let Some((drag_id, grab_offset)) = self.state().scrollbar_drag {
                    if drag_id == scrollbar_id {
                        let travel = (geom.track.height() - geom.thumb.height()).max(0.0);
                        if travel > 0.0 {
                            let fraction = ((mouse.y - grab_offset - geom.track.min.y) / travel)
                                .clamp(0.0, 1.0);
                            self.set_scroll(id, fraction * max_scroll, max_scroll);
                        }
                    }
                }
            }
            if released {
                self.state_mut().scrollbar_drag = None;
            }
        }

        let right_resp = self.interact_in_window(right_id, right_rect, Some(id));
        if resize_hover.is_none() && (right_resp.hovered() || self.is_active(right_id)) {
            resize_hover = Some(MouseCursor::ResizeHorizontal);
        }
        self.update_resize_drag(right_id, true, false, mouse, pressed, down, &mut size);
        if !collapsed {
            let bottom_resp = self.interact_in_window(bottom_id, bottom_rect, Some(id));
            if resize_hover.is_none() && (bottom_resp.hovered() || self.is_active(bottom_id)) {
                resize_hover = Some(MouseCursor::ResizeVertical);
            }
            self.update_resize_drag(bottom_id, false, true, mouse, pressed, down, &mut size);
        }
        if let Some(cursor) = resize_hover {
            self.request_cursor(cursor);
        }
        size = sanitize_window_size(size);

        // Collapse button (chevron) at the right of the title bar, so
        // the title drag area on the left and the title are undisturbed.
        let button_size = (title_height - 12.0).max(8.0);
        let collapse_rect = Rect::new(
            Vec2::new(
                pos.x + size.x - 6.0 - button_size,
                pos.y + (title_height - button_size) * 0.5,
            ),
            Vec2::new(button_size, button_size),
        );
        let collapse_response = self.interact_in_window(collapse_id, collapse_rect, Some(id));
        if collapse_response.clicked() {
            collapsed = !collapsed;
        }

        // Title bar: drag to move, double-click to collapse.
        // A hovered collapse button has already won hot this frame,
        // so the title bar does not also hover/activate on top of it.
        let title_rect = Rect::new(pos, Vec2::new(size.x, title_height));
        let title_response = self.interact_in_window(id, title_rect, Some(id));
        if title_response.hovered() && pressed {
            let now = self.elapsed_time();
            let is_double = matches!(
                self.state().last_title_press,
                Some((prev_id, prev_time, prev_pos))
                    if prev_id == id
                        && now - prev_time <= DOUBLE_CLICK_SECONDS
                        && (mouse - prev_pos).x.abs() <= DOUBLE_CLICK_DISTANCE
                        && (mouse - prev_pos).y.abs() <= DOUBLE_CLICK_DISTANCE
            );
            if is_double {
                collapsed = !collapsed;
                self.state_mut().last_title_press = None;
                self.state_mut().window_drag_offset = None;
                // Cancel the drag: the second press is a collapse
                // command, not the start of a drag.
                if self.is_active(id) {
                    self.state_mut().active = None;
                }
            } else {
                self.state_mut().last_title_press = Some((id, now, mouse));
                self.state_mut().window_drag_offset = Some(mouse - pos);
            }
        }
        if self.is_active(id) && down {
            if let Some(offset) = self.state().window_drag_offset {
                pos =
                    clamp_window_pos(mouse - offset, size, title_height, self.input().window_size);
            }
        }
        if released {
            self.state_mut().window_drag_offset = None;
        }

        // Store back this frame's interaction results.
        let visible_height = if collapsed { title_height } else { size.y };
        let rect = Rect::new(pos, Vec2::new(size.x, visible_height));
        {
            let state = self.state_mut().windows.entry(id).or_insert(WindowState {
                pos,
                size,
                scroll_y: 0.0,
                collapsed,
                content_height,
            });
            state.pos = pos;
            state.size = size;
            state.collapsed = collapsed;
            state.scroll_y = state.scroll_y.clamp(0.0, max_scroll);
        }

        // Mouse wheel scrolling: only the topmost window under the
        // mouse, clamped to the content bounds, not when collapsed.
        let scroll_delta = self.input().scroll_delta.y;
        if !collapsed && scroll_delta != 0.0 && rect.contains(mouse) && self.mouse_reaches(Some(id))
        {
            self.set_scroll(
                id,
                self.scroll_of(id) + scroll_delta * SCROLL_PIXELS_PER_UNIT,
                max_scroll,
            );
        }
        let scroll_y = self.scroll_of(id).clamp(0.0, max_scroll);

        // Final scrollbar geometry to draw in window_end, following
        // scroll and size after this frame's interaction.
        let scrollbar = if !collapsed && max_scroll > 0.0 {
            Some(scrollbar_geom(
                rect,
                title_height,
                content_height,
                viewport_height,
                scroll_y,
            ))
        } else {
            None
        };

        // Record the final rect for occlusion gating and
        // wants_mouse_input. When collapsed its rect is only as tall
        // as the title bar, so the area below it is free for other
        // windows/widgets next frame.
        self.register_window(id, rect);

        // The window occupies space in the parent layout so following
        // widgets are placed below it, even though its draw position
        // is absolute.
        let _ = self.allocate(rect.size);

        // --- Draw background + title bar + chevron ---
        let colors = self.style().colors;
        self.draw(DrawCommand::Rect {
            rect,
            color: colors.window_bg,
            rounding: self.style().rounding,
            border_width: self.style().border_width,
            border_color: colors.border,
        });
        self.draw(DrawCommand::Rect {
            rect: Rect::new(pos, Vec2::new(size.x, title_height)),
            color: colors.title_bg,
            rounding: self.style().rounding,
            border_width: 0.0,
            border_color: crate::style::Color::TRANSPARENT,
        });
        // Chevron: points down when open, right when collapsed.
        let c = collapse_rect.center();
        let r = button_size * 0.28;
        let (a, b, d) = if collapsed {
            (
                Vec2::new(c.x - r * 0.6, c.y - r),
                Vec2::new(c.x + r, c.y),
                Vec2::new(c.x - r * 0.6, c.y + r),
            )
        } else {
            (
                Vec2::new(c.x - r, c.y - r * 0.6),
                Vec2::new(c.x, c.y + r),
                Vec2::new(c.x + r, c.y - r * 0.6),
            )
        };
        for (from, to) in [(a, b), (b, d)] {
            self.draw(DrawCommand::Line {
                from,
                to,
                color: colors.text,
                width: 1.8,
            });
        }
        if !display.is_empty() {
            self.draw_text(
                Vec2::new(
                    pos.x + self.style().window_padding.x,
                    pos.y + (title_height - self.measure_text(display).y) * 0.5,
                ),
                display,
                colors.text,
            );
        }

        // --- Prepare the content area: clip + ID scope + vertical layout ---
        let padding = self.style().window_padding;
        let content_rect = Rect::new(
            Vec2::new(pos.x, pos.y + title_height),
            Vec2::new(size.x, (visible_height - title_height).max(0.0)),
        );
        self.push_clip(content_rect);
        self.push_id(title);
        let content_cursor = Vec2::new(
            pos.x + padding.x,
            pos.y + title_height + padding.y - scroll_y,
        );
        // Content width is reduced by the scrollbar so widgets do
        // not sit underneath it.
        let scrollbar_reserve = if scrollbar.is_some() {
            SCROLLBAR_WIDTH + 4.0
        } else {
            0.0
        };
        let content_width = (size.x - padding.x * 2.0 - scrollbar_reserve).max(0.0);
        self.push_layout_frame(LayoutFrame::new(
            Direction::Vertical,
            content_cursor,
            content_width,
        ));
        self.push_window_context(WindowFrame {
            id,
            rect,
            title_height,
            collapsed,
            suppressed: false,
            padding,
            scroll_y,
            scrollbar,
            scrollbar_hot,
            scrollbar_active,
            stack_depths,
        });
        true
    }

    fn scroll_of(&self, id: Id) -> f32 {
        self.state()
            .windows
            .get(&id)
            .map(|state| state.scroll_y)
            .unwrap_or(0.0)
    }

    fn set_scroll(&mut self, id: Id, value: f32, max_scroll: f32) {
        if let Some(state) = self.state_mut().windows.get_mut(&id) {
            // A non-finite target (e.g. from a NaN scroll delta
            // that slipped past input sanitization) keeps the
            // current offset instead of resetting it to the top.
            if value.is_finite() {
                state.scroll_y = value.clamp(0.0, max_scroll);
            }
        }
    }

    /// Updates one resize zone's drag: records the starting point
    /// when the zone is pressed and applies the mouse delta while
    /// dragged.
    #[allow(clippy::too_many_arguments)]
    fn update_resize_drag(
        &mut self,
        zone_id: Id,
        resize_width: bool,
        resize_height: bool,
        mouse: Vec2,
        pressed: bool,
        down: bool,
        size: &mut Vec2,
    ) {
        if pressed && self.is_active(zone_id) {
            self.state_mut().window_resize_drag =
                Some((zone_id, mouse, *size, resize_width, resize_height));
        }
        if self.is_active(zone_id) && down {
            if let Some((drag_id, start_mouse, start_size, width_axis, height_axis)) =
                self.state().window_resize_drag
            {
                if drag_id == zone_id {
                    let delta = mouse - start_mouse;
                    if width_axis {
                        size.x = start_size.x + delta.x;
                    }
                    if height_axis {
                        size.y = start_size.y + delta.y;
                    }
                    *size = sanitize_window_size(*size);
                }
            }
        }
        if !down
            && matches!(self.state().window_resize_drag, Some((drag_id, ..)) if drag_id == zone_id)
        {
            self.state_mut().window_resize_drag = None;
        }
    }
}

/// A valid window size: finite, not below the minimum, and
/// bounded so geometry sums cannot overflow to infinity.
fn sanitize_window_size(size: Vec2) -> Vec2 {
    fn axis(value: f32, min: f32, fallback: f32) -> f32 {
        if value.is_finite() {
            value.clamp(min, 1_000_000.0)
        } else {
            fallback
        }
    }
    Vec2::new(
        axis(size.x, MIN_WINDOW_SIZE.x, DEFAULT_SIZE.x),
        axis(size.y, MIN_WINDOW_SIZE.y, DEFAULT_SIZE.y),
    )
}

/// A valid window position: finite per axis. A non-finite axis
/// (from an explicit/initial position, or a poisoned drag) falls
/// back to the cascade position so the window stays reachable
/// instead of emitting NaN/inf draw commands forever.
fn sanitize_window_pos(pos: Vec2, fallback: Vec2) -> Vec2 {
    fn axis(value: f32, fallback: f32) -> f32 {
        if value.is_finite() {
            value.clamp(-1_000_000.0, 1_000_000.0)
        } else {
            fallback
        }
    }
    Vec2::new(axis(pos.x, fallback.x), axis(pos.y, fallback.y))
}

/// Clamps a dragged position so the title bar always remains
/// reachable: at least 80 pixels of title width and the full title
/// bar height stay inside the draw area (S4).
fn clamp_window_pos(pos: Vec2, size: Vec2, title_height: f32, area: Vec2) -> Vec2 {
    if !area.x.is_finite() || !area.y.is_finite() || area.x <= 0.0 || area.y <= 0.0 {
        return pos;
    }
    let min_visible = 80.0_f32.min(size.x);
    Vec2::new(
        pos.x
            .clamp(-(size.x - min_visible), (area.x - min_visible).max(0.0)),
        pos.y.clamp(0.0, (area.y - title_height).max(0.0)),
    )
}
