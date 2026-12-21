//! Internal GUI state that persists across frames.
//!
//! In an immediate-mode GUI, widget *values* (checkbox bools, slider numbers,
//! input strings) are owned by the application. The library only stores
//! interaction state the application does not own: which widget is being
//! hovered/pressed/focused, text cursor positions, and the positions of
//! windows the user has moved.
//!
//! ## State lifetime: last-seen frame
//!
//! Every interactive widget records the last frame it was seen
//! (`last_seen`). At the end of a frame, `active`/`focused` entries whose
//! widget was not seen on that frame are cleared — conditional UI (a widget
//! that disappears while pressed/focused) must not leave interaction stuck
//! forever. Per-widget persistent state (window position/scroll, text
//! cursor) is retained for [`STATE_RETENTION_FRAMES`] frames after it was
//! last built (`state_seen`), then cleared so dynamic labels do not leak
//! memory over the application's lifetime. The two records differ for
//! suppressed content (inside a collapsed window): it keeps being built,
//! so its persistent state is retained, but it is not interactive, so it
//! must not keep `active`/`focused` alive.

use std::collections::HashMap;

use crate::geometry::{Rect, Vec2};
use crate::id::Id;

/// How many frames persistent widget/window state is retained after it
/// was last seen, before being cleared in `end_frame`.
/// 3600 frames ≈ 60 seconds at 60 fps.
pub(crate) const STATE_RETENTION_FRAMES: u64 = 3600;

/// Persistent state of one window.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WindowState {
    pub pos: Vec2,
    /// Size resulting from user resizing (or the initial size).
    pub size: Vec2,
    pub scroll_y: f32,
    /// Whether the content is hidden (only the title bar is shown).
    pub collapsed: bool,
    /// Measured content height from the last frame the window was fully open,
    /// including top+bottom padding. Basis for the scroll limit and
    /// the next frame's scrollbar geometry.
    pub content_height: f32,
}

/// Width of a window's vertical scrollbar track.
pub(crate) const SCROLLBAR_WIDTH: f32 = 12.0;
/// Minimum scrollbar thumb height.
const SCROLLBAR_MIN_THUMB: f32 = 24.0;

/// Scrollbar track/thumb geometry for a given scroll offset.
/// `rect` is the visible window rect, `content_height` the measured
/// content height (including padding), `viewport_height` the height of
/// the visible content area.
pub(crate) fn scrollbar_geom(
    rect: Rect,
    title_height: f32,
    content_height: f32,
    viewport_height: f32,
    scroll_y: f32,
) -> ScrollbarGeom {
    let track = Rect::new(
        Vec2::new(
            rect.min.x + rect.width() - SCROLLBAR_WIDTH - 2.0,
            rect.min.y + title_height + 2.0,
        ),
        Vec2::new(SCROLLBAR_WIDTH, (viewport_height - 4.0).max(0.0)),
    );
    let max_scroll = (content_height - viewport_height).max(0.0);
    let thumb_height = if content_height > 0.0 {
        (track.height() * viewport_height / content_height)
            .clamp(SCROLLBAR_MIN_THUMB.min(track.height()), track.height())
    } else {
        track.height()
    };
    let travel = (track.height() - thumb_height).max(0.0);
    let fraction = if max_scroll > 0.0 {
        (scroll_y / max_scroll).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let thumb = Rect::new(
        Vec2::new(track.min.x, track.min.y + travel * fraction),
        Vec2::new(SCROLLBAR_WIDTH, thumb_height),
    );
    ScrollbarGeom { track, thumb }
}

/// Vertical scrollbar geometry of one window on the active frame.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ScrollbarGeom {
    pub track: Rect,
    pub thumb: Rect,
}

