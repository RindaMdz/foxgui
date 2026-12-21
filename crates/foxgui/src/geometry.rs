//! Tipe geometri 2D dasar: [`Vec2`] dan [`Rect`].
//!
//! Koordinat memakai satuan piksel logis dengan titik asal di kiri-atas
//! layar dan sumbu Y mengarah ke bawah, konvensi yang umum untuk GUI.

/// Vektor / titik 2D dalam piksel logis.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    /// Komponen horizontal.
    pub x: f32,
    /// Komponen vertikal.
    pub y: f32,
}

impl Vec2 {
    /// Vektor nol `(0, 0)`.
    pub const ZERO: Self = Self { x: 0.0, y: 0.0 };

    /// Membuat vektor baru.
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

impl std::ops::Add for Vec2 {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl std::ops::Sub for Vec2 {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y)
    }
}

/// Persegi panjang yang didefinisikan oleh sudut kiri-atas dan ukuran.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    /// Sudut kiri-atas.
    pub min: Vec2,
    /// Lebar (`size.x`) dan tinggi (`size.y`).
    pub size: Vec2,
}

impl Rect {
    /// Membuat rect dari sudut kiri-atas dan ukuran.
    pub const fn new(min: Vec2, size: Vec2) -> Self {
        Self { min, size }
    }

    /// Membuat rect dari koordinat kiri-atas dan lebar/tinggi.
    pub const fn from_xywh(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self::new(Vec2::new(x, y), Vec2::new(width, height))
    }

    /// Sudut kanan-bawah (eksklusif untuk keperluan hit-test).
    pub fn max(&self) -> Vec2 {
        self.min + self.size
    }

    /// Lebar rect.
    pub fn width(&self) -> f32 {
        self.size.x
    }

    /// Tinggi rect.
    pub fn height(&self) -> f32 {
        self.size.y
    }

    /// Titik tengah rect.
    pub fn center(&self) -> Vec2 {
        Vec2::new(
            self.min.x + self.size.x * 0.5,
            self.min.y + self.size.y * 0.5,
        )
    }

    /// Apakah titik berada di dalam rect (tepi kiri/atas inklusif,
    /// tepi kanan/bawah eksklusif).
    pub fn contains(&self, point: Vec2) -> bool {
        point.x >= self.min.x
            && point.y >= self.min.y
            && point.x < self.min.x + self.size.x
            && point.y < self.min.y + self.size.y
    }

    /// Irisan (intersection) dua rect: area yang termasuk keduanya.
    ///
    /// Bila keduanya tidak tumpang tindih, hasilnya rect kosong
    /// (ukuran nol) di titik yang paling dekat dengan irisan yang
    /// tidak ada itu, sehingga `contains` selalu `false`. Ini operasi
    /// dasar clipping bersarang: clip efektif adalah irisan seluruh
    /// clip induknya.
    pub fn intersection(&self, other: Rect) -> Self {
        let min = Vec2::new(self.min.x.max(other.min.x), self.min.y.max(other.min.y));
        let max = Vec2::new(
            self.max().x.min(other.max().x),
            self.max().y.min(other.max().y),
        );
        Self::new(
            min,
            Vec2::new((max.x - min.x).max(0.0), (max.y - min.y).max(0.0)),
        )
    }

    /// Rect yang diperkecil sebesar `amount` di semua sisi.
    pub fn shrink(&self, amount: f32) -> Self {
        Self::new(
            Vec2::new(self.min.x + amount, self.min.y + amount),
            Vec2::new(
                (self.size.x - amount * 2.0).max(0.0),
                (self.size.y - amount * 2.0).max(0.0),
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_contains_point() {
        let rect = Rect::from_xywh(10.0, 20.0, 100.0, 50.0);
        assert!(rect.contains(Vec2::new(10.0, 20.0)));
        assert!(rect.contains(Vec2::new(109.9, 69.9)));
        assert!(!rect.contains(Vec2::new(110.0, 40.0)));
        assert!(!rect.contains(Vec2::new(5.0, 40.0)));
        assert_eq!(rect.center(), Vec2::new(60.0, 45.0));
    }

    #[test]
    fn rect_intersection() {
        let a = Rect::from_xywh(0.0, 0.0, 100.0, 100.0);
        let b = Rect::from_xywh(50.0, 60.0, 100.0, 100.0);
        assert_eq!(a.intersection(b), Rect::from_xywh(50.0, 60.0, 50.0, 40.0));
        // Rect di dalam rect lain: hasilnya rect dalam itu sendiri.
        let inner = Rect::from_xywh(10.0, 10.0, 20.0, 20.0);
        assert_eq!(a.intersection(inner), inner);
        // Tidak tumpang tindih: lebar nol, tidak mengandung titik apa pun.
        let far = Rect::from_xywh(200.0, 0.0, 50.0, 50.0);
        let empty = a.intersection(far);
        assert_eq!(empty.size.x, 0.0);
        assert!(!empty.contains(Vec2::new(200.0, 25.0)));
    }
}
