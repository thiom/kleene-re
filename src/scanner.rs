use crate::tokens::{Token, TokenType};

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
}

impl Scanner {
    pub fn new(regex: String) -> Self {
        Scanner {
            regex: regex.chars().rev().collect(),
            text: regex,
            position: 1,
            token_position: 1,
        }
    }

    pub fn get_next_token(&mut self) -> Token {
        self.token_position = self.position;
        match self.next_char() {
            Some(c) => match c {
                '\\' => match self.next_char() {
                    Some(escaped) => Token::new(TokenType::Char, escaped as u8),
                    None => Token::new(TokenType::Invalid, c as u8),
                },
                '|' => Token::new(TokenType::Union, c as u8),
                '*' => Token::new(TokenType::Star, c as u8),
                '(' => Token::new(TokenType::LeftParen, c as u8),
                ')' => Token::new(TokenType::RightParen, c as u8),
                _ => Token::new(TokenType::Char, c as u8),
            },
            None => Token::new(TokenType::EOF, 0xff),
        }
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

        let token_a = Token::new(TokenType::Char, 'a' as u8);
        let token_b = Token::new(TokenType::Char, 'b' as u8);
        let token_c = Token::new(TokenType::Char, 'c' as u8);
        let token_eof = Token::new(TokenType::EOF, 0xff);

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
        let token_a = Token::new(TokenType::Char, 'a' as u8);
        let token_star = Token::new(TokenType::Star, '*' as u8);
        let token_b = Token::new(TokenType::Char, 'b' as u8);
        let token_eof = Token::new(TokenType::EOF, 0xff);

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
        let token_a = Token::new(TokenType::Char, 'a' as u8);
        let token_lparen = Token::new(TokenType::LeftParen, '(' as u8);
        let token_b = Token::new(TokenType::Char, 'b' as u8);
        let token_union = Token::new(TokenType::Union, '|' as u8);
        let token_rparen = Token::new(TokenType::RightParen, ')' as u8);
        let token_eof = Token::new(TokenType::EOF, 0xff);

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
        assert_eq!(
            scanner.get_next_token(),
            Token::new(TokenType::Char, '\\' as u8)
        );
        assert_eq!(scanner.get_next_token(), Token::new(TokenType::EOF, 0xff));
    }

    #[test]
    fn scanner_trailing_backslash() {
        let mut scanner = Scanner::new("a\\".to_string());
        assert_eq!(
            scanner.get_next_token(),
            Token::new(TokenType::Char, 'a' as u8)
        );
        assert_eq!(
            scanner.get_next_token(),
            Token::new(TokenType::Invalid, '\\' as u8)
        );
        assert_eq!(scanner.get_next_token(), Token::new(TokenType::EOF, 0xff));
    }
}
