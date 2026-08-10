//! Логика размытия: box blur, разложенный на два одномерных прохода.
//!
//! Прямое усреднение по квадрату `(2r+1)²` стоит `O(r²)` на пиксель. Box blur —
//! разделимый фильтр: усреднение по строкам, а затем по столбцам даёт тот же
//! результат за `O(r)`. Внутри линии работает скользящее окно — при сдвиге на
//! пиксель из суммы вычитается ушедший элемент и прибавляется пришедший, — и
//! проход стоит `O(1)` на пиксель независимо от радиуса.
//!
//! За границей изображения пиксели «продолжаются» крайним значением
//! (clamp-to-edge). Иначе края получались бы темнее середины: там в окно
//! попадало бы меньше слагаемых.
//!
//! Несколько итераций такого усреднения по центральной предельной теореме
//! приближают результат к гауссову размытию.

use plugin_interface::{BYTES_PER_PIXEL, RgbaBuffer};

use crate::settings::BlurSettings;

/// Размывает изображение на месте.
pub fn apply(image: &mut RgbaBuffer<'_>, settings: BlurSettings) {
    let width = image.width() as usize;
    let height = image.height() as usize;
    if settings.is_noop() || width == 0 || height == 0 {
        return;
    }

    // Радиус больше длинной стороны ничего не добавляет: окно и так накрывает
    // линию целиком. Зажимаем по большей из сторон — одно значение подходит
    // обоим проходам.
    let radius = (settings.radius as usize).min(width.max(height));

    // Два буфера, между которыми проходы перекладывают результат: так ни один
    // проход не читает то, что сам же переписал.
    let mut front = image.pixels().to_vec();
    let mut back = vec![0_u8; front.len()];

    for _ in 0..settings.iterations {
        blur_axis(&front, &mut back, Axis::horizontal(width, height), radius);
        blur_axis(&back, &mut front, Axis::vertical(width, height), radius);
    }

    image.pixels_mut().copy_from_slice(&front);
}

/// Направление одномерного прохода по плоскому RGBA-буферу.
///
/// Оба прохода — это один и тот же алгоритм, отличается только то, как по
/// буферу двигаться: по строке шаг равен одному пикселю, по столбцу — целой
/// строке.
#[derive(Debug, Clone, Copy)]
struct Axis {
    /// Сколько пикселей в одной линии.
    line_len: usize,
    /// Сколько всего линий.
    lines: usize,
    /// Расстояние в байтах между соседними пикселями внутри линии.
    step: usize,
    /// Расстояние в байтах между началами соседних линий.
    stride: usize,
}

impl Axis {
    /// Проход по строкам: линия — строка изображения.
    const fn horizontal(width: usize, height: usize) -> Self {
        Self {
            line_len: width,
            lines: height,
            step: BYTES_PER_PIXEL,
            stride: width * BYTES_PER_PIXEL,
        }
    }

    /// Проход по столбцам: линия — столбец изображения.
    const fn vertical(width: usize, height: usize) -> Self {
        Self {
            line_len: height,
            lines: width,
            step: width * BYTES_PER_PIXEL,
            stride: BYTES_PER_PIXEL,
        }
    }

    /// Смещение начала пикселя `index` в линии `line`.
    const fn at(&self, line: usize, index: usize) -> usize {
        line * self.stride + index * self.step
    }
}

/// Прижимает координату к границам линии: всё, что за краем, повторяет крайний
/// пиксель.
fn clamp_index(index: isize, last: usize) -> usize {
    index.clamp(0, last as isize) as usize
}

