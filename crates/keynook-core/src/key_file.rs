use std::path::Path;

use crate::dotenv::{self, Content, Line};
use crate::env_format::EnvFormat;
use crate::{KeyName, SecretValue};

/// The files keys are imported from and exported to, told apart by their extension: .json and
/// .csv by name, anything else (.env, .env.local, ~/.zshrc) read as NAME=value lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyFileFormat {
    Dotenv,
    Json,
    Csv,
}

impl KeyFileFormat {
    pub fn of(path: &str) -> Self {
        match Path::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_lowercase)
            .as_deref()
        {
            Some("json") => Self::Json,
            Some("csv") => Self::Csv,
            _ => Self::Dotenv,
        }
    }

    /// The file's keys as lines Keynook's import reads, numbered by line (.env), entry (.json)
    /// or row (.csv). Nothing that isn't text becomes a value.
    pub fn parse(self, text: &str) -> Vec<Line> {
        match self {
            Self::Dotenv => dotenv::parse(text),
            Self::Json => parse_json(text),
            Self::Csv => parse_csv(text),
        }
    }

    pub fn render(self, entries: &[(KeyName, SecretValue)]) -> String {
        match self {
            Self::Dotenv => EnvFormat::Dotenv.render(entries),
            Self::Json => EnvFormat::Json.render(entries),
            Self::Csv => {
                let mut text = String::from("name,value\n");
                for (name, value) in entries {
                    text.push_str(&format!(
                        "{},{}\n",
                        csv_field(name.as_str()),
                        csv_field(value.exposed())
                    ));
                }
                text
            }
        }
    }
}

fn line(number: usize, name: Option<String>, content: Content) -> Line {
    Line {
        number,
        name,
        content,
    }
}

fn unreadable(reason: &str) -> Content {
    Content::Unreadable(reason.to_owned())
}

/// `{"NAME": "value"}`, which keynook env --format json and most tools write; or a list of
/// `{"name": …, "value": …}` objects (`key` for `name` works too), alone or under `"keys"`.
fn parse_json(text: &str) -> Vec<Line> {
    use serde_json::Value;
    let Ok(object) = serde_json::from_str::<Value>(text) else {
        return vec![line(1, None, unreadable("not valid JSON"))];
    };
    let list = match &object {
        Value::Array(list) => Some(list),
        Value::Object(map) => map.get("keys").and_then(Value::as_array),
        _ => None,
    };
    if let Some(list) = list {
        return list
            .iter()
            .enumerate()
            .map(|(index, item)| {
                let field = |names: &[&str]| {
                    names
                        .iter()
                        .find_map(|n| item.get(*n))
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                };
                let name = field(&["name", "key", "NAME", "KEY"]);
                match field(&["value", "VALUE"]) {
                    Some(value) => line(index + 1, name, Content::Value(value)),
                    None => line(index + 1, name, unreadable("no text value")),
                }
            })
            .collect();
    }
    let Value::Object(map) = object else {
        return vec![line(1, None, unreadable("not an object or a list"))];
    };
    let mut names: Vec<&String> = map.keys().collect();
    names.sort();
    names
        .into_iter()
        .enumerate()
        .map(|(index, name)| match map[name].as_str() {
            Some(value) => line(
                index + 1,
                Some(name.clone()),
                Content::Value(value.to_owned()),
            ),
            None => line(index + 1, Some(name.clone()), unreadable("not text")),
        })
        .collect()
}

/// Rows of name and value. A first row naming its columns (name, key or variable; value or
/// secret) is a header and picks the columns; otherwise the first two columns are used.
fn parse_csv(text: &str) -> Vec<Line> {
    let rows = csv_rows(text);
    let Some(first) = rows.first() else {
        return Vec::new();
    };
    let header: Vec<String> = first.iter().map(|f| f.trim().to_lowercase()).collect();
    let name_column = header
        .iter()
        .position(|h| ["name", "key", "variable", "env"].contains(&h.as_str()));
    let value_column = header
        .iter()
        .position(|h| ["value", "secret", "password"].contains(&h.as_str()));
    let has_header = name_column.is_some() && value_column.is_some();
    let (name_at, value_at) = (name_column.unwrap_or(0), value_column.unwrap_or(1));
    let mut lines = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        if has_header && index == 0 || row.iter().all(String::is_empty) {
            continue;
        }
        let name = row.get(name_at).map(|n| n.trim().to_owned());
        match row.get(value_at) {
            Some(value) => lines.push(line(index + 1, name, Content::Value(value.clone()))),
            None => lines.push(line(index + 1, name, unreadable("no value column"))),
        }
    }
    lines
}

