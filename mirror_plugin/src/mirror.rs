//! Логика зеркального разворота.
//!
//! Модуль не знает ни про FFI, ни про сырые указатели: он работает с безопасным
//! [`RgbaBuffer`], поэтому тестируется обычными unit-тестами.

use plugin_interface::RgbaBuffer;

use crate::settings::MirrorSettings;

/// Применяет разворот к изображению на месте.
pub fn apply(image: &mut RgbaBuffer<'_>, settings: MirrorSettings) {
    if settings.horizontal {
        flip_horizontal(image);
    }
    if settings.vertical {
        flip_vertical(image);
    }
}

/// Зеркалит изображение слева направо.
fn flip_horizontal(image: &mut RgbaBuffer<'_>) {
    let (width, height) = (image.width(), image.height());

    for y in 0..height {
        // Идём до середины: вторая половина уже переставлена первой.
        for x in 0..width / 2 {
            let swapped = image.swap_pixels((x, y), (width - 1 - x, y));
            debug_assert!(swapped, "координаты внутри {width}x{height}");
        }
    }
}

/// Зеркалит изображение сверху вниз.
fn flip_vertical(image: &mut RgbaBuffer<'_>) {
    let (width, height) = (image.width(), image.height());

    for y in 0..height / 2 {
        for x in 0..width {
            let swapped = image.swap_pixels((x, y), (x, height - 1 - y));
            debug_assert!(swapped, "координаты внутри {width}x{height}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::apply;
    use crate::settings::MirrorSettings;
    use plugin_interface::RgbaBuffer;

    /// Буфер 2×2, где каждый пиксель помечен своим номером: удобно проверять
    /// перестановки побайтово.
    ///
    /// ```text
    /// [10..] [20..]
    /// [30..] [40..]
    /// ```
    fn sample_2x2() -> Vec<u8> {
        vec![
            10, 11, 12, 13, // (0, 0)
            20, 21, 22, 23, // (1, 0)
            30, 31, 32, 33, // (0, 1)
            40, 41, 42, 43, // (1, 1)
        ]
    }

    fn mirrored(horizontal: bool, vertical: bool) -> Vec<u8> {
        let mut pixels = sample_2x2();
        let mut image = RgbaBuffer::new(2, 2, pixels.as_mut_slice()).unwrap();
        apply(
            &mut image,
            MirrorSettings {
                horizontal,
                vertical,
            },
        );
        pixels
    }

    #[test]
    fn horizontal_swaps_columns() {
        assert_eq!(
            mirrored(true, false),
            vec![
                20, 21, 22, 23, //
                10, 11, 12, 13, //
                40, 41, 42, 43, //
                30, 31, 32, 33,
            ]
        );
    }

    #[test]
    fn vertical_swaps_rows() {
        assert_eq!(
            mirrored(false, true),
            vec![
                30, 31, 32, 33, //
                40, 41, 42, 43, //
                10, 11, 12, 13, //
                20, 21, 22, 23,
            ]
        );
    }

    #[test]
    fn both_flags_rotate_by_180_degrees() {
        assert_eq!(
            mirrored(true, true),
            vec![
                40, 41, 42, 43, //
                30, 31, 32, 33, //
                20, 21, 22, 23, //
                10, 11, 12, 13,
            ]
        );
    }

    #[test]
    fn no_flags_leave_image_untouched() {
        assert_eq!(mirrored(false, false), sample_2x2());
    }

    #[test]
    fn double_flip_returns_original() {
        let mut pixels = sample_2x2();
        let mut image = RgbaBuffer::new(2, 2, pixels.as_mut_slice()).unwrap();
        let settings = MirrorSettings {
            horizontal: true,
            vertical: true,
        };

        apply(&mut image, settings);
        apply(&mut image, settings);

        assert_eq!(pixels, sample_2x2());
    }

    #[test]
    fn odd_width_keeps_middle_column() {
        // 3×1: центральный пиксель остаётся на месте, крайние меняются.
        let mut pixels = vec![1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3];
        let mut image = RgbaBuffer::new(3, 1, pixels.as_mut_slice()).unwrap();

        apply(
            &mut image,
            MirrorSettings {
                horizontal: true,
                vertical: false,
            },
        );

        assert_eq!(pixels, vec![3, 3, 3, 3, 2, 2, 2, 2, 1, 1, 1, 1]);
    }
}
