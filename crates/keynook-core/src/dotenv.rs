//! Reads `NAME=value` assignments from a .env file or a shell startup file, without running
//! a shell.
//!
//! A line is read the way a POSIX shell would set the variable, as far as that is possible
//! without running anything: an optional `export`, single quotes kept literally, double
//! quotes with `\\`, `\"`, `\$` and `\`` escapes, and unquoted values up to a ` #` comment.
//! A value that needs the shell to work out, such as `$HOME` or a command substitution, is
//! reported rather than guessed. Findings name lines and keys, never the text of a value.

/// What a line holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    /// A literal value.
    Value(String),
    /// Not a value Keynook can read; the reason never quotes the value.
    Unreadable(String),
}

/// One line that sets, or tries to set, a variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub number: usize,
    /// The variable name as written, when the line has one.
    pub name: Option<String>,
    pub content: Content,
}

const EXPANSION: &str = "takes its value from the shell ($ or a backtick)";

fn is_blank(character: char) -> bool {
    character == ' ' || character == '\t'
}

fn is_name(text: &str) -> bool {
    let mut characters = text.chars();
    match characters.next() {
        Some(first)
            if !first.is_ascii_digit() && (first.is_ascii_alphanumeric() || first == '_') => {}
        _ => return false,
    }
    characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

pub fn parse(text: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    for (index, raw) in text.split('\n').enumerate() {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        let mut line = raw.trim_start_matches(is_blank);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("export")
            && rest.starts_with(is_blank)
        {
            line = rest.trim_start_matches(is_blank);
        }
        let number = index + 1;
        match line.find('=') {
            Some(equals) if is_name(&line[..equals]) => lines.push(Line {
                number,
                name: Some(line[..equals].to_owned()),
                content: value_of(&line[equals + 1..]),
            }),
            _ => lines.push(Line {
                number,
                name: None,
                content: Content::Unreadable("not a NAME=value line".into()),
            }),
        }
    }
    lines
}

fn value_of(text: &str) -> Content {
    let unreadable = |reason: &str| Content::Unreadable(reason.to_owned());
    let characters: Vec<char> = text.chars().collect();
    let mut index = 0;
    let mut value = String::new();
    if characters.first().is_none_or(|first| is_blank(*first)) {
        return unreadable("has no value");
    }
    // A value can join several quoted and unquoted parts, as in a shell: A='x'"y"z.
    while index < characters.len() && !is_blank(characters[index]) {
        match characters[index] {
            '\'' => {
                index += 1;
                let Some(close) = characters[index..].iter().position(|c| *c == '\'') else {
                    return unreadable("a quote isn't closed on this line");
                };
                value.extend(&characters[index..index + close]);
                index += close + 1;
            }
            '"' => {
                index += 1;
                let mut closed = false;
                while index < characters.len() {
                    let next = characters[index];
                    index += 1;
                    match next {
                        '"' => {
                            closed = true;
                            break;
                        }
                        '$' | '`' => return unreadable(EXPANSION),
                        '\\' if index < characters.len()
                            && "\\\"$`".contains(characters[index]) =>
                        {
                            value.push(characters[index]);
                            index += 1;
                        }
                        _ => value.push(next),
                    }
                }
                if !closed {
                    return unreadable("a quote isn't closed on this line");
                }
            }
            '$' | '`' => return unreadable(EXPANSION),
            '\\' => {
                index += 1;
                let Some(escaped) = characters.get(index) else {
                    return unreadable("ends with a backslash");
                };
                value.push(*escaped);
                index += 1;
            }
            ';' | '&' | '|' | '(' | ')' | '<' | '>' => {
                return unreadable("is part of a shell command");
            }
            other => {
                value.push(other);
                index += 1;
            }
        }
    }
    let trailing: String = characters[index..].iter().collect();
    let trailing = trailing.trim_start_matches(is_blank);
    if !trailing.is_empty() && !trailing.starts_with('#') {
        return unreadable("has more than one word after the =; quote the value");
    }
    if value.is_empty() {
        return unreadable("has no value");
    }
    Content::Value(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn values(text: &str) -> HashMap<String, Content> {
        parse(text)
            .into_iter()
            .filter_map(|line| line.name.map(|name| (name, line.content)))
            .collect()
    }

    fn value(text: &str) -> Content {
        Content::Value(text.into())
    }

    #[test]
    fn reads_the_usual_forms() {
        let parsed = values(concat!(
            "# comment\n",
            "PLAIN=abc123\n",
            "export EXPORTED=xyz\n",
            "SINGLE='it is $literal \"here\"'\n",
            "DOUBLE=\"say \\\"hi\\\" \\$5 \\\\ \\`\"\n",
            "TRAILING=value   # a comment\n",
            "JOINED='a'\"b\"c\n",
            "CRLF=windows\r\n",
        ));
        assert_eq!(parsed["PLAIN"], value("abc123"));
        assert_eq!(parsed["EXPORTED"], value("xyz"));
        assert_eq!(parsed["SINGLE"], value("it is $literal \"here\""));
        assert_eq!(parsed["DOUBLE"], value("say \"hi\" $5 \\ `"));
        assert_eq!(parsed["TRAILING"], value("value"));
        assert_eq!(parsed["JOINED"], value("abc"));
        assert_eq!(parsed["CRLF"], value("windows"));
    }

    #[test]
    fn reports_what_only_a_shell_could_work_out() {
        let parsed = values(
            "FROM_HOME=$HOME/x\nCOMMAND=\"$(keynook get X)\"\nTICKS=`id`\nOPEN='never closed\nEMPTY=\nTWO=words here\nCHAINED=a;b\n",
        );
        for name in [
            "FROM_HOME",
            "COMMAND",
            "TICKS",
            "OPEN",
            "EMPTY",
            "TWO",
            "CHAINED",
        ] {
            assert!(matches!(parsed[name], Content::Unreadable(_)), "{name}");
        }
    }

    #[test]
    fn other_shell_lines_have_no_name() {
        let lines = parse("alias ll='ls -l'\nif true; then\nfi\n");
        assert_eq!(
            lines.iter().map(|l| l.number).collect::<Vec<_>>(),
            vec![1, 2, 3]
        );
        assert!(lines.iter().all(|l| l.name.is_none()));
    }

    #[test]
    fn reasons_never_quote_the_value() {
        for line in parse("A=\"open-secret\nB='sk-secret\nC=sk two\nD=$SECRET_X\n") {
            if let Content::Unreadable(reason) = line.content {
                assert!(!reason.contains("secret"));
            }
        }
    }
}