/// RFC 4180 rows: commas between fields, double quotes around a field that holds commas,
/// quotes or line breaks, and "" for a quote inside one.
fn csv_rows(text: &str) -> Vec<Vec<String>> {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        if quoted {
            if character == '"' {
                if characters.peek() == Some(&'"') {
                    field.push('"');
                    characters.next();
                } else {
                    quoted = false;
                }
            } else {
                field.push(character);
            }
            continue;
        }
        match character {
            '"' => quoted = true,
            ',' => row.push(std::mem::take(&mut field)),
            '\r' | '\n' => {
                if character == '\r' && characters.peek() == Some(&'\n') {
                    characters.next();
                }
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            other => field.push(other),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

fn csv_field(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(lines: Vec<Line>) -> Vec<(Option<String>, Content)> {
        lines.into_iter().map(|l| (l.name, l.content)).collect()
    }

    fn v(text: &str) -> Content {
        Content::Value(text.into())
    }

    #[test]
    fn picks_the_format_by_extension() {
        assert_eq!(KeyFileFormat::of("keys.JSON"), KeyFileFormat::Json);
        assert_eq!(KeyFileFormat::of("a/b.csv"), KeyFileFormat::Csv);
        assert_eq!(KeyFileFormat::of(".env.local"), KeyFileFormat::Dotenv);
        assert_eq!(KeyFileFormat::of("~/.zshrc"), KeyFileFormat::Dotenv);
    }

    #[test]
    fn reads_json_maps_and_lists() {
        assert_eq!(
            pairs(KeyFileFormat::Json.parse(r#"{"B": "2", "A": "1", "N": 3}"#)),
            vec![
                (Some("A".into()), v("1")),
                (Some("B".into()), v("2")),
                (Some("N".into()), unreadable("not text"))
            ]
        );
        assert_eq!(
            pairs(
                KeyFileFormat::Json
                    .parse(r#"{"keys": [{"key": "A", "value": "1"}, {"name": "B"}]}"#)
            ),
            vec![
                (Some("A".into()), v("1")),
                (Some("B".into()), unreadable("no text value"))
            ]
        );
        assert!(matches!(
            KeyFileFormat::Json.parse("nope")[0].content,
            Content::Unreadable(_)
        ));
    }

    #[test]
    fn reads_csv_with_and_without_a_header() {
        let text = "\u{FEFF}secret,name\n\"a,\"\"b\",KEY_A\r\nx,KEY_B\n\n";
        assert_eq!(
            pairs(KeyFileFormat::Csv.parse(text)),
            vec![
                (Some("KEY_A".into()), v("a,\"b")),
                (Some("KEY_B".into()), v("x"))
            ]
        );
        assert_eq!(
            pairs(KeyFileFormat::Csv.parse("A,1\nB")),
            vec![
                (Some("A".into()), v("1")),
                (Some("B".into()), unreadable("no value column"))
            ]
        );
    }

    #[test]
    fn every_format_reads_back_what_it_writes() {
        let entries = vec![
            (
                KeyName::new("A").unwrap(),
                SecretValue::new("x,\"y'z").unwrap(),
            ),
            (
                KeyName::new("B").unwrap(),
                SecretValue::new("plain").unwrap(),
            ),
        ];
        for format in [
            KeyFileFormat::Dotenv,
            KeyFileFormat::Json,
            KeyFileFormat::Csv,
        ] {
            assert_eq!(
                pairs(format.parse(&format.render(&entries))),
                vec![
                    (Some("A".into()), v("x,\"y'z")),
                    (Some("B".into()), v("plain"))
                ],
                "{format:?}"
            );
        }
    }
}
