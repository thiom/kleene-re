use crate::charset::CharSet;
pub use crate::options::{Options, Syntax};
use crate::tokens::{Token, TokenType};

/// The largest count allowed in `{n,m}`
pub const MAX_COUNT: u32 = 1000;

#[derive(Debug)]
pub struct Scanner {
    /// The characters not read yet, reversed so the next one can be popped
    regex: String,
    /// The whole regex, for error messages
    text: String,
    /// Position (1-based) of the next character to read
    position: usize,
    /// Position (1-based) where the last returned token starts; for an
    /// escape such as `\*` it is the position of the backslash, and for EOF
    /// it is one past the last character
    token_position: usize,
    options: Options,
    /// Why the last token is `Invalid`, and where (1-based) the problem is
    error: Option<(usize, String)>,
}

impl Scanner {
    /// A scanner for the classic syntax and ASCII
    #[cfg(test)]
    pub fn new(regex: String) -> Self {
        Scanner::with_options(regex, Options::default())
    }

    pub fn with_options(regex: String, options: Options) -> Self {
        Scanner {
            regex: regex.chars().rev().collect(),
            text: regex,
            position: 1,
            token_position: 1,
            options,
            error: None,
        }
    }

    /// How the regex is read
    pub fn options(&self) -> Options {
        self.options
    }

    pub fn get_next_token(&mut self) -> Token {
        self.token_position = self.position;
        let c = match self.next_char() {
            Some(c) => c,
            None => return Token::new(TokenType::EOF, '\u{ff}'),
        };
        let type_ = match c {
            '\\' => match self.next_char() {
                Some(escaped) => return Token::new(TokenType::Char, escaped),
                None => self.invalid(
                    self.token_position,
                    "'\\' at the end of the regex has nothing to escape",
                ),
            },
            '|' => TokenType::Union,
            '*' => TokenType::Star,
            '(' => TokenType::LeftParen,
            ')' => TokenType::RightParen,
            _ if self.options.syntax == Syntax::Classic => TokenType::Char,
            '.' => TokenType::Dot,
            '+' => TokenType::Plus,
            '?' => TokenType::Question,
            '[' => self.class(),
            '{' => self.repeat(),
            ']' => self.invalid(
                self.token_position,
                "']' has no matching '[' (write \\] for the character)",
            ),
            '}' => self.invalid(
                self.token_position,
                "'}' has no matching '{' (write \\} for the character)",
            ),
            _ => TokenType::Char,
        };
        Token::new(type_, c)
    }

    /// Records why the current token is invalid
    fn invalid(&mut self, position: usize, cause: &str) -> TokenType {
        self.error = Some((position, cause.to_string()));
        TokenType::Invalid
    }

    /// The rest of a class after its `[`: `[abc]`, `[a-z]`, `[^ab]`. A `]`
    /// right after `[` or `[^` is a character, and so is a `-` at the start
    /// or the end; `\` escapes any character
    fn class(&mut self) -> TokenType {
        let start = self.token_position;
        let negated = self.peek() == Some('^');
        if negated {
            self.next_char();
        }
        let mut set = CharSet::empty();
        let mut first = true;
        loop {
            let position = self.position;
            let c = match self.next_char() {
                None => return self.invalid(start, "'[' is never closed"),
                Some(']') if !first => break,
                Some('\\') => match self.next_char() {
                    Some(escaped) => escaped,
                    None => return self.invalid(start, "'[' is never closed"),
                },
                Some(c) => c,
            };
            first = false;
            // A range, unless the '-' is the last character of the class
            let mut last = c;
            if self.peek() == Some('-') && self.peek_second().is_some_and(|n| n != ']') {
                self.next_char();
                last = match self.next_char() {
                    Some('\\') => match self.next_char() {
                        Some(escaped) => escaped,
                        None => return self.invalid(start, "'[' is never closed"),
                    },
                    Some(end) => end,
                    None => return self.invalid(start, "'[' is never closed"),
                };
                if last < c {
                    return self.invalid(
                        position,
                        "a range in a class must go from the smaller character to the larger",
                    );
                }
            }
            set = set.union(&CharSet::range(c, last));
        }
        let alphabet = self.options.alphabet;
        let set = if negated {
            set.complement(alphabet)
        } else {
            set
        };
        TokenType::Class(set, alphabet)
    }