/// A window currently open on the active frame. Stored as a stack
/// so `window_end` (and automatic closing in `end_frame`) knows the
/// geometry, collapse status, and scrollbar to finalize.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WindowFrame {
    pub id: Id,
    /// The rect actually shown (height = title bar when collapsed).
    pub rect: Rect,
    pub title_height: f32,
    pub collapsed: bool,
    /// This window is inside a collapsed window: not drawn,
    /// not interactive, but begin/end remain balanced.
    pub suppressed: bool,
    /// Content padding when the window started.
    pub padding: Vec2,
    /// Scroll offset used this frame.
    pub scroll_y: f32,
    /// Scrollbar to draw at the end of the window, if any.
    pub scrollbar: Option<ScrollbarGeom>,
    /// Scrollbar is hovered/dragged (for the thumb color).
    pub scrollbar_hot: bool,
    pub scrollbar_active: bool,
    /// Depths of the (id, layout, clip) stacks before this window
    /// pushed its own scope. At `window_end` each stack must be
    /// exactly one deeper; anything else means the application
    /// left a `push_id`/`begin_horizontal`/… unbalanced inside
    /// the window (or popped the window's own scope), which
    /// panics instead of leaking into the rest of the frame.
    pub stack_depths: (usize, usize, usize),
}

/// Persistent editing state of one text input: cursor and
/// selection anchor, both byte indices snapped to grapheme-cluster
/// boundaries. The selection is the range between `anchor` and
/// `cursor`; it is empty when they are equal.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TextEditState {
    pub cursor: usize,
    pub anchor: usize,
}

/// All internal [`crate::FoxGui`] state. There is no global state:
/// each `FoxGui` instance has its own `GuiState`.
#[derive(Debug, Default)]
pub(crate) struct GuiState {
    /// The widget under the mouse on this frame.
    pub hot: Option<Id>,
    /// The widget being pressed/dragged (mouse held down).
    pub active: Option<Id>,
    /// The widget holding keyboard focus.
    pub focused: Option<Id>,
    /// Cursor + selection anchor per text input.
    pub text_edits: HashMap<Id, TextEditState>,
    /// Last text-field press, for double-click word selection:
    /// (field id, elapsed time, mouse position).
    pub last_text_press: Option<(Id, f32, Vec2)>,
    /// Position and scroll per window.
    pub windows: HashMap<Id, WindowState>,
    /// Drag offset when a window title bar starts being dragged
    /// (mouse position relative to the window corner).
    pub window_drag_offset: Option<Vec2>,
    /// Resize drag in progress:
    /// (resize zone id, initial mouse position, initial window size,
    /// change width, change height).
    pub window_resize_drag: Option<(Id, Vec2, Vec2, bool, bool)>,
    /// Scrollbar thumb drag in progress:
    /// (scrollbar id, mouse offset from the thumb's top edge).
    pub scrollbar_drag: Option<(Id, f32)>,
    /// Last title bar press, for collapse double-click detection:
    /// (window id, elapsed time, mouse position).
    pub last_title_press: Option<(Id, f32, Vec2)>,
    /// The slider whose drag started on the track (not its label).
    /// Only this slider's value follows the mouse.
    pub slider_drag_id: Option<Id>,
    /// Last frame each interactive widget was seen interactively.
    pub last_seen: HashMap<Id, u64>,
    /// Last frame each widget/window was built (including while
    /// suppressed inside a collapsed window, and including
    /// programmatic window state). Basis for persistent-state
    /// retention only; never keeps `active`/`focused` alive.
    pub state_seen: HashMap<Id, u64>,
}

impl GuiState {
    /// Record that widget `id` was seen interactively on frame
    /// `frame` (also refreshes persistent-state retention).
    pub fn mark_seen(&mut self, id: Id, frame: u64) {
        self.last_seen.insert(id, frame);
        self.state_seen.insert(id, frame);
    }

    /// Record that widget/window `id` was built on frame `frame`
    /// without being interactive (suppressed inside a collapsed
    /// window, or programmatic window state). Refreshes
    /// persistent-state retention only.
    pub fn mark_state_seen(&mut self, id: Id, frame: u64) {
        self.state_seen.insert(id, frame);
    }

    fn seen_in(&self, id: Id, frame: u64) -> bool {
        self.last_seen.get(&id) == Some(&frame)
    }

