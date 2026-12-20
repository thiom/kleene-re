//! Tokens: what the scanner turns the characters of a regex into

use crate::charset::{class_text, Alphabet, CharSet};
use std::fmt::{self, Display, Formatter};

/// The kind of a token
#[derive(Debug, PartialEq, Clone)]
pub enum TokenType {
    /// `*`
    Star,
    /// `)`
    RightParen,
    /// `(`
    LeftParen,
    /// An ordinary character, or an escaped one such as `\*`
    Char,
    /// `|`
    Union,
    /// The parser's placeholder before it has read the first token
    NoOp,
    /// Malformed input, e.g. a backslash at the end of the regex.
    /// No grammar rule accepts it, so it always ends in a parse error;
    /// `Scanner::error` says what is wrong
    Invalid,
    /// The end of the regex
    EOF,
    // The rest only come from the extended syntax (-E)
    /// `.`: any ASCII character
    Dot,
    /// `[...]` or `[^...]`, as the set of characters it matches, and the
    /// alphabet `[^...]` was taken over
    Class(CharSet, Alphabet),
    /// `+`: one or more
    Plus,
    /// `?`: zero or one
    Question,
    /// `{n}`, `{n,}`, `{n,m}` or `{,m}`: at least `min`, at most `max`
    /// (no limit if `None`)
    Repeat {
        /// The fewest repetitions
        min: u32,
        /// The most repetitions, if there is a limit
        max: Option<u32>,
    },
}

/// One token of a regex; it displays as e.g. `Token(Char, a)`
#[derive(Clone, PartialEq, Debug)]
pub struct Token {
    /// The kind of token
    pub type_: TokenType,
    /// The character it was read from (for `Char`, the character itself)
    pub value: char,
}

impl Token {
    /// A token of the given kind, read from `value`
    pub fn new(type_: TokenType, value: char) -> Self {
        Token { type_, value }
    }
}

impl Display for Token {
    fn fmt(&self, f: &mut Formatter) -> fmt::Result {
        match &self.type_ {
            TokenType::Class(set, alphabet) => {
                write!(f, "Token(Class, {})", class_text(set, *alphabet))
            }
            TokenType::Repeat { min, max } => {
                let text = match max {
                    Some(max) if max == min => format!("{{{}}}", min),
                    Some(max) => format!("{{{},{}}}", min, max),
                    None => format!("{{{},}}", min),
                };
                write!(f, "Token(Repeat, {})", text)
            }
            other => write!(f, "Token({:?}, {})", other, self.value),
        }
    }
}

//grcov-excl-start

#[cfg(test)]
mod tests {
    use super::*;

    fn set(chars: &str) -> CharSet {
        chars
            .chars()
            .fold(CharSet::empty(), |set, c| set.union(&CharSet::single(c)))
    }

    #[test]
    fn extended_tokens_are_shown_as_written() {
        let show = |type_| Token::new(type_, '{').to_string();
        let ascii = Alphabet::Ascii;
        assert_eq!(
            show(TokenType::Class(set("abc"), ascii)),
            "Token(Class, [a-c])"
        );
        assert_eq!(
            show(TokenType::Class(set("a").complement(ascii), ascii)),
            "Token(Class, [^a])"
        );
        assert_eq!(
            show(TokenType::Repeat {
                min: 2,
                max: Some(2)
            }),
            "Token(Repeat, {2})"
        );
        assert_eq!(
            show(TokenType::Repeat {
                min: 2,
                max: Some(5)
            }),
            "Token(Repeat, {2,5})"
        );
        assert_eq!(
            show(TokenType::Repeat { min: 2, max: None }),
            "Token(Repeat, {2,})"
        );
        assert_eq!(Token::new(TokenType::Dot, '.').to_string(), "Token(Dot, .)");
    }
}

//grcov-excl-stop
