//! FFI-контракт плагина: сигнатура `process_image`, имя символа и безопасная
//! обёртка, внутри которой сосредоточен весь `unsafe` плагинов.

use std::ffi::{CStr, c_char};
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;
use std::str::Utf8Error;

use crate::buffer::{RgbaBuffer, expected_len};

/// Сигнатура функции, которую экспортирует каждый плагин.
///
/// На стороне C это `void process_image(uint32_t, uint32_t, uint8_t*, const char*)`.
/// Хост требует ровно этот тип у `Library::get`, а плагины проверяют себя
/// строкой `const _: ProcessImageFn = process_image;` — если сигнатура
/// разъедется, проект не соберётся.
pub type ProcessImageFn = unsafe extern "C" fn(u32, u32, *mut u8, *const c_char);

/// Имя символа с завершающим нулём — в таком виде его ждёт `Library::get`.
///
/// На macOS компоновщик добавляет к символам подчёркивание, но `dlsym` (а
/// значит, и `libloading`) ожидает имя без него, поэтому имя одинаково на всех
/// платформах.
pub const PROCESS_IMAGE_SYMBOL: &[u8] = b"process_image\0";

/// Выполняет тело плагина, изолируя все FFI-опасности.
///
/// Обёртка делает то, что иначе повторялось бы в каждом плагине:
///
/// * ловит панику через `catch_unwind`, чтобы раскрутка стека не пересекла
///   FFI-границу (это UB) — перехват на стороне хоста уже не помог бы;
/// * проверяет указатели на null и согласованность размеров с длиной буфера;
/// * превращает `*const c_char` в `&str`, а `*mut u8` — в безопасный
///   [`RgbaBuffer`];
/// * работает на копии буфера и переносит её в память хоста только при успехе,
///   поэтому при панике или ошибке разбора параметров изображение остаётся
///   ровно таким, каким его передал хост.
///
/// Диагностика идёт в `stderr`: у динамической библиотеки свой экземпляр
/// статики крейта `log`, глобальный логгер хоста ей недоступен, а добавлять в
/// C-ABI колбэк логирования ради двух плагинов избыточно.
///
/// # Safety
///
/// Вызывающий (то есть хост через `process_image`) гарантирует:
///
/// * `rgba_data` либо null, либо валидный указатель на `width * height * 4`
///   инициализированных байт, доступных на чтение и запись;
/// * на время вызова нет других обращений к этой памяти;
/// * `params` либо null, либо валидная C-строка с завершающим нулём;
/// * оба указателя остаются валидными до возврата из функции.
pub unsafe fn run_process_image<F, E>(
    plugin: &str,
    width: u32,
    height: u32,
    rgba_data: *mut u8,
    params: *const c_char,
    body: F,
) where
    F: FnOnce(&mut RgbaBuffer<'_>, &str) -> Result<(), E>,
    E: fmt::Display,
{
    // `AssertUnwindSafe` здесь корректен: внутри замыкания меняется только
    // локальная копия буфера, а память хоста обновляется одним
    // `copy_from_slice` после успешного возврата из тела плагина. Наполовину
    // изменённого состояния паника оставить не может.
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: инварианты вызова целиком переданы вызывающим (см. # Safety)
        // и здесь не ослабляются.
        unsafe { process(plugin, width, height, rgba_data, params, body) };
    }));

    if outcome.is_err() {
        eprintln!(
            "[{plugin}] паника перехвачена на границе FFI, \
             изображение оставлено без изменений"
        );
    }
}

