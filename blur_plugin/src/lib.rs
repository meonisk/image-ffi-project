//! Плагин `blur`: размытие изображения методом box blur.
//!
//! Собирается как `cdylib` с именем библиотеки `blur`, поэтому хост находит его
//! по `libblur.so`, `libblur.dylib` или `blur.dll`.
//!
//! Параметры (файл `--params`):
//!
//! | Ключ         | Тип | По умолчанию | Смысл                              |
//! |--------------|-----|--------------|------------------------------------|
//! | `radius`     | u32 | `1`          | сторона окна равна `2 * radius + 1`|
//! | `iterations` | u32 | `1`          | сколько раз применить усреднение   |
//!
//! Пример: `radius=4,iterations=3`.

#![warn(clippy::undocumented_unsafe_blocks)]

mod blur;
mod settings;

use std::ffi::c_char;

use plugin_interface::{ProcessImageFn, run_process_image};

use crate::settings::{BlurSettings, SettingsError};

/// Имя плагина в диагностических сообщениях.
const PLUGIN_NAME: &str = "blur";

/// Точка входа плагина, вызываемая хостом через FFI.
///
/// Вся работа с сырыми указателями, перехват паники и разбор строки параметров
/// вынесены в [`run_process_image`]; здесь остаётся только логика плагина.
///
/// # Safety
///
/// Вызывающий гарантирует, что `rgba_data` указывает на `width * height * 4`
/// доступных на чтение и запись байт, `params` — валидная C-строка (или null),
/// и оба указателя живы до возврата из функции.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn process_image(
    width: u32,
    height: u32,
    rgba_data: *mut u8,
    params: *const c_char,
) {
    // SAFETY: инварианты, объявленные в `# Safety` этой функции, дословно
    // совпадают с требованиями `run_process_image` и передаются ей без
    // изменений.
    unsafe {
        run_process_image(
            PLUGIN_NAME,
            width,
            height,
            rgba_data,
            params,
            |image, params| -> Result<(), SettingsError> {
                let settings = BlurSettings::parse(params)?;
                eprintln!("[{PLUGIN_NAME}] параметры: {settings}");
                blur::apply(image, settings);
                Ok(())
            },
        );
    }
}

/// Статическая сверка сигнатуры с контрактом хоста: если типы разойдутся,
/// проект не соберётся, а не упадёт при вызове через `libloading`.
const _: ProcessImageFn = process_image;
