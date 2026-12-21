//! Widget slider angka: seret dengan mouse, atau panah kiri/kanan
//! saat slider memegang fokus.
//!
//! ## Semantik range dan nilai tidak valid
//!
//! Slider tidak pernah panic dan tidak pernah menghasilkan draw command
//! berkoordinat NaN/inf, apa pun range dan nilai yang diberikan aplikasi:
//!
//! - Range terbalik (`10.0..=0.0`) ditukar menjadi `0.0..=10.0`.
//! - Batas `NaN` diganti batas lainnya; kedua batas `NaN` menjadi
//!   `0.0..=0.0`.
//! - Batas tak hingga (`±inf`) di-clamp ke `±f32::MAX`.
//! - Nilai `NaN` diganti batas bawah range; nilai `±inf` dan nilai di
//!   luar range di-clamp ke dalam range.
//!
//! ## Area interaksi label
//!
//! Seluruh rect slider (track + label) adalah area hover/fokus, tetapi
//! nilai hanya berubah bila seretan **dimulai di atas track**. Klik
//! pada label hanya memberi fokus keyboard (panah kiri/kanan tetap
//! bekerja) dan tidak melompatkan nilai; menyeret dari label masuk ke
//! track sambil menahan tombol juga tidak mengubah nilai. Ini
//! perilaku yang paling tidak mengejutkan: label adalah keterangan,
//! bukan bagian dari track (temuan S6 review arsitektur).
//!
//! Sanitasi ini berlaku juga untuk [`crate::FoxGui::slider_int`]
//! (range terbalik ditukar), yang dihitung dengan aritmetika integer
//! dan `f64` — bukan lewat `f32` — sehingga nilai besar di atas 2^24
//! tidak berubah diam-diam tanpa interaksi.

use std::ops::RangeInclusive;

use crate::context::FoxGui;
use crate::draw::DrawCommand;
use crate::geometry::{Rect, Vec2};
use crate::id::split_label;
use crate::input::{Key, MouseButton};
use crate::response::Response;

/// Lebar track slider yang diinginkan sebelum dibatasi ruang tersedia.
const PREFERRED_TRACK_WIDTH: f32 = 180.0;

/// Hasil tahap interaksi slider, sebelum nilai akhir dihitung pemanggil.
struct SliderInteraction {
    response: Response,
    /// Rect layout penuh (track + label).
    rect: Rect,
    /// Rect track saja.
    track: Rect,
    /// Fraksi track `0.0..=1.0` dari posisi mouse, bila pengguna sedang
    /// menyeret atau baru saja mengklik track.
    dragged_fraction: Option<f64>,
    /// Arah panah keyboard frame ini: -1, 0, atau +1 langkah.
    key_direction: i32,
}

/// Menyanitasi batas range slider `f32` menjadi pasangan `(min, max)`
/// berhingga dengan `min <= max`. Lihat dokumentasi modul.
fn sanitize_bounds(start: f32, end: f32) -> (f64, f64) {
    let (mut min, mut max) = (f64::from(start), f64::from(end));
    if min.is_nan() && max.is_nan() {
        return (0.0, 0.0);
    }
    if min.is_nan() {
        min = max;
    }
    if max.is_nan() {
        max = min;
    }
    // Batas tak hingga menjadi ±f32::MAX agar span tetap berhingga.
    let limit = f64::from(f32::MAX);
    min = min.clamp(-limit, limit);
    max = max.clamp(-limit, limit);
    if min > max {
        std::mem::swap(&mut min, &mut max);
    }
    (min, max)
}

/// Menyanitasi nilai slider: `NaN` menjadi `min`, selebihnya di-clamp
/// ke `min..=max` (keduanya sudah berhingga dan terurut).
fn sanitize_value(value: f32, min: f64, max: f64) -> f64 {
    let value = f64::from(value);
    if value.is_nan() {
        min
    } else {
        value.clamp(min, max)
    }
}

