//! Параметры плагина `blur`.

use std::fmt;

use plugin_interface::{ParamError, Params};

const KEY_RADIUS: &str = "radius";
const KEY_ITERATIONS: &str = "iterations";
/// Всё, что понимает плагин: по этому списку проверяются пришедшие ключи.
const KNOWN_KEYS: [&str; 2] = [KEY_RADIUS, KEY_ITERATIONS];

/// Минимальное заметное размытие — окно 3×3.
const DEFAULT_RADIUS: u32 = 1;
const DEFAULT_ITERATIONS: u32 = 1;

/// Верхняя граница радиуса.
///
/// Ограничение не техническое, а прикладное: радиус больше стороны изображения
/// уже ничего не меняет, а значения в тысячи — обычно опечатка, и сообщение об
/// ошибке полезнее долгого счёта.
pub const MAX_RADIUS: u32 = 512;

/// Верхняя граница числа проходов: три прохода box blur уже практически
/// неотличимы от гауссова размытия, запас взят с большим коэффициентом.
pub const MAX_ITERATIONS: u32 = 32;

/// Ошибка разбора параметров плагина `blur`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SettingsError {
    /// Строка параметров нарушает общий формат.
    #[error(transparent)]
    Param(#[from] ParamError),

    /// Значение синтаксически корректно, но выходит за разумные пределы.
    #[error("{key}={value}: допустимы значения от 0 до {max}")]
    OutOfRange {
        key: &'static str,
        value: u32,
        max: u32,
    },
}

/// Параметры box blur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlurSettings {
    /// Радиус окна: сторона окна равна `2 * radius + 1`.
    pub radius: u32,
    /// Сколько раз подряд применить усреднение.
    pub iterations: u32,
}

impl Default for BlurSettings {
    fn default() -> Self {
        Self {
            radius: DEFAULT_RADIUS,
            iterations: DEFAULT_ITERATIONS,
        }
    }
}

impl BlurSettings {
    /// Разбирает строку параметров вида `radius=4,iterations=3`.
    ///
    /// # Ошибки
    ///
    /// [`SettingsError::Param`] при нарушении формата, неизвестном ключе или
    /// нечисловом значении; [`SettingsError::OutOfRange`], если число слишком
    /// велико.
    pub fn parse(raw: &str) -> Result<Self, SettingsError> {
        let params = Params::parse(raw)?;
        params.ensure_known(&KNOWN_KEYS)?;

        let radius = params.u32(KEY_RADIUS, DEFAULT_RADIUS)?;
        let iterations = params.u32(KEY_ITERATIONS, DEFAULT_ITERATIONS)?;

        check_range(KEY_RADIUS, radius, MAX_RADIUS)?;
        check_range(KEY_ITERATIONS, iterations, MAX_ITERATIONS)?;

        Ok(Self { radius, iterations })
    }

    /// Меняет ли такая настройка изображение вообще.
    #[must_use]
    pub const fn is_noop(&self) -> bool {
        self.radius == 0 || self.iterations == 0
    }
}

fn check_range(key: &'static str, value: u32, max: u32) -> Result<(), SettingsError> {
    if value > max {
        return Err(SettingsError::OutOfRange { key, value, max });
    }
    Ok(())
}

impl fmt::Display for BlurSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{KEY_RADIUS}={}, {KEY_ITERATIONS}={}",
            self.radius, self.iterations
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{BlurSettings, MAX_ITERATIONS, MAX_RADIUS, SettingsError};
    use plugin_interface::ParamError;

    #[test]
    fn parses_both_values() {
        assert_eq!(
            BlurSettings::parse("radius=4,iterations=3"),
            Ok(BlurSettings {
                radius: 4,
                iterations: 3,
            })
        );
    }

    #[test]
    fn missing_keys_fall_back_to_defaults() {
        assert_eq!(
            BlurSettings::parse("radius=5"),
            Ok(BlurSettings {
                radius: 5,
                iterations: 1,
            })
        );
    }

    #[test]
    fn empty_input_gives_defaults() {
        assert_eq!(BlurSettings::parse(""), Ok(BlurSettings::default()));
    }

    #[test]
    fn unknown_key_is_rejected() {
        let error = BlurSettings::parse("radius=1,sigma=2").unwrap_err();

        assert_eq!(
            error,
            SettingsError::Param(ParamError::UnknownKey {
                key: "sigma".to_owned(),
                allowed: "radius, iterations".to_owned(),
            })
        );
    }

    #[test]
    fn non_numeric_value_is_rejected() {
        let error = BlurSettings::parse("radius=много").unwrap_err();

        assert!(
            matches!(
                error,
                SettingsError::Param(ParamError::InvalidValue { ref key, .. }) if key == "radius"
            ),
            "неожиданная ошибка: {error}"
        );
    }

    #[test]
    fn negative_value_is_rejected() {
        assert!(BlurSettings::parse("radius=-3").is_err());
    }

    #[test]
    fn malformed_entry_is_rejected() {
        assert_eq!(
            BlurSettings::parse("radius 4"),
            Err(SettingsError::Param(ParamError::MalformedEntry(
                "radius 4".to_owned()
            )))
        );
    }

    #[test]
    fn too_large_values_are_rejected() {
        assert_eq!(
            BlurSettings::parse("radius=100000"),
            Err(SettingsError::OutOfRange {
                key: "radius",
                value: 100_000,
                max: MAX_RADIUS,
            })
        );
        assert_eq!(
            BlurSettings::parse("iterations=1000"),
            Err(SettingsError::OutOfRange {
                key: "iterations",
                value: 1000,
                max: MAX_ITERATIONS,
            })
        );
    }

    #[test]
    fn zero_values_are_valid_and_mean_noop() {
        let settings = BlurSettings::parse("radius=0,iterations=0").unwrap();

        assert!(settings.is_noop());
    }

    #[test]
    fn display_lists_both_values() {
        assert_eq!(
            BlurSettings {
                radius: 4,
                iterations: 3
            }
            .to_string(),
            "radius=4, iterations=3"
        );
    }
}
