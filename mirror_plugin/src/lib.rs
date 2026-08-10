//! Плагин `mirror`: зеркальный разворот изображения.
//!
//! Собирается как `cdylib` с именем библиотеки `mirror`, поэтому хост находит
//! его по `libmirror.so`, `libmirror.dylib` или `mirror.dll`.
//!
//! Параметры (файл `--params`):
//!
//! | Ключ         | Тип  | По умолчанию | Смысл                     |
//! |--------------|------|--------------|---------------------------|
//! | `horizontal` | bool | `false`      | отразить слева направо    |
//! | `vertical`   | bool | `false`      | отразить сверху вниз      |
//!
//! Пример: `horizontal=true,vertical=false`.

#![warn(clippy::undocumented_unsafe_blocks)]

mod mirror;
mod settings;

use std::ffi::c_char;

use plugin_interface::{ParamError, ProcessImageFn, run_process_image};

use crate::settings::MirrorSettings;

/// Имя плагина в диагностических сообщениях.
const PLUGIN_NAME: &str = "mirror";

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
            |image, params| -> Result<(), ParamError> {
                let settings = MirrorSettings::parse(params)?;
                eprintln!("[{PLUGIN_NAME}] параметры: {settings}");
                mirror::apply(image, settings);
                Ok(())
            },
        );
    }
}

/// Статическая сверка сигнатуры с контрактом хоста: если типы разойдутся,
/// проект не соберётся, а не упадёт при вызове через `libloading`.
const _: ProcessImageFn = process_image;
