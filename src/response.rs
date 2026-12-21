//! [`Response`]: hasil interaksi satu widget pada satu frame.

use crate::geometry::Rect;
use crate::id::Id;

/// Hasil pemanggilan sebuah widget.
///
/// Pola pemakaian umum:
///
/// ```no_run
/// # use foxgui::{FoxGui, Input};
/// # let mut gui = FoxGui::new();
/// # gui.begin_frame(Input::default());
/// if gui.button("Simpan").clicked() {
///     // pengguna mengklik tombol pada frame ini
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

    /// Id widget ini.
    pub fn id(&self) -> Id {
        self.id
    }

    /// Area yang ditempati widget pada frame ini.
    pub fn rect(&self) -> Rect {
        self.rect
    }

    /// Mouse berada di atas widget.
    pub fn hovered(&self) -> bool {
        self.hovered
    }

    /// Widget diklik pada frame ini: ditekan dan dilepas di atas widget.
    pub fn clicked(&self) -> bool {
        self.clicked
    }

    /// Nilai widget berubah pada frame ini (checkbox, slider, input teks).
    pub fn changed(&self) -> bool {
        self.changed
    }

    /// Widget sedang memegang fokus keyboard (mis. input teks aktif).
    pub fn focused(&self) -> bool {
        self.focused
    }
}
