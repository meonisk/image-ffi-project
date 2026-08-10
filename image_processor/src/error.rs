//! Ошибки приложения.
//!
//! Все операции с файлами, изображениями и динамическими библиотеками
//! возвращают [`AppError`]. Сообщение верхнего уровня объясняет, что именно не
//! получилось и с каким файлом, а исходная ошибка сохраняется в `source`, чтобы
//! `main` мог напечатать всю цепочку причин.

use std::path::PathBuf;

/// Что за файл не удалось найти — подставляется в текст ошибки.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    /// Исходное изображение (`--input`).
    Input,
    /// Файл с параметрами обработки (`--params`).
    Params,
    /// Динамическая библиотека плагина.
    Plugin,
}

impl FileKind {
    /// Название в родительном падеже для подстановки в сообщение.
    const fn as_str(self) -> &'static str {
        match self {
            Self::Input => "входного изображения",
            Self::Params => "файла параметров",
            Self::Plugin => "библиотеки плагина",
        }
    }
}

impl std::fmt::Display for FileKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Ошибка выполнения приложения.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// Обязательный файл отсутствует или недоступен.
    #[error("не найден файл {kind}: {}", path.display())]
    FileNotFound { kind: FileKind, path: PathBuf },

    /// Не удалось прочитать файл параметров.
    #[error("не удалось прочитать файл параметров {}", path.display())]
    ReadParams {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// Файл параметров не является текстом в UTF-8.
    #[error("файл параметров {} не является текстом в UTF-8", path.display())]
    ParamsNotUtf8 {
        path: PathBuf,
        #[source]
        source: std::string::FromUtf8Error,
    },

    /// В строке параметров встретился нулевой байт, и её нельзя передать в
    /// C-строке.
    #[error("файл параметров {} содержит нулевой байт", path.display())]
    ParamsWithNul {
        path: PathBuf,
        #[source]
        source: std::ffi::NulError,
    },

    /// Изображение не удалось открыть или декодировать.
    #[error("не удалось загрузить изображение {}", path.display())]
    LoadImage {
        path: PathBuf,
        #[source]
        source: image::ImageError,
    },

    /// Результат не удалось сохранить.
    #[error("не удалось сохранить изображение {}", path.display())]
    SaveImage {
        path: PathBuf,
        #[source]
        source: image::ImageError,
    },

    /// Не удалось создать каталог для выходного файла.
    #[error("не удалось создать каталог {}", path.display())]
    CreateOutputDir {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// Вместо имени плагина передан путь.
    #[error(
        "имя плагина `{name}` содержит путь или расширение; \
         ожидается голое имя, например `mirror` — префикс и расширение \
         приложение подставит само"
    )]
    InvalidPluginName { name: String },

    /// Библиотеку не удалось загрузить.
    #[error("не удалось загрузить библиотеку плагина {}", path.display())]
    LoadLibrary {
        path: PathBuf,
        #[source]
        source: libloading::Error,
    },

    /// В библиотеке нет ожидаемой функции.
    #[error("в библиотеке {} нет функции `process_image`", path.display())]
    MissingSymbol {
        path: PathBuf,
        #[source]
        source: libloading::Error,
    },

    /// Размеры изображения не позволяют вычислить длину буфера.
    #[error("размеры изображения {width}x{height} не помещаются в адресное пространство")]
    ImageTooLarge { width: u32, height: u32 },

    /// Длина буфера не совпала с размерами изображения.
    ///
    /// Возможно только при ошибке в самом приложении; проверка стоит один `if`,
    /// зато плагин не получит буфер неверной длины.
    #[error("буфер изображения {actual} байт вместо ожидаемых {expected}")]
    UnexpectedBufferSize {
        /// Сколько байт требуется: `width * height * 4`.
        expected: usize,
        actual: usize,
    },
}