/// Тело [`run_process_image`] без перехвата паники.
///
/// # Safety
///
/// Те же требования к `rgba_data` и `params`, что и у [`run_process_image`].
unsafe fn process<F, E>(
    plugin: &str,
    width: u32,
    height: u32,
    rgba_data: *mut u8,
    params: *const c_char,
    body: F,
) where
    F: FnOnce(&mut RgbaBuffer<'_>, &str) -> Result<(), E>,
    E: fmt::Display,
{
    let Some(len) = expected_len(width, height) else {
        eprintln!("[{plugin}] размеры {width}x{height} не помещаются в адресное пространство");
        return;
    };
    if len == 0 {
        // Пустое изображение: обрабатывать нечего, а `from_raw_parts_mut`
        // требует ненулевой выровненный указатель даже для нулевой длины.
        return;
    }
    if rgba_data.is_null() {
        eprintln!("[{plugin}] хост передал нулевой указатель на пиксели");
        return;
    }

    // SAFETY: длина совпадает с width * height * 4, указатель ненулевой и по
    // контракту вызова валиден на всё время работы функции; других ссылок на
    // эту память в это время нет.
    let host_pixels = unsafe { slice::from_raw_parts_mut(rgba_data, len) };

    // SAFETY: по контракту вызова `params` — null либо валидная C-строка,
    // живая до возврата из функции. Полученный `&str` не покидает эту функцию.
    let params = match unsafe { params_str(params) } {
        Ok(params) => params,
        Err(error) => {
            eprintln!("[{plugin}] строка параметров не является UTF-8: {error}");
            return;
        }
    };

    // Плагин работает на копии: буфер хоста обновляется только при успехе.
    let mut scratch = host_pixels.to_vec();
    let mut image = match RgbaBuffer::new(width, height, scratch.as_mut_slice()) {
        Ok(image) => image,
        Err(error) => {
            eprintln!("[{plugin}] {error}");
            return;
        }
    };

    match body(&mut image, params) {
        Ok(()) => host_pixels.copy_from_slice(&scratch),
        Err(error) => {
            eprintln!("[{plugin}] {error}; изображение оставлено без изменений");
        }
    }
}

/// Превращает C-строку в `&str`, считая null пустой строкой.
///
/// Пустая строка — валидный ввод: плагин просто применит значения по
/// умолчанию.
///
/// # Safety
///
/// `ptr` — либо null, либо валидная C-строка с завершающим нулём, живая всё
/// время использования результата. Время жизни у результата взято из воздуха:
/// компилятор связь с указателем не проверит, следить за ней должен
/// вызывающий.
unsafe fn params_str<'a>(ptr: *const c_char) -> Result<&'a str, Utf8Error> {
    if ptr.is_null() {
        return Ok("");
    }

    // SAFETY: указатель ненулевой и по контракту указывает на C-строку,
    // валидную на время вызова.
    let raw = unsafe { CStr::from_ptr(ptr) };
    raw.to_str()
}

#[cfg(test)]
mod tests {
    use super::{PROCESS_IMAGE_SYMBOL, ProcessImageFn, run_process_image};
    use crate::buffer::RgbaBuffer;
    use std::ffi::{CString, c_char};
    use std::ptr;

    /// Ошибка-заглушка для тестового тела плагина.
    #[derive(Debug, thiserror::Error)]
    #[error("тестовая ошибка")]
    struct TestError;

    /// Тестовый плагин: заливает изображение и попутно проверяет сигнатуру.
    unsafe extern "C" fn fill_with_ff(
        width: u32,
        height: u32,
        rgba_data: *mut u8,
        params: *const c_char,
    ) {
        // SAFETY: тесты передают сюда либо корректный буфер нужной длины,
        // либо намеренно невалидные значения (null, неверные размеры) —
        // обёртка обязана обработать их без UB.
        unsafe {
            run_process_image(
                "test",
                width,
                height,
                rgba_data,
                params,
                |image, params| -> Result<(), TestError> {
                    if params == "fail" {
                        return Err(TestError);
                    }
                    if params == "panic" {
                        panic!("плагин упал");
                    }
                    image.pixels_mut().fill(0xFF);
                    Ok(())
                },
            );
        }
    }

    const _: ProcessImageFn = fill_with_ff;

    fn call_plugin(pixels: &mut [u8], width: u32, height: u32, params: &str) {
        let params = CString::new(params).unwrap();
        // SAFETY: буфер живёт дольше вызова, его длина соответствует размерам,
        // CString не уничтожается до возврата.
        unsafe { fill_with_ff(width, height, pixels.as_mut_ptr(), params.as_ptr()) };
        drop(params);
    }

    #[test]
    fn symbol_name_is_nul_terminated() {
        assert_eq!(PROCESS_IMAGE_SYMBOL, b"process_image\0");
    }

    #[test]
    fn body_sees_buffer_and_result_reaches_host() {
        let mut pixels = vec![0_u8; 2 * 2 * 4];
        call_plugin(&mut pixels, 2, 2, "");
        assert!(pixels.iter().all(|byte| *byte == 0xFF));
    }

    #[test]
    fn error_from_body_leaves_buffer_untouched() {
        let mut pixels = vec![7_u8; 2 * 2 * 4];
        call_plugin(&mut pixels, 2, 2, "fail");
        assert!(pixels.iter().all(|byte| *byte == 7));
    }

    #[test]
    fn panic_is_caught_and_buffer_untouched() {
        let mut pixels = vec![7_u8; 2 * 2 * 4];
        call_plugin(&mut pixels, 2, 2, "panic");
        assert!(pixels.iter().all(|byte| *byte == 7));
    }

    #[test]
    fn null_pixels_pointer_is_survivable() {
        let params = CString::new("").unwrap();
        // SAFETY: обёртка обязана распознать нулевой указатель и выйти.
        unsafe { fill_with_ff(2, 2, ptr::null_mut(), params.as_ptr()) };
    }

    #[test]
    fn null_params_pointer_means_empty_string() {
        let mut pixels = vec![0_u8; 4];
        // SAFETY: буфер валиден, вместо строки параметров передан null.
        unsafe { fill_with_ff(1, 1, pixels.as_mut_ptr(), ptr::null()) };
        assert_eq!(pixels, vec![0xFF; 4]);
    }

    #[test]
    fn zero_sized_image_is_noop() {
        let mut pixels: Vec<u8> = Vec::new();
        call_plugin(&mut pixels, 0, 0, "");
        assert!(pixels.is_empty());
    }

    #[test]
    fn oversized_dimensions_are_rejected() {
        // Переполнение width * height * 4 обёртка обязана поймать до того, как
        // построит срез: иначе длина «завернулась» бы и плагин полез в чужую
        // память.
        let mut pixels = vec![7_u8; 4];
        call_plugin(&mut pixels, u32::MAX, u32::MAX, "");
        assert!(pixels.iter().all(|byte| *byte == 7));
    }

    #[test]
    fn body_cannot_write_outside_reported_size() {
        let mut pixels = vec![0_u8; 4];
        let mut image = RgbaBuffer::new(1, 1, pixels.as_mut_slice()).unwrap();
        assert!(!image.set_pixel(1, 0, [1, 1, 1, 1]));
    }
}
