//! Path pattern syntax (REQ-020).
//!
//! * `%VAR%` is an environment variable.
//! * `{Name}` is a marker only when `Name` is one of the closed list in [`Marker`]; any other
//!   brace is a literal character (so `{*}` in the WSL path is a literal `{`, a wildcard and a
//!   literal `}`).
//! * `*` matches zero or more characters inside one path component, never a `\`.
//! * `**`, `?` and alternatives such as `{a,b}` are not part of the language and are rejected.

use std::fmt;

/// The closed list of markers a pattern may use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Marker {
    Projects,
    DriveD,
    SteamLibrary,
}

impl Marker {
    pub const ALL: [Marker; 3] = [Marker::Projects, Marker::DriveD, Marker::SteamLibrary];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Marker::Projects => "Projects",
            Marker::DriveD => "DriveD",
            Marker::SteamLibrary => "SteamLibrary",
        }
    }

    /// Case-sensitive lookup in the closed list.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.name() == name)
    }
}

impl fmt::Display for Marker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{{{}}}", self.name())
    }
}

/// One lexical element of a pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    Lit(String),
    Star,
    Env(String),
    Marker(Marker),
}

/// Why a pattern is not valid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatternError {
    Empty,
    DoubleStar,
    Question,
    Alternation(String),
    EmptyVariable,
    UnclosedVariable,
}

impl fmt::Display for PatternError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("the pattern is empty"),
            Self::DoubleStar => f.write_str("`**` is not supported"),
            Self::Question => f.write_str("`?` is not supported"),
            Self::Alternation(a) => write!(f, "alternatives like `{{{a}}}` are not supported"),
            Self::EmptyVariable => f.write_str("`%%` is not a variable"),
            Self::UnclosedVariable => f.write_str("a `%` has no closing `%`"),
        }
    }
}

impl std::error::Error for PatternError {}

fn flush(lit: &mut String, tokens: &mut Vec<Token>) {
    if !lit.is_empty() {
        tokens.push(Token::Lit(std::mem::take(lit)));
    }
}

/// Splits a pattern into tokens.
///
/// # Errors
/// Rejects `**`, `?`, `{a,b}`, `%%` and an unclosed `%`.
pub fn parse(pattern: &str) -> Result<Vec<Token>, PatternError> {
    if pattern.trim().is_empty() {
        return Err(PatternError::Empty);
    }
    let mut tokens = Vec::new();
    let mut lit = String::new();
    let mut rest = pattern;
    while let Some(c) = rest.chars().next() {
        let after = &rest[c.len_utf8()..];
        match c {
            '?' => return Err(PatternError::Question),
            '*' => {
                if after.starts_with('*') {
                    return Err(PatternError::DoubleStar);
                }
                flush(&mut lit, &mut tokens);
                tokens.push(Token::Star);
            }
            '%' => {
                let end = after.find('%').ok_or(PatternError::UnclosedVariable)?;
                let name = &after[..end];
                if name.is_empty() {
                    return Err(PatternError::EmptyVariable);
                }
                flush(&mut lit, &mut tokens);
                tokens.push(Token::Env(name.to_owned()));
                rest = &after[end + 1..];
                continue;
            }
            '{' => {
                if let Some(end) = after.find('}') {
                    let name = &after[..end];
                    if !name.contains(['\\', '/']) {
                        if let Some(marker) = Marker::from_name(name) {
                            flush(&mut lit, &mut tokens);
                            tokens.push(Token::Marker(marker));
                            rest = &after[end + 1..];
                            continue;
                        }
                        if name.contains(',') {
                            return Err(PatternError::Alternation(name.to_owned()));
                        }
                    }
                }
                lit.push('{');
            }
            other => lit.push(other),
        }
        rest = after;
    }
    flush(&mut lit, &mut tokens);
    Ok(tokens)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn braces_that_are_not_markers_stay_literal() {
        let t = parse(r"%LOCALAPPDATA%\wsl\{*}\ext4.vhdx").unwrap();
        assert_eq!(
            t,
            vec![
                Token::Env("LOCALAPPDATA".into()),
                Token::Lit(r"\wsl\{".into()),
                Token::Star,
                Token::Lit(r"}\ext4.vhdx".into()),
            ]
        );
    }

    #[test]
    fn markers_are_case_sensitive_and_closed() {
        assert_eq!(
            parse(r"{Projects}\x").unwrap()[0],
            Token::Marker(Marker::Projects)
        );
        assert_eq!(
            parse(r"{projects}\x").unwrap(),
            vec![Token::Lit(r"{projects}\x".into())]
        );
    }

    #[test]
    fn unsupported_syntax_is_rejected() {
        assert_eq!(parse(r"a\**\b"), Err(PatternError::DoubleStar));
        assert_eq!(parse(r"a\?b"), Err(PatternError::Question));
        assert!(matches!(
            parse(r"a\{x,y}"),
            Err(PatternError::Alternation(_))
        ));
        assert_eq!(parse(r"%A\b"), Err(PatternError::UnclosedVariable));
        assert_eq!(parse(r"%%\b"), Err(PatternError::EmptyVariable));
        assert_eq!(parse("  "), Err(PatternError::Empty));
    }
}
