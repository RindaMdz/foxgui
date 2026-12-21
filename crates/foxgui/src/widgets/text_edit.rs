//! Widget input teks satu baris sederhana.
//!
//! Klik field **atau labelnya** untuk fokus (klik label tidak
//! mengubah isi maupun posisi kursor), ketik untuk menyisipkan
//! karakter di kursor,
//! Backspace/Delete menghapus, panah kiri/kanan serta Home/End
//! menggerakkan kursor, Enter/Escape melepas fokus. Seleksi teks,
//! clipboard, dan IME belum didukung pada MVP.

use crate::context::FoxGui;
use crate::draw::{DrawCommand, MouseCursor};
use crate::geometry::{Rect, Vec2};
use crate::id::split_label;
use crate::input::{Key, MouseButton};
use crate::response::Response;

/// Lebar field yang diinginkan sebelum dibatasi ruang tersedia.
const PREFERRED_FIELD_WIDTH: f32 = 200.0;

impl FoxGui {
    /// Menampilkan input teks satu baris yang mengikat `text` milik aplikasi.
    ///
    /// [`Response::changed`] diset pada frame ketika isi teks berubah.
    pub fn text_input(&mut self, label: &str, text: &mut String) -> Response {
        let (display, _) = split_label(label);
        let text_size = self.measure_text(display);
        let spacing = self.style().item_spacing.x;
        let available = self.available_width();
        let field_width = PREFERRED_FIELD_WIDTH
            .min((available - text_size.x - spacing).max(60.0))
            .max(40.0);
        let size = Vec2::new(
            field_width + spacing + text_size.x,
            self.style().frame_height(),
        );
        let rect = self.allocate(size);
        let field = Rect::new(rect.min, Vec2::new(field_width, rect.height()));
        let id = self.make_id(label);

        // Klik di luar field DAN labelnya melepas fokus field ini.
        // Klik pada label memberi fokus lewat `interact` di bawah
        // tanpa mengubah teks/kursor (S6).
        if self.input().is_mouse_pressed(MouseButton::Left)
            && !rect.contains(self.input().mouse_pos)
            && self.is_focused(id)
        {
            self.clear_focus();
        }

        let mut response = self.interact(id, rect);
        if response.hovered() && field.contains(self.input().mouse_pos) {
            self.request_cursor(MouseCursor::Text);
        }
        if self.is_suppressed() {
            // Di dalam window collapsed: tidak mengedit, tidak
            // menggambar (draw juga ter-suppress di context).
            response.set_focused(false);
            return response;
        }
        let focused = self.is_focused(id);
        response.set_focused(focused);

        if focused {
            let changed = self.edit_text(id, text);
            if changed {
                response.set_changed(true);
            }
        }
        // Fokus bisa dilepas oleh Enter/Escape di dalam edit_text.
        let focused = self.is_focused(id);
        response.set_focused(focused);

        // --- Gambar ---
        let colors = self.style().colors;
        self.draw(DrawCommand::Rect {
            rect: field,
            color: if response.hovered() || focused {
                colors.frame_hovered
            } else {
                colors.frame_bg
            },
            rounding: self.style().rounding,
            border_width: if focused {
                self.style().border_width.max(1.0)
            } else {
                self.style().border_width
            },
            border_color: if focused {
                colors.accent
            } else {
                colors.border
            },
        });

        let padding_x = self.style().frame_padding.x;
        let cursor = self.text_cursor(id, text);
        // Geser teks ke kiri bila kursor melewati tepi kanan field,
        // supaya kursor selalu terlihat.
        let cursor_width = self.measure_text(&text[..cursor]).x;
        let visible_width = (field.width() - padding_x * 2.0).max(1.0);
        let scroll_x = (cursor_width - visible_width).max(0.0);
        // Pusatkan kotak baris hasil pengukuran (tingginya dapat
        // melebihi font_size pada measurer font asli), bukan
        // font_size itu sendiri, agar teks dan kursor sepakat
        // dengan kotak yang digambar backend.
        let line_height = self.measure_text("").y;
        let text_pos = Vec2::new(
            field.min.x + padding_x - scroll_x,
            field.min.y + (field.height() - line_height) * 0.5,
        );

        self.push_clip(field.shrink(1.0));
        if !text.is_empty() {
            self.draw(DrawCommand::Text {
                pos: text_pos,
                text: text.clone(),
                color: colors.text,
                font_size: self.style().font_size,
            });
        }
        // Kursor berkedip: terlihat 0,6 detik, hilang 0,4 detik.
        if focused && self.elapsed_time() % 1.0 < 0.6 {
            let cursor_x = text_pos.x + cursor_width;
            self.draw(DrawCommand::Line {
                from: Vec2::new(cursor_x, field.min.y + 3.0),
                to: Vec2::new(cursor_x, field.min.y + field.height() - 3.0),
                color: colors.accent,
                width: 1.5,
            });
        }
        self.pop_clip();

        if !display.is_empty() {
            self.draw(DrawCommand::Text {
                pos: Vec2::new(
                    rect.min.x + field_width + spacing,
                    rect.min.y + (rect.height() - text_size.y) * 0.5,
                ),
                text: display.to_string(),
                color: colors.text,
                font_size: self.style().font_size,
            });
        }
        response
    }