/// Один проход усреднения вдоль оси: читает `src`, пишет `dst`.
///
/// Суммы держим в `u32`: в окне не больше `2 * MAX_RADIUS + 1` пикселей, то
/// есть максимум около 261 000 при значении канала 255 — до переполнения
/// далеко.
fn blur_axis(src: &[u8], dst: &mut [u8], axis: Axis, radius: usize) {
    debug_assert_eq!(src.len(), dst.len(), "буферы прохода разной длины");
    debug_assert!(axis.line_len > 0, "линия нулевой длины");

    let window = (2 * radius + 1) as u32;
    // Половина окна — поправка для округления к ближайшему целому.
    let half = window / 2;
    let last = axis.line_len - 1;

    for line in 0..axis.lines {
        // Стартовое окно для index = 0.
        let mut sums = [0_u32; BYTES_PER_PIXEL];
        for offset in -(radius as isize)..=(radius as isize) {
            let source = axis.at(line, clamp_index(offset, last));
            for (channel, sum) in sums.iter_mut().enumerate() {
                *sum += u32::from(src[source + channel]);
            }
        }

        for index in 0..axis.line_len {
            let target = axis.at(line, index);
            for (channel, sum) in sums.iter().enumerate() {
                dst[target + channel] = ((*sum + half) / window) as u8;
            }

            // Сдвигаем окно на пиксель вперёд.
            let index = index as isize;
            let radius = radius as isize;
            let leaving = axis.at(line, clamp_index(index - radius, last));
            let entering = axis.at(line, clamp_index(index + radius + 1, last));
            for (channel, sum) in sums.iter_mut().enumerate() {
                *sum += u32::from(src[entering + channel]);
                *sum -= u32::from(src[leaving + channel]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Axis, BYTES_PER_PIXEL, apply, blur_axis, clamp_index};
    use crate::settings::BlurSettings;
    use plugin_interface::RgbaBuffer;

    fn blurred(pixels: &[u8], width: u32, height: u32, settings: BlurSettings) -> Vec<u8> {
        let mut pixels = pixels.to_vec();
        let mut image = RgbaBuffer::new(width, height, pixels.as_mut_slice()).unwrap();
        apply(&mut image, settings);
        pixels
    }

    /// Прямолинейное усреднение по окну — эталон для проверки скользящего окна.
    fn naive_axis(src: &[u8], axis: Axis, radius: usize) -> Vec<u8> {
        let window = (2 * radius + 1) as u32;
        let half = window / 2;
        let last = axis.line_len - 1;
        let mut dst = vec![0_u8; src.len()];

        for line in 0..axis.lines {
            for index in 0..axis.line_len {
                let mut sums = [0_u32; BYTES_PER_PIXEL];
                for offset in -(radius as isize)..=(radius as isize) {
                    let source = axis.at(line, clamp_index(index as isize + offset, last));
                    for (channel, sum) in sums.iter_mut().enumerate() {
                        *sum += u32::from(src[source + channel]);
                    }
                }

                let target = axis.at(line, index);
                for (channel, sum) in sums.iter().enumerate() {
                    dst[target + channel] = ((*sum + half) / window) as u8;
                }
            }
        }

        dst
    }

    /// Детерминированный «шум»: воспроизводимый и без внешних зависимостей.
    fn sample(width: usize, height: usize) -> Vec<u8> {
        (0..width * height * BYTES_PER_PIXEL)
            .map(|index| ((index * 37 + 11) % 256) as u8)
            .collect()
    }

    #[test]
    fn monotone_buffer_stays_the_same() {
        let pixels: Vec<u8> = [10_u8, 20, 30, 40].repeat(4 * 3);
        let settings = BlurSettings {
            radius: 2,
            iterations: 3,
        };

        assert_eq!(blurred(&pixels, 4, 3, settings), pixels);
    }

    #[test]
    fn single_bright_pixel_lights_up_neighbours() {
        // 3×3, яркий пиксель в центре, всё остальное — нули.
        let mut pixels = vec![0_u8; 3 * 3 * BYTES_PER_PIXEL];
        // Пиксель (1, 1) — пятый по счёту в буфере 3×3.
        let centre = 4 * BYTES_PER_PIXEL;
        pixels[centre..centre + BYTES_PER_PIXEL].copy_from_slice(&[255; BYTES_PER_PIXEL]);

        let result = blurred(
            &pixels,
            3,
            3,
            BlurSettings {
                radius: 1,
                iterations: 1,
            },
        );

        assert!(
            result.iter().all(|byte| *byte > 0),
            "после размытия все девять пикселей должны стать ненулевыми: {result:?}"
        );
        assert!(
            result[centre] < 255,
            "яркость центра должна размазаться по соседям"
        );
    }

    #[test]
    fn zero_radius_or_iterations_change_nothing() {
        let pixels = sample(4, 4);

        for settings in [
            BlurSettings {
                radius: 0,
                iterations: 3,
            },
            BlurSettings {
                radius: 3,
                iterations: 0,
            },
        ] {
            assert_eq!(blurred(&pixels, 4, 4, settings), pixels, "{settings}");
        }
    }

    #[test]
    fn horizontal_pass_matches_naive_reference() {
        let (width, height) = (7, 5);
        let src = sample(width, height);
        let axis = Axis::horizontal(width, height);

        for radius in 1..=4 {
            let mut dst = vec![0_u8; src.len()];
            blur_axis(&src, &mut dst, axis, radius);

            assert_eq!(dst, naive_axis(&src, axis, radius), "радиус {radius}");
        }
    }

    #[test]
    fn vertical_pass_matches_naive_reference() {
        let (width, height) = (5, 7);
        let src = sample(width, height);
        let axis = Axis::vertical(width, height);

        for radius in 1..=4 {
            let mut dst = vec![0_u8; src.len()];
            blur_axis(&src, &mut dst, axis, radius);

            assert_eq!(dst, naive_axis(&src, axis, radius), "радиус {radius}");
        }
    }

    #[test]
    fn radius_larger_than_image_flattens_it() {
        // Радиус заведомо больше картинки: окно накрывает её целиком. Идеально
        // однородной картинка при этом не станет — у края в окно чаще попадает
        // «продолженный» крайний пиксель, — но разброс значений обязан заметно
        // упасть, и выйти за границы буфера алгоритм не должен.
        let pixels = sample(3, 2);
        let result = blurred(
            &pixels,
            3,
            2,
            BlurSettings {
                radius: 500,
                iterations: 1,
            },
        );

        let spread = |data: &[u8]| {
            let max = data.iter().copied().max().unwrap_or(0);
            let min = data.iter().copied().min().unwrap_or(0);
            u32::from(max - min)
        };

        assert_eq!(result.len(), pixels.len());
        assert!(
            spread(&result) < spread(&pixels),
            "разброс не уменьшился: было {}, стало {}",
            spread(&pixels),
            spread(&result)
        );
    }

    #[test]
    fn single_pixel_image_survives_blur() {
        let pixels = vec![1, 2, 3, 4];
        let result = blurred(
            &pixels,
            1,
            1,
            BlurSettings {
                radius: 3,
                iterations: 2,
            },
        );

        assert_eq!(result, pixels);
    }
}
