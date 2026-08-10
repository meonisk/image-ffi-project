//! Общие утилиты интеграционных тестов.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use image::RgbaImage;
use image_processor::cli::Cli;

/// Временный каталог теста, удаляемый вместе со значением.
///
/// Внешних крейтов для этого не берём: нужен только уникальный путь и уборка
/// в `Drop`.
pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    /// Создаёт каталог с уникальным именем.
    pub fn new(label: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);

        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "image_processor_{}_{label}_{unique}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("не удалось создать временный каталог");

        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Путь к файлу внутри каталога — сам файл при этом не создаётся.
    pub fn file(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }

    /// Создаёт файл с заданным содержимым и возвращает путь к нему.
    pub fn write(&self, name: &str, contents: impl AsRef<[u8]>) -> PathBuf {
        let path = self.file(name);
        std::fs::write(&path, contents).expect("не удалось записать временный файл");
        path
    }

    /// Сохраняет изображение в PNG внутри каталога.
    pub fn write_png(&self, name: &str, image: &RgbaImage) -> PathBuf {
        let path = self.file(name);
        image.save(&path).expect("не удалось сохранить PNG");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        // Уборка по возможности: падать в `Drop` из-за занятого файла незачем.
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Каталог, куда Cargo складывает собранные `cdylib`.
///
/// Тестовый бинарник лежит в `target/<profile>/deps/`, значит плагины — на
/// уровень выше. Так тест не зависит от текущего рабочего каталога и от того,
/// какой профиль собирается.
pub fn plugin_dir() -> PathBuf {
    let exe = std::env::current_exe().expect("не удалось определить путь к тестовому бинарнику");
    exe.parent()
        .and_then(Path::parent)
        .expect("неожиданное расположение тестового бинарника")
        .to_path_buf()
}

pub fn plugin_available(name: &str) -> bool {
    plugin_dir()
        .join(plugin_interface::plugin_file_name(name))
        .is_file()
}

/// Сообщает о пропуске теста, если плагин не собран.
///
/// Такое бывает при запуске `cargo test -p image_processor` без сборки
/// workspace целиком; при `cargo test --workspace` плагины на месте.
///
/// В CI пропуск запрещён: там он остался бы незамеченным, и зелёный прогон
/// означал бы, что сквозные тесты просто не выполнялись.
pub fn skip_without_plugin(name: &str) -> bool {
    if plugin_available(name) {
        return false;
    }

    let reason = format!(
        "{} не найден в {}; соберите workspace целиком",
        plugin_interface::plugin_file_name(name),
        plugin_dir().display()
    );

    assert!(
        std::env::var_os("CI").is_none(),
        "в CI сквозные тесты не должны пропускаться: {reason}"
    );

    eprintln!("тест пропущен: {reason}");
    true
}

/// Собирает аргументы запуска для тестового сценария.
pub fn cli(input: PathBuf, output: PathBuf, plugin: &str, params: PathBuf) -> Cli {
    Cli {
        input,
        output,
        plugin: plugin.to_owned(),
        params,
        plugin_path: plugin_dir(),
    }
}

/// Изображение 2×2 с четырьмя различимыми пикселями.
pub fn sample_2x2() -> RgbaImage {
    RgbaImage::from_fn(2, 2, |x, y| {
        let base = (y * 2 + x) as u8 + 1;
        image::Rgba([base * 10, base * 10 + 1, base * 10 + 2, 255])
    })
}