    /// Posisi kursor tersimpan untuk field `id`, di-clamp ke batas
    /// karakter yang valid dari `text` saat ini.
    fn text_cursor(&mut self, id: crate::id::Id, text: &str) -> usize {
        let cursor = self
            .state_mut()
            .text_cursors
            .entry(id)
            .or_insert(text.len());
        *cursor = clamp_to_char_boundary(text, (*cursor).min(text.len()));
        *cursor
    }

    /// Memproses ketikan dan tombol edit untuk field yang fokus.
    /// Mengembalikan apakah isi teks berubah.
    fn edit_text(&mut self, id: crate::id::Id, text: &mut String) -> bool {
        let mut cursor = self.text_cursor(id, text);
        let mut changed = false;

        // Karakter yang diketik platform (layout keyboard sudah diterapkan).
        let typed = self.input().text_input.clone();
        for ch in typed.chars() {
            if !ch.is_control() {
                text.insert(cursor, ch);
                cursor += ch.len_utf8();
                changed = true;
            }
        }

        let keys = self.input().keys_pressed.clone();
        for key in keys {
            match key {
                Key::Backspace => {
                    if cursor > 0 {
                        let prev = prev_char_boundary(text, cursor);
                        text.replace_range(prev..cursor, "");
                        cursor = prev;
                        changed = true;
                    }
                }
                Key::Delete => {
                    if cursor < text.len() {
                        let next = next_char_boundary(text, cursor);
                        text.replace_range(cursor..next, "");
                        changed = true;
                    }
                }
                Key::Left => cursor = prev_char_boundary(text, cursor),
                Key::Right => cursor = next_char_boundary(text, cursor),
                Key::Home => cursor = 0,
                Key::End => cursor = text.len(),
                Key::Enter | Key::Escape => self.clear_focus(),
                Key::Up | Key::Down | Key::Tab | Key::Space => {}
            }
        }

        self.state_mut().text_cursors.insert(id, cursor);
        changed
    }
}

fn clamp_to_char_boundary(text: &str, mut index: usize) -> usize {
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

fn prev_char_boundary(text: &str, index: usize) -> usize {
    if index == 0 {
        return 0;
    }
    clamp_to_char_boundary(text, index - 1)
}

fn next_char_boundary(text: &str, index: usize) -> usize {
    if index >= text.len() {
        return text.len();
    }
    let mut next = index + 1;
    while next < text.len() && !text.is_char_boundary(next) {
        next += 1;
    }
    next
}
