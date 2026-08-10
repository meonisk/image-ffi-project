//! Динамическая загрузка плагина и вызов его функции `process_image`.
//!
//! Здесь сосредоточен весь `unsafe` хоста: четыре блока — открытие библиотеки,
//! получение символа при загрузке (проверка контракта), получение символа перед
//! вызовом и сам вызов. Наружу модуль отдаёт безопасный API:
//! [`Plugin::load`] и [`Plugin::process`] принимают и возвращают обычные
//! значения и `Result`.

use std::ffi::CStr;
use std::path::{Path, PathBuf};

use image::RgbaImage;
use libloading::{Library, Symbol};
use plugin_interface::{PROCESS_IMAGE_SYMBOL, ProcessImageFn, expected_len, plugin_file_name};

use crate::error::{AppError, FileKind};

/// Загруженная библиотека плагина.
///
/// `Library` хранится в структуре и выгружается в её `Drop`, а `Symbol` и вызов
/// функции существуют только внутри методов `&self` — поэтому пережить саму
/// библиотеку они не могут.
#[derive(Debug)]
pub struct Plugin {
    library: Library,
    path: PathBuf,
}

impl Plugin {
    /// Находит библиотеку плагина `name` в каталоге `directory` и загружает её.
    ///
    /// Имя файла строится по правилам ОС: `libmirror.so`, `libmirror.dylib` или
    /// `mirror.dll`. Наличие символа `process_image` проверяется сразу при
    /// загрузке, чтобы не декодировать изображение впустую.
    ///
    /// # Ошибки
    ///
    /// [`AppError::InvalidPluginName`], если вместо имени передан путь;
    /// [`AppError::FileNotFound`], если файла библиотеки нет;
    /// [`AppError::LoadLibrary`] и [`AppError::MissingSymbol`] при проблемах с
    /// самой библиотекой.
    pub fn load(directory: &Path, name: &str) -> Result<Self, AppError> {
        validate_name(name)?;

        let path = directory.join(plugin_file_name(name));
        if !path.is_file() {
            return Err(AppError::FileNotFound {
                kind: FileKind::Plugin,
                path,
            });
        }

        // SAFETY: `Library::new` небезопасна принципиально — при загрузке
        // выполняются инициализаторы библиотеки, и хост не может проверить, что
        // они делают. Путь построен нами из каталога и имени плагина, а сам
        // файл — собранный из этого же workspace `cdylib`.
        let library = unsafe { Library::new(&path) }.map_err(|source| AppError::LoadLibrary {
            path: path.clone(),
            source,
        })?;

        // Проверяем контракт сразу: символ есть и его тип совпадает с
        // `ProcessImageFn`. Сам символ не сохраняем — он нужен только как
        // признак того, что библиотека подходит, и живёт до конца выражения.
        // SAFETY: тип символа совпадает с сигнатурой, объявленной в
        // `plugin_interface` и проверенной в самих плагинах строкой
        // `const _: ProcessImageFn = process_image;`.
        unsafe { library.get::<ProcessImageFn>(PROCESS_IMAGE_SYMBOL) }.map_err(|source| {
            AppError::MissingSymbol {
                path: path.clone(),
                source,
            }
        })?;

        Ok(Self { library, path })
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Передаёт изображение плагину и возвращает результат.
    ///
    /// Буфер пикселей и строка параметров остаются во владении хоста: плагин
    /// только пишет в переданную ему память и ничего не освобождает.
    ///
    /// # Ошибки
    ///
    /// [`AppError::ImageTooLarge`] или [`AppError::UnexpectedBufferSize`], если
    /// размеры и длина буфера не согласуются, и [`AppError::MissingSymbol`],
    /// если символ вдруг не удалось получить.
    pub fn process(&self, image: RgbaImage, params: &CStr) -> Result<RgbaImage, AppError> {
        let (width, height) = image.dimensions();
        let expected =
            expected_len(width, height).ok_or(AppError::ImageTooLarge { width, height })?;

        // С этого момента и до сборки результата пикселями владеет хост.
        let mut pixels = image.into_raw();
        let actual = pixels.len();
        if actual != expected {
            return Err(AppError::UnexpectedBufferSize { expected, actual });
        }

        // SAFETY: тип символа совпадает с контрактом `plugin_interface`, а
        // `self.library` живёт дольше, чем `process`: символ заимствует `&self`.
        let process: Symbol<'_, ProcessImageFn> = unsafe { self.library.get(PROCESS_IMAGE_SYMBOL) }
            .map_err(|source| AppError::MissingSymbol {
                path: self.path.clone(),
                source,
            })?;

        log::debug!(
            "вызов process_image: {width}x{height}, {expected} байт, {} байт параметров",
            params.to_bytes().len()
        );

        // SAFETY: `pixels` — живой буфер ровно из width * height * 4 байт, и на
        // время вызова других ссылок на него нет; `params` — валидная C-строка,
        // которой владеет вызывающий и которая жива до возврата из плагина;
        // библиотека не выгружена, потому что `Symbol` заимствует `self`.
        // Плагин пишет только в переданный буфер и ничего не освобождает.
        unsafe { process(width, height, pixels.as_mut_ptr(), params.as_ptr()) };

        // Оба ресурса — буфер и строка параметров — освобождаются обычным
        // порядком: `pixels` уходит в изображение, `CString` живёт у
        // вызывающего.
        RgbaImage::from_raw(width, height, pixels)
            .ok_or(AppError::UnexpectedBufferSize { expected, actual })
    }
}

/// Проверяет, что передано голое имя плагина, а не путь к файлу.
///
/// Иначе пользователь, передавший `target/debug/libmirror.so`, получил бы
/// невнятное «файл не найден» с двойным префиксом внутри пути.
fn validate_name(name: &str) -> Result<(), AppError> {
    let is_bare_name = !name.is_empty() && !name.contains(['/', '\\', '.']);

    if is_bare_name {
        Ok(())
    } else {
        Err(AppError::InvalidPluginName {
            name: name.to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Plugin, validate_name};
    use crate::error::{AppError, FileKind};
    use std::path::Path;

    #[test]
    fn bare_names_are_accepted() {
        for name in ["mirror", "blur", "my_plugin", "plugin2"] {
            assert!(validate_name(name).is_ok(), "имя {name} отклонено");
        }
    }

    #[test]
    fn paths_and_file_names_are_rejected() {
        for name in [
            "",
            "libmirror.so",
            "mirror.dll",
            "target/debug/mirror",
            "..\\mirror",
        ] {
            assert!(
                matches!(validate_name(name), Err(AppError::InvalidPluginName { .. })),
                "имя {name} принято"
            );
        }
    }

    #[test]
    fn missing_library_reports_expected_path() {
        let directory = Path::new("нет-такого-каталога");
        let error = Plugin::load(directory, "mirror").unwrap_err();

        match error {
            AppError::FileNotFound {
                kind: FileKind::Plugin,
                path,
            } => {
                assert!(path.starts_with(directory));
                assert!(
                    path.to_string_lossy().contains("mirror"),
                    "в пути {} нет имени плагина",
                    path.display()
                );
            }
            other => panic!("неожиданная ошибка: {other}"),
        }
    }
}
