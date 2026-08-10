//! Общий контракт между хостом `image_processor` и плагинами-`cdylib`.
//!
//! Крейт решает три задачи:
//!
//! 1. **Единственное описание сигнатуры.** Тип [`ProcessImageFn`] и имя символа
//!    [`PROCESS_IMAGE_SYMBOL`] объявлены здесь. Хост требует этот тип у
//!    `Library::get`, плагины статически сверяют с ним свою функцию, поэтому
//!    разойтись сигнатуры не могут.
//! 2. **Изоляция `unsafe`.** Весь код, который разыменовывает пришедшие из FFI
//!    указатели, собран в [`ffi::run_process_image`]. Логика плагинов работает
//!    с безопасным [`RgbaBuffer`] и обычным `&str`, без единого `unsafe`.
//! 3. **Общий разбор параметров.** [`params::Params`] — один парсер формата
//!    `ключ=значение` на оба плагина.
//!
//! Имя файла библиотеки для текущей ОС строит [`plugin_file_name`] — им
//! пользуется хост, чтобы по голому имени плагина получить `libmirror.so`,
//! `libmirror.dylib` или `mirror.dll`.

#![warn(clippy::undocumented_unsafe_blocks)]

pub mod buffer;
pub mod ffi;
pub mod params;

pub use buffer::{BYTES_PER_PIXEL, BufferError, RgbaBuffer, expected_len};
pub use ffi::{PROCESS_IMAGE_SYMBOL, ProcessImageFn, run_process_image};
pub use params::{ParamError, Params};

/// Имя файла динамической библиотеки для плагина `name` по правилам текущей ОС.
///
/// Хост получает от пользователя голое имя (`mirror`) и сам достраивает
/// платформенные префикс и расширение — те же, что подставляет Cargo при сборке
/// `cdylib`:
///
/// | ОС      | Шаблон             | Пример для `mirror` |
/// |---------|--------------------|---------------------|
/// | Linux   | `lib{name}.so`     | `libmirror.so`      |
/// | macOS   | `lib{name}.dylib`  | `libmirror.dylib`   |
/// | Windows | `{name}.dll`       | `mirror.dll`        |
///
/// ```
/// # use plugin_interface::plugin_file_name;
/// let file = plugin_file_name("mirror");
/// assert!(file.contains("mirror"));
/// assert!(file.ends_with(std::env::consts::DLL_SUFFIX));
/// ```
#[must_use]
pub fn plugin_file_name(name: &str) -> String {
    format!(
        "{prefix}{name}{suffix}",
        prefix = std::env::consts::DLL_PREFIX,
        suffix = std::env::consts::DLL_SUFFIX,
    )
}

#[cfg(test)]
mod tests {
    use super::plugin_file_name;

    #[test]
    fn file_name_follows_os_rules() {
        let expected = format!(
            "{}mirror{}",
            std::env::consts::DLL_PREFIX,
            std::env::consts::DLL_SUFFIX
        );
        assert_eq!(plugin_file_name("mirror"), expected);
    }

    #[test]
    fn file_name_matches_platform_pattern() {
        let file = plugin_file_name("blur");
        if cfg!(target_os = "windows") {
            assert_eq!(file, "blur.dll");
        } else if cfg!(target_os = "macos") {
            assert_eq!(file, "libblur.dylib");
        } else {
            assert_eq!(file, "libblur.so");
        }
    }
}