impl FoxGui {
    /// Menampilkan slider `f32` dalam `range` (inklusif kedua ujungnya).
    ///
    /// Nilai selalu di-clamp ke dalam range. Menyeret mouse di atas
    /// track mengubah nilai dan mengeset [`Response::changed`]. Range
    /// terbalik ditukar, batas/nilai `NaN` dan tak hingga disanitasi —
    /// lihat dokumentasi modul `widgets::slider` untuk semantik persisnya.
    /// Slider ini tidak pernah panic karena range atau nilai.
    pub fn slider(&mut self, label: &str, value: &mut f32, range: RangeInclusive<f32>) -> Response {
        let (min, max) = sanitize_bounds(*range.start(), *range.end());
        let span = max - min;
        let old = *value;
        let mut current = sanitize_value(old, min, max);

        let interaction = self.slider_interaction(label);
        if let Some(fraction) = interaction.dragged_fraction {
            current = min + fraction * span;
        }
        if interaction.key_direction != 0 {
            current += f64::from(interaction.key_direction) * span / 100.0;
        }
        current = current.clamp(min, max);
        // `current` berhingga dan di dalam ±f32::MAX, jadi cast aman.
        *value = current as f32;

        let mut response = interaction.response;
        if old.is_nan() || (*value - old).abs() > f32::EPSILON {
            response.set_changed(true);
        }

        let fraction = if span > 0.0 {
            (current - min) / span
        } else {
            0.0
        };
        let value_text = format!("{value:.2}");
        self.draw_slider(label, &interaction, fraction, &value_text);
        response
    }

    /// Menampilkan slider bilangan bulat dalam `range` (inklusif).
    ///
    /// Dihitung dengan aritmetika integer/`f64`, bukan lewat `f32`,
    /// sehingga nilai besar (di atas 2^24) tidak kehilangan presisi dan
    /// tidak berubah tanpa interaksi. Range terbalik ditukar; nilai di
    /// luar range di-clamp. Panah keyboard menggeser sebesar
    /// `max(1, span / 100)`.
    pub fn slider_int(
        &mut self,
        label: &str,
        value: &mut i32,
        range: RangeInclusive<i32>,
    ) -> Response {
        let (mut min, mut max) = (i64::from(*range.start()), i64::from(*range.end()));
        if min > max {
            std::mem::swap(&mut min, &mut max);
        }
        let span = max - min;
        let old = *value;
        let mut current = i64::from(old).clamp(min, max);

        let interaction = self.slider_interaction(label);
        if let Some(fraction) = interaction.dragged_fraction {
            // span <= 2^32 - 1 terwakili persis di f64; hasil dibulatkan
            // ke integer terdekat lalu di-clamp lagi untuk keamanan.
            current = min + (fraction * span as f64).round() as i64;
        }
        if interaction.key_direction != 0 {
            let step = (span / 100).max(1);
            current += i64::from(interaction.key_direction) * step;
        }
        current = current.clamp(min, max);
        // `current` di dalam range i32 hasil sanitasi, jadi cast aman.
        *value = current as i32;

        let mut response = interaction.response;
        if *value != old {
            response.set_changed(true);
        }

        let fraction = if span > 0 {
            (current - min) as f64 / span as f64
        } else {
            0.0
        };
        let value_text = value.to_string();
        self.draw_slider(label, &interaction, fraction, &value_text);
        response
    }

    /// Tahap bersama slider: alokasi layout, interaksi mouse/keyboard,
    /// dan perhitungan fraksi seretan. Nilai akhir dihitung pemanggil
    /// agar `f32` dan `i32` masing-masing memakai aritmetika yang tepat.
    fn slider_interaction(&mut self, label: &str) -> SliderInteraction {
        let (display, _) = split_label(label);
        let text_size = self.measure_text(display);
        let spacing = self.style().item_spacing.x;
        let available = self.available_width();
        let track_width = PREFERRED_TRACK_WIDTH
            .min((available - text_size.x - spacing).max(60.0))
            .max(40.0);
        let size = Vec2::new(
            track_width + spacing + text_size.x,
            self.style().frame_height(),
        );
        let rect = self.allocate(size);
        let track = Rect::new(rect.min, Vec2::new(track_width, rect.height()));
        let id = self.make_id(label);
        let response = self.interact(id, rect);

        // Drag hanya sah bila tekanan dimulai di atas track, bukan
        // label (S6). Catat asal drag saat tombol pertama ditekan;
        // label yang diklik hanya memberi fokus lewat `interact`.
        let pressed = self.input().is_mouse_pressed(MouseButton::Left);
        let released = self.input().is_mouse_released(MouseButton::Left);
        if pressed && response.hovered() && track.contains(self.input().mouse_pos) {
            self.state_mut().slider_drag_id = Some(id);
        }
        let drag_from_track = self.state().slider_drag_id == Some(id);

        // Seret mouse: aktif selama tombol ditahan, termasuk saat mouse
        // keluar track (fraksi di-clamp). Klik lepas di track juga
        // diterapkan lewat `clicked`.
        let dragging = drag_from_track
            && ((self.is_active(id) && self.input().is_mouse_down(MouseButton::Left))
                || response.clicked());
        let dragged_fraction = if dragging && !self.is_suppressed() && track.width() > 0.0 {
            let fraction = f64::from((self.input().mouse_pos.x - track.min.x) / track.width());
            // Posisi mouse NaN dari backend tidak boleh meracuni nilai.
            fraction.is_finite().then(|| fraction.clamp(0.0, 1.0))
        } else {
            None
        };

        if released && self.state().slider_drag_id == Some(id) {
            self.state_mut().slider_drag_id = None;
        }

        // Panah keyboard saat fokus.
        let mut key_direction = 0;
        if response.focused() {
            if self.input().is_key_pressed(Key::Left) {
                key_direction -= 1;
            }
            if self.input().is_key_pressed(Key::Right) {
                key_direction += 1;
            }
        }

        SliderInteraction {
            response,
            rect,
            track,
            dragged_fraction,
            key_direction,
        }
    }

