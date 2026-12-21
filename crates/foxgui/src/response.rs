//! [`Response`]: the interaction result of one widget on one frame.

use crate::geometry::Rect;
use crate::id::Id;

/// The result of calling a widget.
///
/// Typical usage pattern:
///
/// ```no_run
/// # use foxgui::{FoxGui, Input};
/// # let mut gui = FoxGui::new();
/// # gui.begin_frame(Input::default());
/// if gui.button("Simpan").clicked() {
///     // the user clicked the button on this frame
/// }
/// # let _ = gui.end_frame();
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Response {
    id: Id,
    rect: Rect,
    hovered: bool,
    clicked: bool,
    changed: bool,
    focused: bool,
    has_selection: bool,
}

impl Response {
    pub(crate) fn new(id: Id, rect: Rect) -> Self {
        Self {
            id,
            rect,
            hovered: false,
            clicked: false,
            changed: false,
            focused: false,
            has_selection: false,
        }
    }

    pub(crate) fn set_hovered(&mut self, value: bool) {
        self.hovered = value;
    }

    pub(crate) fn set_clicked(&mut self, value: bool) {
        self.clicked = value;
    }

    pub(crate) fn set_changed(&mut self, value: bool) {
        self.changed = value;
    }

    pub(crate) fn set_focused(&mut self, value: bool) {
        self.focused = value;
    }

    pub(crate) fn set_has_selection(&mut self, value: bool) {
        self.has_selection = value;
    }

    /// This widget's Id.
    pub fn id(&self) -> Id {
        self.id
    }

    /// The area the widget occupies on this frame.
    pub fn rect(&self) -> Rect {
        self.rect
    }

    /// The mouse is over the widget.
    pub fn hovered(&self) -> bool {
        self.hovered
    }

    /// The widget was clicked this frame: pressed and released over it.
    pub fn clicked(&self) -> bool {
        self.clicked
    }

    /// The widget's value changed this frame (checkbox, slider, text input).
    pub fn changed(&self) -> bool {
        self.changed
    }

    /// The widget holds keyboard focus. Only keyboard-consuming
    /// widgets (`text_input`, `slider`, `slider_int`) can hold it;
    /// this is always `false` for buttons, checkboxes, labels,
    /// separators, and windows, and pressing those releases any
    /// existing keyboard focus.
    pub fn focused(&self) -> bool {
        self.focused
    }

    /// The widget currently has a non-empty text selection
    /// (text inputs; always `false` for other widgets).
    pub fn has_selection(&self) -> bool {
        self.has_selection
    }
}
