//! Загрузка и сохранение изображений.

use std::fs;
use std::path::Path;

use image::{ImageFormat, RgbaImage};

use crate::ensure_file_exists;
use crate::error::{AppError, FileKind};

/// Загружает изображение и приводит его к RGBA8.
///
/// Формат `image::open` выбирает по расширению пути, так что на входе допустим
/// любой поддерживаемый крейтом формат, а не только PNG.
///
/// # Ошибки
///
/// [`AppError::FileNotFound`], если файла нет, и [`AppError::LoadImage`], если
/// его не удалось прочитать или декодировать.
pub fn load_rgba(path: &Path) -> Result<RgbaImage, AppError> {
    ensure_file_exists(path, FileKind::Input)?;

    let image = image::open(path).map_err(|source| AppError::LoadImage {
        path: path.to_path_buf(),
        source,
    })?;

    log::debug!("исходный формат: {:?}", image.color());

    // `to_rgba8` — единственное место, где приводится формат: дальше по коду
    // буфер всегда ровно 4 байта на пиксель.
    Ok(image.to_rgba8())
}

/// Сохраняет изображение в PNG.
///
/// Формат задаётся явно, а не выводится из расширения: по заданию результат
/// всегда PNG, как бы ни назвали выходной файл.
///
/// # Ошибки
///
/// [`AppError::CreateOutputDir`], если не удалось создать каталог назначения, и
/// [`AppError::SaveImage`], если не удалось записать файл.
pub fn save_png(path: &Path, image: &RgbaImage) -> Result<(), AppError> {
    // Пустой родитель означает «файл в текущем каталоге» — создавать нечего.
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(|source| AppError::CreateOutputDir {
            path: parent.to_path_buf(),
            source,
        })?;
    }

    image
        .save_with_format(path, ImageFormat::Png)
        .map_err(|source| AppError::SaveImage {
            path: path.to_path_buf(),
            source,
        })
}
