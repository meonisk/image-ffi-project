//! Пути ошибок хоста: битые аргументы не должны приводить ни к панике, ни к
//! невнятному сообщению.

mod common;

use common::{TempDir, cli, sample_2x2};
use image_processor::error::{AppError, FileKind};

/// Файл параметров, который заведомо валиден для любого плагина.
const EMPTY_PARAMS: &str = "";

#[test]
fn missing_input_image_is_reported() {
    let dir = TempDir::new("missing_input");
    let params = dir.write("params.txt", EMPTY_PARAMS);

    let args = cli(
        dir.file("нет-такого.png"),
        dir.file("out.png"),
        "mirror",
        params,
    );
    let error = image_processor::run(&args).unwrap_err();

    assert!(
        matches!(
            error,
            AppError::FileNotFound {
                kind: FileKind::Input,
                ..
            }
        ),
        "неожиданная ошибка: {error}"
    );
}

#[test]
fn missing_params_file_is_reported() {
    let dir = TempDir::new("missing_params");
    let input = dir.write_png("in.png", &sample_2x2());

    let args = cli(
        input,
        dir.file("out.png"),
        "mirror",
        dir.file("нет-такого.txt"),
    );
    let error = image_processor::run(&args).unwrap_err();

    assert!(
        matches!(
            error,
            AppError::FileNotFound {
                kind: FileKind::Params,
                ..
            }
        ),
        "неожиданная ошибка: {error}"
    );
}

#[test]
fn missing_plugin_library_is_reported() {
    let dir = TempDir::new("missing_plugin");
    let input = dir.write_png("in.png", &sample_2x2());
    let params = dir.write("params.txt", EMPTY_PARAMS);

    let args = cli(input, dir.file("out.png"), "нет_такого_плагина", params);
    let error = image_processor::run(&args).unwrap_err();

    assert!(
        matches!(
            error,
            AppError::FileNotFound {
                kind: FileKind::Plugin,
                ..
            }
        ),
        "неожиданная ошибка: {error}"
    );
}

#[test]
fn broken_image_is_reported() {
    let dir = TempDir::new("broken_image");
    // Расширение обещает PNG, содержимое — нет.
    let input = dir.write("in.png", b"not a png at all");
    let params = dir.write("params.txt", EMPTY_PARAMS);

    let args = cli(input, dir.file("out.png"), "mirror", params);
    let error = image_processor::run(&args).unwrap_err();

    assert!(
        matches!(error, AppError::LoadImage { .. }),
        "неожиданная ошибка: {error}"
    );
}

#[test]
fn broken_image_without_extension_is_reported() {
    let dir = TempDir::new("broken_image_no_ext");
    // Расширения нет вовсе: формат определяется по содержимому, поэтому ошибка
    // должна прийти от декодера, а не от разбора имени файла.
    let input = dir.write("in", b"not an image at all");
    let params = dir.write("params.txt", EMPTY_PARAMS);

    let args = cli(input, dir.file("out.png"), "mirror", params);
    let error = image_processor::run(&args).unwrap_err();

    assert!(
        matches!(error, AppError::LoadImage { .. }),
        "неожиданная ошибка: {error}"
    );
}

#[test]
fn broken_plugin_library_is_reported() {
    let dir = TempDir::new("broken_library");
    let input = dir.write_png("in.png", &sample_2x2());
    let params = dir.write("params.txt", EMPTY_PARAMS);
    // Файл с правильным для этой ОС именем, но не библиотека: проверка `is_file`
    // его пропустит, споткнётся уже загрузчик.
    dir.write(
        &plugin_interface::plugin_file_name("mirror"),
        b"not a library",
    );

    let mut args = cli(input, dir.file("out.png"), "mirror", params);
    args.plugin_path = dir.path().to_path_buf();
    let error = image_processor::run(&args).unwrap_err();

    assert!(
        matches!(error, AppError::LoadLibrary { .. }),
        "неожиданная ошибка: {error}"
    );
}

#[test]
fn plugin_name_with_extension_is_rejected() {
    let dir = TempDir::new("plugin_name");
    let input = dir.write_png("in.png", &sample_2x2());
    let params = dir.write("params.txt", EMPTY_PARAMS);

    let args = cli(input, dir.file("out.png"), "libmirror.so", params);
    let error = image_processor::run(&args).unwrap_err();

    assert!(
        matches!(error, AppError::InvalidPluginName { .. }),
        "неожиданная ошибка: {error}"
    );
}

#[test]
fn params_with_nul_byte_are_rejected() {
    let dir = TempDir::new("params_nul");
    let params_path = dir.write("params.txt", b"horizontal=true\0vertical=false");

    let error = image_processor::read_params(&params_path).unwrap_err();

    assert!(
        matches!(error, AppError::ParamsWithNul { .. }),
        "неожиданная ошибка: {error}"
    );
}

#[test]
fn params_in_broken_encoding_are_rejected() {
    let dir = TempDir::new("params_encoding");
    // Та же строка в CP1251: валидный текст для Windows, но не UTF-8.
    let params_path = dir.write("params.txt", [0xE3, 0xEE, 0xF0, 0xE8, 0xE7]);

    let error = image_processor::read_params(&params_path).unwrap_err();

    assert!(
        matches!(error, AppError::ParamsNotUtf8 { .. }),
        "неожиданная ошибка: {error}"
    );
}

#[test]
fn byte_order_mark_is_stripped() {
    let dir = TempDir::new("params_bom");
    // Так файл сохраняет «Блокнот»: UTF-8 с BOM в начале.
    let mut contents = "\u{FEFF}".as_bytes().to_vec();
    contents.extend_from_slice(b"horizontal=true");
    let params_path = dir.write("params.txt", contents);

    let params = image_processor::read_params(&params_path).expect("файл должен читаться");

    assert_eq!(
        params.to_str().expect("параметры должны быть UTF-8"),
        "horizontal=true"
    );
}

#[test]
fn error_messages_name_the_problem_file() {
    let dir = TempDir::new("error_text");
    let missing = dir.file("нет-такого.png");
    let params = dir.write("params.txt", EMPTY_PARAMS);

    let args = cli(missing.clone(), dir.file("out.png"), "mirror", params);
    let message = image_processor::run(&args).unwrap_err().to_string();

    assert!(
        message.contains(&missing.display().to_string()),
        "в сообщении `{message}` нет пути к файлу"
    );
}
