//! Разбор строки параметров плагина.
//!
//! Формат намеренно простой и одинаковый для всех плагинов: пары
//! `ключ=значение`, разделённые запятыми или переводами строк. Пробелы вокруг
//! ключа и значения игнорируются, строка после `#` считается комментарием:
//!
//! ```text
//! # параметры зеркала
//! horizontal = true, vertical=false
//! ```
//!
//! Правила разбора:
//!
//! * пустая строка — допустимый ввод, применяются значения по умолчанию;
//! * отсутствующий ключ — значение по умолчанию;
//! * неизвестный ключ — ошибка: незамеченная опечатка в `--params` выглядела
//!   бы как «плагин не работает»;
//! * повторяющийся ключ — ошибка, потому что выбор «первый или последний»
//!   был бы произвольным;
//! * значение не того типа — ошибка с указанием ключа и того, что ожидалось.

use std::collections::BTreeMap;

/// Ошибка разбора строки параметров.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ParamError {
    /// Фрагмент не содержит `=`.
    #[error("фрагмент `{0}` не является парой вида ключ=значение")]
    MalformedEntry(String),

    /// Слева от `=` пусто.
    #[error("во фрагменте `{0}` пустое имя ключа")]
    EmptyKey(String),

    #[error("ключ `{0}` указан больше одного раза")]
    DuplicateKey(String),

    /// Ключ не входит в список поддерживаемых плагином.
    #[error("неизвестный ключ `{key}`; плагин понимает только: {allowed}")]
    UnknownKey {
        key: String,
        /// Допустимые ключи, перечисленные через запятую.
        allowed: String,
    },

    /// Значение не удалось разобрать.
    #[error("значение `{value}` ключа `{key}`: ожидается {expected}")]
    InvalidValue {
        key: String,
        value: String,
        /// Описание ожидаемого формата для человека, а не само значение.
        expected: &'static str,
    },
}

/// Разобранный набор параметров.
///
/// Хранит заимствованные из исходной строки срезы, поэтому разбор не делает ни
/// одной лишней аллокации на успешном пути.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Params<'a> {
    // BTreeMap, а не HashMap: обход в порядке ключей делает предсказуемым то,
    // на каком именно неизвестном ключе споткнётся `ensure_known`. С HashMap
    // сообщение об ошибке зависело бы от случая к запуску.
    entries: BTreeMap<&'a str, &'a str>,
}

impl<'a> Params<'a> {
    /// Разбирает строку параметров.
    ///
    /// # Ошибки
    ///
    /// Возвращает [`ParamError`], если фрагмент не похож на `ключ=значение`,
    /// имя ключа пустое или ключ повторяется.
    pub fn parse(raw: &'a str) -> Result<Self, ParamError> {
        let mut entries = BTreeMap::new();

        for line in raw.lines() {
            // Всё после '#' — комментарий.
            let line = line.split_once('#').map_or(line, |(code, _)| code);
            for entry in line.split(',') {
                let entry = entry.trim();
                if entry.is_empty() {
                    continue;
                }

                let Some((key, value)) = entry.split_once('=') else {
                    return Err(ParamError::MalformedEntry(entry.to_owned()));
                };

                let key = key.trim();
                if key.is_empty() {
                    return Err(ParamError::EmptyKey(entry.to_owned()));
                }
                if entries.insert(key, value.trim()).is_some() {
                    return Err(ParamError::DuplicateKey(key.to_owned()));
                }
            }
        }

        Ok(Self { entries })
    }

    /// Проверяет, что все переданные ключи известны плагину.
    ///
    /// # Ошибки
    ///
    /// [`ParamError::UnknownKey`] на первом ключе не из списка `allowed`.
    pub fn ensure_known(&self, allowed: &[&str]) -> Result<(), ParamError> {
        for key in self.entries.keys() {
            if !allowed.contains(key) {
                return Err(ParamError::UnknownKey {
                    key: (*key).to_owned(),
                    allowed: allowed.join(", "),
                });
            }
        }
        Ok(())
    }