    /// Menggambar track, isian, grab, nilai, dan label slider.
    /// `fraction` di-clamp ke `0.0..=1.0`; nilai non-finite menjadi 0,
    /// sehingga koordinat gambar selalu berhingga.
    fn draw_slider(
        &mut self,
        label: &str,
        interaction: &SliderInteraction,
        fraction: f64,
        value_text: &str,
    ) {
        let (display, _) = split_label(label);
        let text_size = self.measure_text(display);
        let spacing = self.style().item_spacing.x;
        let rect = interaction.rect;
        let track = interaction.track;
        let ratio = if fraction.is_finite() {
            fraction.clamp(0.0, 1.0) as f32
        } else {
            0.0
        };

        let colors = self.style().colors;
        self.draw(DrawCommand::Rect {
            rect: track,
            color: if interaction.response.hovered() {
                colors.frame_hovered
            } else {
                colors.frame_bg
            },
            rounding: self.style().rounding,
            border_width: self.style().border_width,
            border_color: colors.border,
        });
        if ratio > 0.0 {
            self.draw(DrawCommand::Rect {
                rect: Rect::new(track.min, Vec2::new(track.width() * ratio, track.height())),
                color: colors.button_active,
                rounding: self.style().rounding,
                border_width: 0.0,
                border_color: crate::style::Color::TRANSPARENT,
            });
        }
        let grab_radius = track.height() * 0.32;
        self.draw(DrawCommand::Circle {
            center: Vec2::new(
                track.min.x + track.width() * ratio,
                track.min.y + track.height() * 0.5,
            ),
            radius: grab_radius,
            color: colors.accent,
        });

        let value_size = self.measure_text(value_text);
        self.draw(DrawCommand::Text {
            pos: Vec2::new(
                track.min.x + (track.width() - value_size.x) * 0.5,
                track.min.y + (track.height() - value_size.y) * 0.5,
            ),
            text: value_text.to_string(),
            color: colors.text,
            font_size: self.style().font_size,
        });
        if !display.is_empty() {
            self.draw(DrawCommand::Text {
                pos: Vec2::new(
                    rect.min.x + track.width() + spacing,
                    rect.min.y + (rect.height() - text_size.y) * 0.5,
                ),
                text: display.to_string(),
                color: colors.text,
                font_size: self.style().font_size,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_bounds_swaps_reversed_and_replaces_nan() {
        assert_eq!(sanitize_bounds(1.0, 0.0), (0.0, 1.0));
        assert_eq!(sanitize_bounds(f32::NAN, 2.0), (2.0, 2.0));
        assert_eq!(sanitize_bounds(2.0, f32::NAN), (2.0, 2.0));
        assert_eq!(sanitize_bounds(f32::NAN, f32::NAN), (0.0, 0.0));
        let (min, max) = sanitize_bounds(f32::NEG_INFINITY, f32::INFINITY);
        assert!(min.is_finite() && max.is_finite() && min < max);
    }

    #[test]
    fn sanitize_value_replaces_nan_and_clamps() {
        assert_eq!(sanitize_value(f32::NAN, 2.0, 5.0), 2.0);
        assert_eq!(sanitize_value(f32::INFINITY, 0.0, 1.0), 1.0);
        assert_eq!(sanitize_value(-3.0, 0.0, 1.0), 0.0);
        assert_eq!(sanitize_value(0.25, 0.0, 1.0), 0.25);
    }
}