    /// The rest of a count after its `{`: `{n}`, `{n,}`, `{n,m}` or `{,m}`
    fn repeat(&mut self) -> TokenType {
        let start = self.token_position;
        let mut text = String::new();
        loop {
            match self.next_char() {
                Some('}') => break,
                Some(c) if c.is_ascii_digit() || c == ',' => text.push(c),
                _ => {
                    return self.invalid(
                        start,
                        "'{' must start a count: {n}, {n,}, {n,m} or {,m} (write \\{ for the character)",
                    )
                }
            }
        }
        let number = |part: &str| -> Result<Option<u32>, ()> {
            if part.is_empty() {
                return Ok(None);
            }
            match part.parse::<u32>() {
                Ok(n) if n <= MAX_COUNT => Ok(Some(n)),
                _ => Err(()),
            }
        };
        let parts: Vec<&str> = text.split(',').collect();
        let counts = match parts.as_slice() {
            [n] => number(n).map(|n| n.map(|n| (n, Some(n)))),
            [min, max] => number(min).and_then(|min| {
                number(max).map(|max| match (min, max) {
                    (None, None) => None,
                    (min, max) => Some((min.unwrap_or(0), max)),
                })
            }),
            _ => Ok(None),
        };
        match counts {
            Err(()) => self.invalid(start, &format!("a count can be at most {}", MAX_COUNT)),
            Ok(None) => self.invalid(
                start,
                "'{' must start a count: {n}, {n,}, {n,m} or {,m} (write \\{ for the character)",
            ),
            Ok(Some((min, Some(max)))) if max < min => {
                self.invalid(start, "in {n,m} n must not be larger than m")
            }
            Ok(Some((min, max))) => TokenType::Repeat { min, max },
        }
    }

    fn peek(&self) -> Option<char> {
        self.regex.chars().next_back()
    }

    fn peek_second(&self) -> Option<char> {
        self.regex.chars().rev().nth(1)
    }

    /// Why the last token is `Invalid`, and where the problem is (1-based)
    pub fn error(&self) -> Option<&(usize, String)> {
        self.error.as_ref()
    }

    /// The text of the last token, e.g. `{2,5}`
    pub fn token_text(&self) -> String {
        self.text
            .chars()
            .skip(self.token_position - 1)
            .take(self.position - self.token_position)
            .collect()
    }

    fn next_char(&mut self) -> Option<char> {
        let c = self.regex.pop()?;
        self.position += 1;
        Some(c)
    }

    /// Where the last token returned by `get_next_token` starts (1-based)
    pub fn token_position(&self) -> usize {
        self.token_position
    }

    /// The whole regex being scanned
    pub fn text(&self) -> &str {
        &self.text
    }
}

#[cfg(test)]
mod tests {
    use crate::scanner::Scanner;
    use crate::tokens::{Token, TokenType};

    #[test]
    fn scanner_concat_token() {
        let regex = "abc";
        let mut scanner = Scanner::new(regex.to_string());

        let token_a = Token::new(TokenType::Char, 'a');
        let token_b = Token::new(TokenType::Char, 'b');
        let token_c = Token::new(TokenType::Char, 'c');
        let token_eof = Token::new(TokenType::EOF, '\u{ff}');

        let result = scanner.get_next_token();
        assert_eq!(result, token_a);

        let result = scanner.get_next_token();
        assert_eq!(result, token_b);

        let result = scanner.get_next_token();
        assert_eq!(result, token_c);

        let result = scanner.get_next_token();
        assert_eq!(result, token_eof);
    }

    #[test]
    fn scanner_closure_tokens() {
        let regex = "a*b";
        let mut scanner = Scanner::new(regex.to_string());
        let token_a = Token::new(TokenType::Char, 'a');
        let token_star = Token::new(TokenType::Star, '*');
        let token_b = Token::new(TokenType::Char, 'b');
        let token_eof = Token::new(TokenType::EOF, '\u{ff}');

        let result = scanner.get_next_token();
        assert_eq!(result, token_a);

        let result = scanner.get_next_token();
        assert_eq!(result, token_star);

        let result = scanner.get_next_token();
        assert_eq!(result, token_b);

        let result = scanner.get_next_token();
        assert_eq!(result, token_eof);
    }

    #[test]
    fn scanner_group_and_union_tokens() {
        let regex = "a(b|a)";
        let mut scanner = Scanner::new(regex.to_string());
        let token_a = Token::new(TokenType::Char, 'a');
        let token_lparen = Token::new(TokenType::LeftParen, '(');
        let token_b = Token::new(TokenType::Char, 'b');
        let token_union = Token::new(TokenType::Union, '|');
        let token_rparen = Token::new(TokenType::RightParen, ')');
        let token_eof = Token::new(TokenType::EOF, '\u{ff}');

        let result = scanner.get_next_token();
        assert_eq!(result, token_a);

        let result = scanner.get_next_token();
        assert_eq!(result, token_lparen);

        let result = scanner.get_next_token();
        assert_eq!(result, token_b);

        let result = scanner.get_next_token();
        assert_eq!(result, token_union);

        let result = scanner.get_next_token();
        assert_eq!(result, token_a);

        let result = scanner.get_next_token();
        assert_eq!(result, token_rparen);

        let result = scanner.get_next_token();
        assert_eq!(result, token_eof);
    }

    #[test]
    fn token_positions() {
        // a \* ( b ) EOF
        let mut scanner = Scanner::new("a\\*(b)".to_string());
        let mut positions = Vec::new();
        loop {
            let token = scanner.get_next_token();
            positions.push(scanner.token_position());
            if token.type_ == TokenType::EOF {
                break;
            }
        }
        // the escape starts at its backslash; EOF is one past the end
        assert_eq!(positions, [1, 2, 4, 5, 6, 7]);
    }