    /// Булев параметр или `default`, если ключ не задан.
    ///
    /// Понимает `true`/`false`, `1`/`0`, `yes`/`no`, `on`/`off` в любом
    /// регистре.
    ///
    /// # Ошибки
    ///
    /// [`ParamError::InvalidValue`], если значение не похоже ни на одну из
    /// этих форм.
    pub fn bool(&self, key: &str, default: bool) -> Result<bool, ParamError> {
        let Some(raw) = self.entries.get(key) else {
            return Ok(default);
        };

        match raw.to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "on" => Ok(true),
            "false" | "0" | "no" | "off" => Ok(false),
            _ => Err(ParamError::InvalidValue {
                key: key.to_owned(),
                value: (*raw).to_owned(),
                expected: "true или false",
            }),
        }
    }

    /// Целочисленный параметр или `default`, если ключ не задан.
    ///
    /// # Ошибки
    ///
    /// [`ParamError::InvalidValue`], если значение не является целым числом
    /// без знака (в том числе если это отрицательное или дробное число).
    pub fn u32(&self, key: &str, default: u32) -> Result<u32, ParamError> {
        let Some(raw) = self.entries.get(key) else {
            return Ok(default);
        };

        raw.parse().map_err(|_| ParamError::InvalidValue {
            key: key.to_owned(),
            value: (*raw).to_owned(),
            expected: "целое число от 0 до 4294967295",
        })
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::{ParamError, Params};

    #[test]
    fn parses_comma_separated_pairs() {
        let params = Params::parse("horizontal=true,vertical=false").unwrap();

        assert_eq!(params.len(), 2);
        assert_eq!(params.bool("horizontal", false), Ok(true));
        assert_eq!(params.bool("vertical", true), Ok(false));
    }

    #[test]
    fn parses_multiline_input_with_comments_and_spaces() {
        let raw = "# радиус и число проходов\n radius = 4 \n iterations=3 # три прохода\n";
        let params = Params::parse(raw).unwrap();

        assert_eq!(params.u32("radius", 1), Ok(4));
        assert_eq!(params.u32("iterations", 1), Ok(3));
    }

    #[test]
    fn empty_input_yields_defaults() {
        for raw in ["", "   ", "\n\n", "# только комментарий"] {
            let params = Params::parse(raw).unwrap();

            assert!(params.is_empty(), "ввод {raw:?} не должен давать пар");
            assert_eq!(params.bool("horizontal", true), Ok(true));
            assert_eq!(params.u32("radius", 7), Ok(7));
        }
    }

    #[test]
    fn missing_key_falls_back_to_default() {
        let params = Params::parse("radius=2").unwrap();

        assert_eq!(params.u32("iterations", 5), Ok(5));
        assert_eq!(params.bool("vertical", false), Ok(false));
    }

    #[test]
    fn unknown_key_is_rejected() {
        let params = Params::parse("radius=2,depth=3").unwrap();
        let error = params.ensure_known(&["radius", "iterations"]).unwrap_err();

        assert_eq!(
            error,
            ParamError::UnknownKey {
                key: "depth".to_owned(),
                allowed: "radius, iterations".to_owned(),
            }
        );
    }

    #[test]
    fn entry_without_equals_sign_is_rejected() {
        assert_eq!(
            Params::parse("horizontal"),
            Err(ParamError::MalformedEntry("horizontal".to_owned()))
        );
    }

    #[test]
    fn empty_key_is_rejected() {
        assert_eq!(
            Params::parse("=true"),
            Err(ParamError::EmptyKey("=true".to_owned()))
        );
    }

    #[test]
    fn duplicate_key_is_rejected() {
        assert_eq!(
            Params::parse("radius=1,radius=2"),
            Err(ParamError::DuplicateKey("radius".to_owned()))
        );
    }

    #[test]
    fn non_numeric_value_is_rejected() {
        let params = Params::parse("radius=много").unwrap();

        assert_eq!(
            params.u32("radius", 1),
            Err(ParamError::InvalidValue {
                key: "radius".to_owned(),
                value: "много".to_owned(),
                expected: "целое число от 0 до 4294967295",
            })
        );
    }

    #[test]
    fn negative_and_fractional_numbers_are_rejected() {
        for raw in ["radius=-1", "radius=1.5"] {
            let params = Params::parse(raw).unwrap();
            assert!(params.u32("radius", 1).is_err(), "ввод {raw} принят");
        }
    }

    #[test]
    fn non_boolean_value_is_rejected() {
        let params = Params::parse("horizontal=ага").unwrap();

        assert_eq!(
            params.bool("horizontal", false),
            Err(ParamError::InvalidValue {
                key: "horizontal".to_owned(),
                value: "ага".to_owned(),
                expected: "true или false",
            })
        );
    }

    #[test]
    fn boolean_synonyms_are_accepted() {
        let params = Params::parse("a=TRUE,b=Yes,c=on,d=1,e=False,f=no,g=OFF,h=0").unwrap();

        for key in ["a", "b", "c", "d"] {
            assert_eq!(params.bool(key, false), Ok(true), "ключ {key}");
        }
        for key in ["e", "f", "g", "h"] {
            assert_eq!(params.bool(key, true), Ok(false), "ключ {key}");
        }
    }
}