    /// Clear `active`/`focused` entries whose widget was not seen
    /// on frame `frame` (just ended), and discard persistent state
    /// that has passed its retention period.
    pub fn end_frame_cleanup(&mut self, frame: u64) {
        if let Some(active) = self.active {
            if !self.seen_in(active, frame) {
                self.active = None;
                // A window drag whose widget disappeared is cancelled too,
                // so a stale offset does not stick to the next drag.
                self.window_drag_offset = None;
                self.window_resize_drag = None;
                self.scrollbar_drag = None;
                self.slider_drag_id = None;
            }
        }
        if let Some(focused) = self.focused {
            if !self.seen_in(focused, frame) {
                self.focused = None;
            }
        }

        let state_seen = &self.state_seen;
        let retained = |id: &Id| {
            state_seen
                .get(id)
                .is_some_and(|seen| frame.saturating_sub(*seen) <= STATE_RETENTION_FRAMES)
        };
        self.windows.retain(|id, _| retained(id));
        self.text_edits.retain(|id, _| retained(id));
        self.last_seen
            .retain(|_, seen| frame.saturating_sub(*seen) <= STATE_RETENTION_FRAMES);
        self.state_seen
            .retain(|_, seen| frame.saturating_sub(*seen) <= STATE_RETENTION_FRAMES);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(name: &str) -> Id {
        Id::derive(Id::ROOT, name)
    }

    #[test]
    fn active_and_focus_cleared_when_widget_missing() {
        let mut state = GuiState::default();
        let button = id("tombol");
        let field = id("field");
        state.active = Some(button);
        state.focused = Some(field);
        state.window_drag_offset = Some(Vec2::new(1.0, 2.0));
        state.mark_seen(button, 1);
        state.mark_seen(field, 1);

        // Frame 2: both are gone.
        state.end_frame_cleanup(2);
        assert_eq!(state.active, None);
        assert_eq!(state.focused, None);
        assert_eq!(state.window_drag_offset, None);
    }

    #[test]
    fn active_and_focus_kept_while_widget_visible() {
        let mut state = GuiState::default();
        let button = id("tombol");
        state.active = Some(button);
        state.focused = Some(button);
        state.mark_seen(button, 7);
        state.end_frame_cleanup(7);
        assert_eq!(state.active, Some(button));
        assert_eq!(state.focused, Some(button));
    }

    #[test]
    fn suppressed_state_retained_but_focus_not_kept() {
        let mut state = GuiState::default();
        let field = id("field");
        state.focused = Some(field);
        state.text_edits.insert(
            field,
            TextEditState {
                cursor: 2,
                anchor: 2,
            },
        );
        state.mark_seen(field, 1);

        // Built while suppressed for longer than the retention
        // period: persistent state survives, keyboard focus does not.
        for frame in 2..=(2 + STATE_RETENTION_FRAMES + 10) {
            state.mark_state_seen(field, frame);
            state.end_frame_cleanup(frame);
        }
        assert_eq!(state.focused, None);
        assert!(state.text_edits.contains_key(&field));

        // Once it stops being built at all, retention expires.
        let last = 2 + STATE_RETENTION_FRAMES + 10;
        state.end_frame_cleanup(last + STATE_RETENTION_FRAMES + 1);
        assert!(!state.text_edits.contains_key(&field));
    }

    #[test]
    fn persistent_state_collected_after_retention() {
        let mut state = GuiState::default();
        let window = id("window");
        state.windows.insert(
            window,
            WindowState {
                pos: Vec2::new(10.0, 10.0),
                size: Vec2::new(340.0, 260.0),
                scroll_y: 0.0,
                collapsed: false,
                content_height: 0.0,
            },
        );
        state.text_edits.insert(
            window,
            TextEditState {
                cursor: 3,
                anchor: 3,
            },
        );
        state.mark_seen(window, 1);

        // Still within the retention period: kept.
        state.end_frame_cleanup(1 + STATE_RETENTION_FRAMES);
        assert!(state.windows.contains_key(&window));
        assert!(state.text_edits.contains_key(&window));

        // Past the retention period: cleared, including the last-seen record.
        state.end_frame_cleanup(2 + STATE_RETENTION_FRAMES);
        assert!(!state.windows.contains_key(&window));
        assert!(!state.text_edits.contains_key(&window));
        assert!(!state.last_seen.contains_key(&window));
    }
}
