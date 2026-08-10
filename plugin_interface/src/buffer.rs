//! Безопасное представление RGBA-изображения поверх плоского буфера байтов.
//!
//! Плагин получает из FFI сырой указатель, но работает уже с [`RgbaBuffer`]:
//! доступ к пикселям идёт через проверяемые координаты, поэтому выйти за
//! границы переданной хостом памяти логика плагина не может.

/// Байтов на пиксель в формате RGBA.
pub const BYTES_PER_PIXEL: usize = 4;

/// Один пиксель: R, G, B, A.
pub type Pixel = [u8; BYTES_PER_PIXEL];

/// Ожидаемая длина буфера для изображения `width` × `height`.
///
/// `None` при переполнении: на 32-битной платформе `width * height * 4` не
/// влезает в `usize` уже на больших картинках. Молча завернувшееся умножение
/// дало бы слишком короткий срез и чтение чужой памяти.
#[must_use]
pub fn expected_len(width: u32, height: u32) -> Option<usize> {
    (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(BYTES_PER_PIXEL)
}

/// Ошибка построения [`RgbaBuffer`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BufferError {
    /// `width * height * 4` не помещается в адресное пространство.
    #[error("размеры {width}x{height} не помещаются в адресное пространство")]
    SizeOverflow { width: u32, height: u32 },

    /// Длина буфера не соответствует заявленным размерам.
    #[error(
        "длина буфера {actual} не совпадает с ожидаемой {expected} \
         для изображения {width}x{height}"
    )]
    LengthMismatch {
        width: u32,
        height: u32,
        /// Сколько байт требуется: `width * height * 4`.
        expected: usize,
        actual: usize,
    },
}

/// Изменяемое RGBA-изображение поверх среза байтов.
///
/// Конструктор держит инвариант: длина среза ровно
/// `width * height * BYTES_PER_PIXEL`. Отсюда и безопасность доступа — смещение
/// пикселя с координатами внутри `width` × `height` за срез не выйдет.
#[derive(Debug)]
pub struct RgbaBuffer<'a> {
    width: u32,
    height: u32,
    pixels: &'a mut [u8],
}

impl<'a> RgbaBuffer<'a> {
    /// Оборачивает срез, проверяя, что его длина соответствует размерам.
    ///
    /// # Ошибки
    ///
    /// [`BufferError::SizeOverflow`], если `width * height * 4` не помещается в
    /// `usize`, и [`BufferError::LengthMismatch`], если длина среза не равна
    /// ожидаемой.
    pub fn new(width: u32, height: u32, pixels: &'a mut [u8]) -> Result<Self, BufferError> {
        let expected =
            expected_len(width, height).ok_or(BufferError::SizeOverflow { width, height })?;
        if pixels.len() != expected {
            return Err(BufferError::LengthMismatch {
                width,
                height,
                expected,
                actual: pixels.len(),
            });
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    #[must_use]
    pub const fn height(&self) -> u32 {
        self.height
    }

    /// Плоский буфер RGBA целиком.
    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        self.pixels
    }

    /// Плоский буфер RGBA целиком, для записи.
    #[must_use]
    pub fn pixels_mut(&mut self) -> &mut [u8] {
        self.pixels
    }

    /// Смещение начала пикселя `(x, y)` в буфере или `None` вне границ.
    #[must_use]
    fn offset(&self, x: u32, y: u32) -> Option<usize> {
        if x >= self.width || y >= self.height {
            return None;
        }
        // Умножение не переполнится: произведение размеров уже проверено в
        // `new`, а координаты строго меньше размеров.
        let index = (y as usize) * (self.width as usize) + (x as usize);
        Some(index * BYTES_PER_PIXEL)
    }

    /// Значение пикселя `(x, y)` или `None`, если координаты вне границ.
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<Pixel> {
        let offset = self.offset(x, y)?;
        let bytes = &self.pixels[offset..offset + BYTES_PER_PIXEL];
        Some([bytes[0], bytes[1], bytes[2], bytes[3]])
    }

    /// Записывает пиксель `(x, y)`. Возвращает `false`, если координаты вне
    /// границ; буфер в этом случае не меняется.
    pub fn set_pixel(&mut self, x: u32, y: u32, value: Pixel) -> bool {
        let Some(offset) = self.offset(x, y) else {
            return false;
        };
        self.pixels[offset..offset + BYTES_PER_PIXEL].copy_from_slice(&value);
        true
    }

    /// Меняет местами два пикселя. Возвращает `false`, если хотя бы одна пара
    /// координат вне границ; буфер в этом случае не меняется.
    pub fn swap_pixels(&mut self, first: (u32, u32), second: (u32, u32)) -> bool {
        let (Some(left), Some(right)) = (
            self.offset(first.0, first.1),
            self.offset(second.0, second.1),
        ) else {
            return false;
        };
        for byte in 0..BYTES_PER_PIXEL {
            self.pixels.swap(left + byte, right + byte);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{BYTES_PER_PIXEL, BufferError, RgbaBuffer, expected_len};

    #[test]
    fn expected_len_multiplies_dimensions() {
        assert_eq!(expected_len(3, 2), Some(3 * 2 * BYTES_PER_PIXEL));
        assert_eq!(expected_len(0, 0), Some(0));
    }

    #[test]
    fn expected_len_detects_overflow() {
        assert_eq!(expected_len(u32::MAX, u32::MAX), None);
    }

    #[test]
    fn new_rejects_wrong_length() {
        let mut pixels = [0_u8; 4];
        let error = RgbaBuffer::new(2, 2, &mut pixels).unwrap_err();
        assert_eq!(
            error,
            BufferError::LengthMismatch {
                width: 2,
                height: 2,
                expected: 16,
                actual: 4,
            }
        );
    }

    #[test]
    fn pixel_roundtrip() {
        let mut pixels = [0_u8; 2 * BYTES_PER_PIXEL];
        let mut image = RgbaBuffer::new(2, 1, &mut pixels).unwrap();

        assert!(image.set_pixel(1, 0, [1, 2, 3, 4]));
        assert_eq!(image.pixel(1, 0), Some([1, 2, 3, 4]));
        assert_eq!(image.pixel(0, 0), Some([0, 0, 0, 0]));
    }

    #[test]
    fn out_of_bounds_access_is_rejected() {
        let mut pixels = [0_u8; BYTES_PER_PIXEL];
        let mut image = RgbaBuffer::new(1, 1, &mut pixels).unwrap();

        assert_eq!(image.pixel(1, 0), None);
        assert_eq!(image.pixel(0, 1), None);
        assert!(!image.set_pixel(0, 1, [9, 9, 9, 9]));
        assert!(!image.swap_pixels((0, 0), (5, 5)));
        assert_eq!(image.pixels(), &[0, 0, 0, 0]);
    }

    #[test]
    fn swap_exchanges_whole_pixels() {
        let mut pixels = [1, 2, 3, 4, 5, 6, 7, 8];
        let mut image = RgbaBuffer::new(2, 1, &mut pixels).unwrap();

        assert!(image.swap_pixels((0, 0), (1, 0)));
        assert_eq!(image.pixels(), &[5, 6, 7, 8, 1, 2, 3, 4]);
    }
}
