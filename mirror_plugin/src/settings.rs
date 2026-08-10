//! Параметры плагина `mirror`.

use std::fmt;

use plugin_interface::{ParamError, Params};

const KEY_HORIZONTAL: &str = "horizontal";
const KEY_VERTICAL: &str = "vertical";
/// Всё, что понимает плагин: по этому списку проверяются пришедшие ключи.
const KNOWN_KEYS: [&str; 2] = [KEY_HORIZONTAL, KEY_VERTICAL];

/// Разбор строки параметров вида `horizontal=true,vertical=false`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MirrorSettings {
    /// Отразить изображение слева направо.
    pub horizontal: bool,
    /// Отразить изображение сверху вниз.
    pub vertical: bool,
}

impl MirrorSettings {
    /// Разбирает строку параметров.
    ///
    /// Оба флага по умолчанию выключены: пустая строка параметров означает
    /// «ничего не отражать», и изображение просто копируется как есть.
    ///
    /// # Ошибки
    ///
    /// [`ParamError`], если строка нарушает формат `ключ=значение`, содержит
    /// неизвестный ключ или значение, не похожее на булево.
    pub fn parse(raw: &str) -> Result<Self, ParamError> {
        let params = Params::parse(raw)?;
        params.ensure_known(&KNOWN_KEYS)?;

        Ok(Self {
            horizontal: params.bool(KEY_HORIZONTAL, false)?,
            vertical: params.bool(KEY_VERTICAL, false)?,
        })
    }
}

impl fmt::Display for MirrorSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{KEY_HORIZONTAL}={}, {KEY_VERTICAL}={}",
            self.horizontal, self.vertical
        )
    }
}

#[cfg(test)]
mod tests {
    use super::MirrorSettings;
    use plugin_interface::ParamError;

    #[test]
    fn parses_both_flags() {
        assert_eq!(
            MirrorSettings::parse("horizontal=true,vertical=true"),
            Ok(MirrorSettings {
                horizontal: true,
                vertical: true,
            })
        );
    }

    #[test]
    fn missing_keys_default_to_false() {
        assert_eq!(
            MirrorSettings::parse("vertical=true"),
            Ok(MirrorSettings {
                horizontal: false,
                vertical: true,
            })
        );
    }

    #[test]
    fn empty_input_gives_defaults() {
        assert_eq!(
            MirrorSettings::parse(""),
            Ok(MirrorSettings::default()),
            "пустая строка параметров должна давать значения по умолчанию"
        );
    }

    #[test]
    fn unknown_key_is_rejected() {
        let error = MirrorSettings::parse("horizontal=true,diagonal=true").unwrap_err();

        assert_eq!(
            error,
            ParamError::UnknownKey {
                key: "diagonal".to_owned(),
                allowed: "horizontal, vertical".to_owned(),
            }
        );
    }

    #[test]
    fn non_boolean_value_is_rejected() {
        let error = MirrorSettings::parse("horizontal=42").unwrap_err();

        assert!(
            matches!(error, ParamError::InvalidValue { ref key, .. } if key == "horizontal"),
            "неожиданная ошибка: {error}"
        );
    }

    #[test]
    fn malformed_entry_is_rejected() {
        assert_eq!(
            MirrorSettings::parse("horizontal"),
            Err(ParamError::MalformedEntry("horizontal".to_owned()))
        );
    }

    #[test]
    fn display_lists_both_flags() {
        let settings = MirrorSettings {
            horizontal: true,
            vertical: false,
        };
        assert_eq!(settings.to_string(), "horizontal=true, vertical=false");
    }
}
