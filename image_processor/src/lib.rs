//! Хост системы плагинов: загружает изображение, отдаёт его плагину и
//! сохраняет результат.
//!
//! Логика вынесена в библиотеку, чтобы её можно было вызвать из тестов так же,
//! как из `main`: сценарий целиком — это [`run`].
//!
//! ```text
//! --input ──▶ image_io::load_rgba ──▶ RgbaImage ─┐
//! --params ─▶ read_params ─────────▶ CString ────┼─▶ Plugin::process ─▶ image_io::save_png ─▶ --output
//! --plugin ─▶ Plugin::load ────────▶ Library ────┘
//! ```

#![warn(clippy::undocumented_unsafe_blocks)]

pub mod cli;
pub mod error;
pub mod image_io;
pub mod plugin_loader;

use std::ffi::CString;
use std::fs;
use std::path::Path;

use crate::cli::Cli;
use crate::error::{AppError, FileKind};
use crate::plugin_loader::Plugin;

/// Выполняет сценарий целиком.
///
/// Порядок шагов выбран так, чтобы ошибки в аргументах пользователя всплывали
/// раньше загрузки чужого кода в адресное пространство процесса.
///
/// # Ошибки
///
/// Любая [`AppError`] с первого неудавшегося шага.
pub fn run(cli: &Cli) -> Result<(), AppError> {
    let params = read_params(&cli.params)?;

    let image = image_io::load_rgba(&cli.input)?;
    log::info!(
        "изображение {} загружено: {}x{}",
        cli.input.display(),
        image.width(),
        image.height()
    );

    let plugin = Plugin::load(&cli.plugin_path, &cli.plugin)?;
    log::info!(
        "плагин `{}` загружен: {}",
        cli.plugin,
        plugin.path().display()
    );

    // `params` — владеющая CString, живая до конца функции, то есть заведомо
    // переживающая вызов плагина.
    let processed = plugin.process(image, &params)?;

    image_io::save_png(&cli.output, &processed)?;
    log::info!("результат сохранён в {}", cli.output.display());

    Ok(())
}

/// Читает файл параметров и готовит его к передаче через FFI.
///
/// Содержимое передаётся плагину как есть: формат разбирает сам плагин.
///
/// # Ошибки
///
/// [`AppError::FileNotFound`], [`AppError::ReadParams`],
/// [`AppError::ParamsNotUtf8`] или [`AppError::ParamsWithNul`] — последняя,
/// если в тексте встретился нулевой байт: такую строку нельзя представить
/// C-строкой.
pub fn read_params(path: &Path) -> Result<CString, AppError> {
    ensure_file_exists(path, FileKind::Params)?;

    let bytes = fs::read(path).map_err(|source| AppError::ReadParams {
        path: path.to_path_buf(),
        source,
    })?;

    let mut text = String::from_utf8(bytes).map_err(|source| AppError::ParamsNotUtf8 {
        path: path.to_path_buf(),
        source,
    })?;

    // Блокнот и PowerShell на Windows сохраняют текст с BOM. Для плагина это
    // обычные байты в начале строки, и первый ключ превратился бы в
    // `\u{FEFF}radius` — то есть в неизвестный.
    if let Some(stripped) = text.strip_prefix('\u{FEFF}') {
        log::debug!("в начале {} обнаружен BOM, он отброшен", path.display());
        text = stripped.to_owned();
    }

    log::debug!("параметры из {}: {}", path.display(), text.trim());

    CString::new(text).map_err(|source| AppError::ParamsWithNul {
        path: path.to_path_buf(),
        source,
    })
}

/// Проверяет, что путь существует и указывает на файл.
///
/// # Ошибки
///
/// [`AppError::FileNotFound`] с указанием роли файла.
pub(crate) fn ensure_file_exists(path: &Path, kind: FileKind) -> Result<(), AppError> {
    if path.is_file() {
        Ok(())
    } else {
        Err(AppError::FileNotFound {
            kind,
            path: path.to_path_buf(),
        })
    }
}
