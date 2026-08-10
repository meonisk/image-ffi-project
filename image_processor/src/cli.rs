//! Аргументы командной строки.

use std::path::PathBuf;

use clap::Parser;

/// Каталог с плагинами по умолчанию — туда Cargo кладёт `cdylib` при отладочной
/// сборке из корня workspace.
///
/// Для `--release` или при заданной переменной `CARGO_TARGET_DIR` каталог
/// другой, и его нужно указать через `--plugin-path`.
pub const DEFAULT_PLUGIN_DIR: &str = "target/debug";

/// Загружает изображение, применяет к нему плагин и сохраняет результат в PNG.
#[derive(Debug, Parser)]
#[command(
    name = "image_processor",
    version,
    about,
    // Без аргументов показываем справку целиком, а не одну строку про
    // недостающие параметры.
    arg_required_else_help = true
)]
pub struct Cli {
    /// Путь к исходному изображению
    #[arg(short, long, value_name = "FILE")]
    pub input: PathBuf,

    /// Путь, по которому будет сохранён результат (всегда PNG)
    #[arg(short, long, value_name = "FILE")]
    pub output: PathBuf,

    /// Имя плагина без префикса и расширения, например `mirror`
    #[arg(short, long, value_name = "NAME")]
    pub plugin: String,

    /// Путь к текстовому файлу с параметрами обработки
    #[arg(long, value_name = "FILE")]
    pub params: PathBuf,

    /// Каталог, в котором лежит библиотека плагина
    #[arg(long, value_name = "DIR", default_value = DEFAULT_PLUGIN_DIR)]
    pub plugin_path: PathBuf,
}

#[cfg(test)]
mod tests {
    use super::{Cli, DEFAULT_PLUGIN_DIR};
    use clap::{CommandFactory, Parser};
    use std::path::Path;

    #[test]
    fn definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn parses_all_arguments() {
        let cli = Cli::try_parse_from([
            "image_processor",
            "--input",
            "in.png",
            "--output",
            "out.png",
            "--plugin",
            "mirror",
            "--params",
            "data/params/mirror.txt",
            "--plugin-path",
            "build/lib",
        ])
        .unwrap();

        assert_eq!(cli.input, Path::new("in.png"));
        assert_eq!(cli.output, Path::new("out.png"));
        assert_eq!(cli.plugin, "mirror");
        assert_eq!(cli.params, Path::new("data/params/mirror.txt"));
        assert_eq!(cli.plugin_path, Path::new("build/lib"));
    }

    #[test]
    fn plugin_path_defaults_to_target_debug() {
        let cli = Cli::try_parse_from([
            "image_processor",
            "--input",
            "in.png",
            "--output",
            "out.png",
            "--plugin",
            "blur",
            "--params",
            "data/params/blur.txt",
        ])
        .unwrap();

        assert_eq!(cli.plugin_path, Path::new(DEFAULT_PLUGIN_DIR));
    }

    #[test]
    fn missing_required_argument_is_an_error() {
        let error = Cli::try_parse_from(["image_processor", "--input", "in.png"]).unwrap_err();

        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );
    }

    #[test]
    fn no_arguments_prints_help() {
        let error = Cli::try_parse_from(["image_processor"]).unwrap_err();

        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        );
    }
}
