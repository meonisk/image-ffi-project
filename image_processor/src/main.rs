//! Точка входа CLI-приложения.

use std::error::Error;
use std::process::ExitCode;

use clap::Parser;

use image_processor::cli::Cli;
use image_processor::error::AppError;

fn main() -> ExitCode {
    // Уровень логов задаётся переменной RUST_LOG, по умолчанию — info.
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let cli = Cli::parse();

    match image_processor::run(&cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            report(&error);
            ExitCode::FAILURE
        }
    }
}

/// Печатает ошибку вместе со всей цепочкой причин.
///
/// Верхний уровень объясняет, что именно не получилось, а `source` — почему:
/// без цепочки «не удалось загрузить изображение data/input.png» не отличить
/// отсутствующий файл от битого PNG.
fn report(error: &AppError) {
    eprintln!("Ошибка: {error}");

    let mut source = error.source();
    while let Some(cause) = source {
        eprintln!("  причина: {cause}");
        source = cause.source();
    }
}