    #[test]
    fn scanner_escaped_backslash() {
        let mut scanner = Scanner::new("\\\\".to_string());
        assert_eq!(scanner.get_next_token(), Token::new(TokenType::Char, '\\'));
        assert_eq!(
            scanner.get_next_token(),
            Token::new(TokenType::EOF, '\u{ff}')
        );
    }

    #[test]
    fn scanner_trailing_backslash() {
        let mut scanner = Scanner::new("a\\".to_string());
        assert_eq!(scanner.get_next_token(), Token::new(TokenType::Char, 'a'));
        assert_eq!(
            scanner.get_next_token(),
            Token::new(TokenType::Invalid, '\\')
        );
        assert_eq!(
            scanner.get_next_token(),
            Token::new(TokenType::EOF, '\u{ff}')
        );
    }

    use super::{Options, Syntax};
    use crate::charset::{Alphabet, CharSet};

    /// The token types of `regex` in the extended syntax, up to EOF
    fn extended(regex: &str) -> Vec<TokenType> {
        let mut scanner = Scanner::with_options(
            regex.to_string(),
            Options {
                syntax: Syntax::Extended,
                ..Options::default()
            },
        );
        let mut types = Vec::new();
        loop {
            let token = scanner.get_next_token();
            if token.type_ == TokenType::EOF {
                return types;
            }
            types.push(token.type_);
        }
    }

    fn set(chars: &str) -> CharSet {
        chars
            .chars()
            .fold(CharSet::empty(), |set, c| set.union(&CharSet::single(c)))
    }

    #[test]
    fn extended_operators() {
        use TokenType::*;
        assert_eq!(extended("a.+?*"), [Char, Dot, Plus, Question, Star]);
        // escaped, they are characters
        assert_eq!(extended("\\.\\+\\?\\[\\]\\{\\}"), vec![Char; 7]);
        // the classic syntax has none of them
        let mut scanner = Scanner::new(".+?[]{}".to_string());
        for _ in 0..7 {
            assert_eq!(scanner.get_next_token().type_, TokenType::Char);
        }
    }

    #[test]
    fn classes() {
        let class = |regex: &str| match extended(regex).as_slice() {
            [TokenType::Class(set, _)] => set.clone(),
            other => panic!("{}: {:?}", regex, other),
        };
        assert_eq!(class("[abc]"), set("abc"));
        assert_eq!(class("[a-c]"), set("abc"));
        assert_eq!(class("[a-cx]"), set("abcx"));
        assert_eq!(class("[^a]"), set("a").complement(Alphabet::Ascii));
        // ']' first and '-' at either end are characters
        assert_eq!(class("[]a]"), set("]a"));
        assert_eq!(class("[^]]"), set("]").complement(Alphabet::Ascii));
        assert_eq!(class("[-a]"), set("-a"));
        assert_eq!(class("[a-]"), set("a-"));
        // escapes
        assert_eq!(class("[\\]\\\\]"), set("]\\"));
        assert_eq!(class("[a\\-c]"), set("a-c"));
        // other operators are characters inside a class
        assert_eq!(class("[.*(|]"), set(".*(|"));
    }

    #[test]
    fn counts() {
        let count = |regex: &str| match extended(regex).as_slice() {
            [TokenType::Char, TokenType::Repeat { min, max }] => (*min, *max),
            other => panic!("{}: {:?}", regex, other),
        };
        assert_eq!(count("a{3}"), (3, Some(3)));
        assert_eq!(count("a{2,}"), (2, None));
        assert_eq!(count("a{2,5}"), (2, Some(5)));
        assert_eq!(count("a{,5}"), (0, Some(5)));
        assert_eq!(count("a{0}"), (0, Some(0)));
        assert_eq!(count("a{1000}"), (1000, Some(1000)));
    }

    #[test]
    fn extended_errors() {
        let error = |regex: &str| {
            let mut scanner = Scanner::with_options(
                regex.to_string(),
                Options {
                    syntax: Syntax::Extended,
                    ..Options::default()
                },
            );
            while scanner.get_next_token().type_ != TokenType::Invalid {}
            scanner.error().unwrap().clone()
        };
        assert_eq!(error("a[bc").1, "'[' is never closed");
        assert_eq!(error("a[bc").0, 2);
        assert_eq!(error("[a\\").1, "'[' is never closed");
        assert!(error("[z-a]").1.starts_with("a range"));
        assert!(error("a{x}").1.starts_with("'{' must start a count"));
        assert!(error("a{}").1.starts_with("'{' must start a count"));
        assert!(error("a{,}").1.starts_with("'{' must start a count"));
        assert!(error("a{1,2,3}").1.starts_with("'{' must start a count"));
        assert!(error("a{2").1.starts_with("'{' must start a count"));
        assert_eq!(error("a{1001}").1, "a count can be at most 1000");
        assert_eq!(error("a{99999999999}").1, "a count can be at most 1000");
        assert!(error("a{3,2}").1.contains("must not be larger"));
        assert!(error("a]").1.starts_with("']' has no matching '['"));
        assert!(error("a}").1.starts_with("'}' has no matching '{'"));
    }
}
