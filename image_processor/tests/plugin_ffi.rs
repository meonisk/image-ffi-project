//! Сквозные тесты: реальная динамическая библиотека, реальный вызов через FFI.
//!
//! Тесты требуют собранных плагинов, поэтому при запуске без них (например
//! `cargo test -p image_processor`) они сообщают о пропуске и завершаются. При
//! `cargo test --workspace` плагины собираются вместе с остальным проектом.

mod common;

use common::{TempDir, cli, sample_2x2, skip_without_plugin};
use image::RgbaImage;

/// Прогоняет изображение через плагин и возвращает результат.
fn run_plugin(label: &str, plugin: &str, params: &str, image: &RgbaImage) -> RgbaImage {
    let dir = TempDir::new(label);
    let input = dir.write_png("in.png", image);
    let params = dir.write("params.txt", params);
    let output = dir.file("out.png");

    let args = cli(input, output.clone(), plugin, params);
    image_processor::run(&args).expect("обработка завершилась ошибкой");

    image::open(&output)
        .expect("результат не открывается")
        .to_rgba8()
}

#[test]
fn mirror_flips_image_both_ways() {
    if skip_without_plugin("mirror") {
        return;
    }

    let source = sample_2x2();
    let result = run_plugin(
        "mirror_both",
        "mirror",
        "horizontal=true,vertical=true",
        &source,
    );

    // Разворот на 180°: пиксель (x, y) переезжает в (1 - x, 1 - y).
    for y in 0..2 {
        for x in 0..2 {
            assert_eq!(
                result.get_pixel(x, y),
                source.get_pixel(1 - x, 1 - y),
                "пиксель ({x}, {y})"
            );
        }
    }
}

#[test]
fn mirror_with_defaults_copies_image() {
    if skip_without_plugin("mirror") {
        return;
    }

    let source = sample_2x2();
    let result = run_plugin("mirror_noop", "mirror", "", &source);

    assert_eq!(result.as_raw(), source.as_raw());
}

#[test]
fn blur_spreads_bright_pixel() {
    if skip_without_plugin("blur") {
        return;
    }

    // 3×3: яркий центр на чёрном фоне.
    let mut source = RgbaImage::from_pixel(3, 3, image::Rgba([0, 0, 0, 255]));
    source.put_pixel(1, 1, image::Rgba([255, 255, 255, 255]));

    let result = run_plugin("blur_center", "blur", "radius=1,iterations=1", &source);

    for y in 0..3 {
        for x in 0..3 {
            let pixel = result.get_pixel(x, y);
            assert!(
                pixel.0[..3].iter().any(|channel| *channel > 0),
                "пиксель ({x}, {y}) остался чёрным: {pixel:?}"
            );
        }
    }
    assert!(
        result.get_pixel(1, 1).0[0] < 255,
        "яркость центра должна была размазаться"
    );
}

#[test]
fn blur_keeps_monotone_image() {
    if skip_without_plugin("blur") {
        return;
    }

    let source = RgbaImage::from_pixel(4, 3, image::Rgba([10, 20, 30, 255]));
    let result = run_plugin("blur_monotone", "blur", "radius=2,iterations=3", &source);

    assert_eq!(result.as_raw(), source.as_raw());
}

#[test]
fn invalid_params_leave_image_untouched() {
    if skip_without_plugin("blur") {
        return;
    }

    // Плагин не может сообщить об ошибке через `void process_image`, поэтому он
    // пишет её в stderr и не трогает буфер. Хост при этом отрабатывает штатно и
    // сохраняет изображение как есть.
    let source = sample_2x2();
    let result = run_plugin("blur_bad_params", "blur", "radius=не-число", &source);

    assert_eq!(result.as_raw(), source.as_raw());
}

#[test]
fn unknown_params_key_leaves_image_untouched() {
    if skip_without_plugin("mirror") {
        return;
    }

    let source = sample_2x2();
    let result = run_plugin("mirror_unknown_key", "mirror", "horisontal=true", &source);

    assert_eq!(
        result.as_raw(),
        source.as_raw(),
        "опечатка в ключе не должна приводить к частичной обработке"
    );
}

#[test]
fn output_is_png_regardless_of_extension() {
    if skip_without_plugin("mirror") {
        return;
    }

    let dir = TempDir::new("output_format");
    let input = dir.write_png("in.png", &sample_2x2());
    let params = dir.write("params.txt", "horizontal=true");
    let output = dir.file("result.dat");

    let args = cli(input, output.clone(), "mirror", params);
    image_processor::run(&args).expect("обработка завершилась ошибкой");

    let format = image::ImageReader::open(&output)
        .expect("результат не открывается")
        .with_guessed_format()
        .expect("формат не определяется")
        .format();

    assert_eq!(format, Some(image::ImageFormat::Png));
}

#[test]
fn input_format_is_detected_by_content() {
    if skip_without_plugin("mirror") {
        return;
    }

    let dir = TempDir::new("input_by_content");
    let source = sample_2x2();
    // Расширение не соответствует содержимому: PNG лежит под именем `in.dat`.
    // Формат берётся из содержимого, поэтому вход должен прочитаться как обычно.
    let png = dir.write_png("in.png", &source);
    let disguised = dir.file("in.dat");
    std::fs::copy(&png, &disguised).expect("не удалось скопировать вход");

    let params = dir.write("params.txt", "horizontal=true");
    let output = dir.file("out.png");

    let args = cli(disguised, output.clone(), "mirror", params);
    image_processor::run(&args).expect("обработка завершилась ошибкой");

    let result = image::open(&output)
        .expect("результат не открывается")
        .to_rgba8();

    for y in 0..2 {
        for x in 0..2 {
            assert_eq!(
                result.get_pixel(x, y),
                source.get_pixel(1 - x, y),
                "пиксель ({x}, {y})"
            );
        }
    }
}

#[test]
fn output_directory_is_created() {
    if skip_without_plugin("mirror") {
        return;
    }

    let dir = TempDir::new("output_dir");
    let input = dir.write_png("in.png", &sample_2x2());
    let params = dir.write("params.txt", "");
    let output = dir.path().join("nested").join("out.png");

    let args = cli(input, output.clone(), "mirror", params);
    image_processor::run(&args).expect("обработка завершилась ошибкой");

    assert!(output.is_file(), "файл {} не создан", output.display());
}
