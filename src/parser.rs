use crate::ast::{Counter, Node, MAX_SIZE};
use crate::charset::ALL;
use crate::nfa::NFA;
use crate::nfa_fragment::NFAFragment;
use crate::scanner::Scanner;
use crate::tokens::{Token, TokenType};

#[derive(Debug)]
pub struct Parser {
    scanner: Scanner,
    current_token: Token,
    /// Where `current_token` starts in the regex (1-based)
    current_position: usize,
    /// Positions of the parentheses that are open at the current token;
    /// its length is the nesting depth
    open_parens: Vec<usize>,
    /// Match anywhere inside a string (-S): the regex r stands for Σ*rΣ*
    search: bool,
}

/// Parses the regular expression by asking tokens from the scanner one by one
/// and constructs and abstract syntax tree (AST). Also converts the AST into
/// NFA at the end and returns it.
///
/// Corresponds to the following context-free grammar (CFG)
///
/// <expr>    ->  <subexpr> EOF
/// <subexpr> ->  <seq> ( '|' <seq> )*
/// <seq>     ->  <subseq> | ''
/// <subseq>  ->  <star>+
/// <star>    ->  <factor> '*'*
/// <factor>  ->  '(' <subexpr> ')' | ASCII_CHAR
///
/// The extended syntax (-E) adds two kinds of factor and three postfix
/// operators, which are written out with the basic operators as they are
/// parsed (`Node::repeat`):
///
/// <star>    ->  <factor> ( '*' | '+' | '?' | '{' n,m '}' )*
/// <factor>  ->  ... | '.' | '[' CLASS ']'
///
/// Repetition (`*`, `+` above) is parsed with loops, so only parentheses make
/// the parser recurse. Their nesting is limited to `MAX_DEPTH` levels to keep
/// the parser and the AST within the stack.

impl Parser {
    /// Maximum nesting of parentheses
    pub const MAX_DEPTH: usize = 200;

    pub fn new(scanner: Scanner) -> Self {
        let mut parser = Parser {
            scanner,
            current_token: Token::new(TokenType::NoOp, 0x00),
            current_position: 1,
            open_parens: Vec::new(),
            search: false,
        };
        parser.advance();
        parser
    }

    /// With `search`, the regex r is built as `.*r.*`: a string is in the
    /// language if some part of it matches r
    pub fn searching(mut self, search: bool) -> Self {
        self.search = search;
        self
    }

    /// Reads the rest of the regex and returns its tokens (for `-t`)
    /// EOF only marks the end and is not included
    pub fn tokens(&mut self) -> Vec<Token> {
        let mut tokens = Vec::new();
        while self.current_token.type_ != TokenType::EOF {
            tokens.push(self.current_token.clone());
            self.advance();
        }
        tokens
    }

    /// Consumes a token and proceeds to the next one
    pub fn eat(&mut self, token: TokenType) -> Result<(), String> {
        if self.current_token.type_ != token {
            return Err(self.syntax_error());
        }
        self.advance();
        Ok(())
    }

    pub fn advance(&mut self) {
        self.current_token = self.scanner.get_next_token();
        self.current_position = self.scanner.token_position();
    }

    /// Explains why the current token cannot be accepted.
    ///
    /// The grammar only ever gets stuck at a token that ends a sequence:
    /// a `*` with nothing before it, a `)`, a trailing `\` (`Invalid`) or the
    /// end of the regex while a `(` is still open.
    fn syntax_error(&self) -> String {
        let (position, cause) = match self.current_token.type_ {
            TokenType::Star | TokenType::Plus | TokenType::Question | TokenType::Repeat { .. } => (
                self.current_position,
                format!("'{}' has nothing to repeat", self.scanner.token_text()),
            ),
            TokenType::RightParen => (self.current_position, "')' has no matching '('".to_string()),
            TokenType::Invalid => match self.scanner.error() {
                Some((position, cause)) => (*position, cause.clone()),
                None => (self.current_position, "invalid character".to_string()),
            },
            TokenType::EOF => match self.open_parens.last() {
                Some(&open) => (open, "'(' is never closed".to_string()),
                None => (
                    self.current_position,
                    "unexpected end of the regex".to_string(),
                ),
            },
            _ => (self.current_position, "unexpected character".to_string()),
        };
        format!(
            "Parsing error at position {}: {}\n{}",
            position,
            cause,
            pointer(self.scanner.text(), position)
        )
    }

    /// Corresponds to the production:
    /// <factor> -> '(' <subexpr> ')' | ASCII_CHAR
    fn factor(&mut self) -> Result<Node, String> {
        match self.current_token.type_ {
            TokenType::LeftParen => {
                if self.open_parens.len() == Parser::MAX_DEPTH {
                    return Err(format!(
                        "Regular expression is nested too deeply (maximum {} levels of parentheses).",
                        Parser::MAX_DEPTH
                    ));
                }
                self.open_parens.push(self.current_position);
                self.eat(TokenType::LeftParen)?;
                let node = self.subexpr()?;
                self.eat(TokenType::RightParen)?;
                self.open_parens.pop();
                Ok(node)
            }
            TokenType::Dot => {
                self.advance();
                Ok(Node::Class(ALL))
            }
            TokenType::Class(set) => {
                self.advance();
                Ok(Node::Class(set))
            }
            _ => {
                let node = Node::character(self.current_token.value);
                self.eat(TokenType::Char)?;
                Ok(node)
            }
        }
    }

    /// Corresponds to the production:
    /// <star> -> <factor> '*'*
    /// (with -E: <star> -> <factor> ( '*' | '+' | '?' | '{' n,m '}' )*)
    ///
    /// Any number of stars may follow a factor. (x*)* = x*, so repeated
    /// stars are collapsed into one Star node. The extended operators are
    /// applied one after another, from left to right
    fn star(&mut self) -> Result<Node, String> {
        let mut node = self.factor()?;
        let mut last_was_star = false;
        loop {
            let (min, max) = match self.current_token.type_ {
                TokenType::Star => {
                    if !last_was_star {
                        node = Node::star(node);
                    }
                    last_was_star = true;
                    self.advance();
                    continue;
                }
                TokenType::Plus => (1, None),
                TokenType::Question => (0, Some(1)),
                TokenType::Repeat { min, max } => (min, max),
                _ => return Ok(node),
            };
            last_was_star = false;
            node = node.repeat(min, max).map_err(|size| {
                format!(
                    "Parsing error at position {}: written out, the regex would have over {} \
                     positions (here {}): use smaller counts\n{}",
                    self.current_position,
                    MAX_SIZE,
                    size,
                    pointer(self.scanner.text(), self.current_position)
                )
            })?;
            self.advance();
        }
    }

    /// Corresponds to the production:
    /// <seq> -> <subseq> | ''
    fn seq(&mut self) -> Result<Node, String> {
        match self.current_token.type_ {
            TokenType::LeftParen | TokenType::Char | TokenType::Dot | TokenType::Class(_) => {
                self.subseq()
            }
            _ => Ok(Node::empty()),
        }
    }

    /// Corresponds to the production:
    /// <subseq> -> <star>+
    fn subseq(&mut self) -> Result<Node, String> {
        let mut items = vec![self.star()?];
        while matches!(
            self.current_token.type_,
            TokenType::LeftParen | TokenType::Char | TokenType::Dot | TokenType::Class(_)
        ) {
            items.push(self.star()?);
        }
        Ok(Node::concat(items))
    }

    /// Corresponds to the production:
    /// <expr> -> <subexpr> EOF
    pub fn expr(&mut self) -> Result<NFA, String> {
        Ok(self.fragment()?.to_nfa())
    }

    /// Like `expr`, but stops before the NFA is finished: the fragment still
    /// has its transition table in the open, which `--graph nfa` draws
    pub fn fragment(&mut self) -> Result<NFAFragment, String> {
        let mut node = self.subexpr()?;
        self.eat(TokenType::EOF)?;
        if self.search {
            let anything = || Node::star(Node::Class(ALL));
            node = Node::concat(vec![anything(), node, anything()]);
        }

        let mut counter = Counter::new();
        Ok(node.to_fragment(&mut counter))
    }

    /// Corresponds to the production:
    /// <subexpr> -> <seq> ( '|' <seq> )*
    fn subexpr(&mut self) -> Result<Node, String> {
        let mut alternatives = vec![self.seq()?];
        while self.current_token.type_ == TokenType::Union {
            self.eat(TokenType::Union)?;
            alternatives.push(self.seq()?);
        }
        Ok(Node::union(alternatives))
    }
}

/// Two lines showing `position` (1-based) in `text`: the text, and a `^`
/// under the position. A long text is cut to about 60 characters around the
/// position, with `...` where it was cut.
fn pointer(text: &str, position: usize) -> String {
    const CONTEXT: usize = 30;
    let index = position - 1; // may be text.len(), one past the end
    let start = index.saturating_sub(CONTEXT);
    let end = (index + CONTEXT).min(text.len());
    let prefix = if start > 0 { "..." } else { "" };
    let suffix = if end < text.len() { "..." } else { "" };
    format!(
        "  {}{}{}\n  {}^",
        prefix,
        &text[start..end],
        suffix,
        " ".repeat(prefix.len() + index - start)
    )
}

//grcov-excl-start

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::Node;
    use crate::scanner::Scanner;
    use crate::tokens::TokenType;

    #[test]
    fn expr() {
        let regex = "(b|a)*".to_string();
        let scanner = Scanner::new(regex);
        let mut parser = Parser::new(scanner);
        let nfa = parser.expr();
        assert!(nfa.is_ok());
    }

    #[test]
    fn subexpr() {
        let regex = "b|c".to_string();
        let scanner = Scanner::new(regex);
        let mut parser = Parser::new(scanner);
        let node = parser.subexpr().unwrap();
        match node {
            Node::Union(alternatives) => assert!(matches!(
                alternatives.as_slice(),
                [
                    Node::Character { character: b'b' },
                    Node::Character { character: b'c' }
                ]
            )),
            other => panic!("expected a union, got {:?}", other),
        }
    }

    #[test]
    fn subseq() {
        let regex = "ab".to_string();
        let scanner = Scanner::new(regex);
        let mut parser = Parser::new(scanner);
        let node = parser.subseq().unwrap();
        match node {
            Node::Concat(items) => assert!(matches!(
                items.as_slice(),
                [
                    Node::Character { character: b'a' },
                    Node::Character { character: b'b' }
                ]
            )),
            other => panic!("expected a concatenation, got {:?}", other),
        }
    }

    #[test]
    fn seq() {
        let regex = "a".to_string();
        let scanner = Scanner::new(regex);
        let mut parser = Parser::new(scanner);
        let node = parser.seq().unwrap();
        assert!(
            matches!(node, Node::Character { character: b'a' }),
            "{:?}",
            node
        );
    }

    #[test]
    fn seq_empty() {
        for regex in ["", ")", "|a"] {
            let scanner = Scanner::new(regex.to_string());
            let mut parser = Parser::new(scanner);
            let node = parser.seq().unwrap();
            assert!(matches!(node, Node::Empty), "{:?}", regex);
        }
    }

    #[test]
    fn star() {
        let regex = "c*".to_string();
        let scanner = Scanner::new(regex);
        let mut parser = Parser::new(scanner);
        let node = parser.star().unwrap();
        match node {
            Node::Star { operand } => {
                assert!(matches!(*operand, Node::Character { character: b'c' }))
            }
            other => panic!("expected a star, got {:?}", other),
        }
    }

    #[test]
    fn repeated_stars_collapse_into_one() {
        for regex in ["c**", "c***"] {
            let scanner = Scanner::new(regex.to_string());
            let mut parser = Parser::new(scanner);
            let node = parser.star().unwrap();
            match node {
                Node::Star { operand } => {
                    assert!(matches!(*operand, Node::Character { character: b'c' }))
                }
                _ => panic!("{} should parse to Star(Character)", regex),
            }
            assert_eq!(parser.current_token.type_, TokenType::EOF);
        }
    }

    #[test]
    fn factor() {
        let regex = "a|b".to_string();
        let scanner = Scanner::new(regex);
        let mut parser = Parser::new(scanner);
        let node = parser.factor().unwrap();
        assert!(
            matches!(node, Node::Character { character: b'a' }),
            "{:?}",
            node
        );
        // factor() reads only the 'a' and stops at the '|'
        assert_eq!(parser.current_token.type_, TokenType::Union);
    }

    #[test]
    fn tokens() {
        let scanner = Scanner::new("a(b|c)*".to_string());
        let mut parser = Parser::new(scanner);
        let types: Vec<TokenType> = parser.tokens().iter().map(|t| t.type_).collect();
        assert_eq!(
            types,
            [
                TokenType::Char,
                TokenType::LeftParen,
                TokenType::Char,
                TokenType::Union,
                TokenType::Char,
                TokenType::RightParen,
                TokenType::Star,
            ]
        );
    }

    /// The first line of the error `expr()` gives for `regex`
    fn error(regex: &str) -> String {
        let mut parser = Parser::new(Scanner::new(regex.to_string()));
        let message = parser.expr().err().expect("should be an error");
        message.lines().next().unwrap().to_string()
    }

    #[test]
    fn error_causes_and_positions() {
        let cases = [
            ("(a", "at position 1: '(' is never closed"),
            ("((a)", "at position 1: '(' is never closed"),
            ("(a|(b)", "at position 1: '(' is never closed"),
            ("a(b(c)", "at position 2: '(' is never closed"),
            ("*", "at position 1: '*' has nothing to repeat"),
            ("a|*b", "at position 3: '*' has nothing to repeat"),
            ("(*)", "at position 2: '*' has nothing to repeat"),
            ("ab)c", "at position 3: ')' has no matching '('"),
            ("(a))", "at position 4: ')' has no matching '('"),
            (
                "a\\",
                "at position 2: '\\' at the end of the regex has nothing to escape",
            ),
            ("\\*\\", "at position 3: '\\' at the end"),
        ];
        for (regex, expected) in cases {
            let message = error(regex);
            assert!(message.starts_with("Parsing error "), "{}", message);
            assert!(message.contains(expected), "{}: {}", regex, message);
        }
    }

    #[test]
    fn error_points_at_the_position() {
        let mut parser = Parser::new(Scanner::new("a|*b".to_string()));
        let message = parser.expr().err().unwrap();
        assert_eq!(
            message,
            "Parsing error at position 3: '*' has nothing to repeat\n  a|*b\n    ^"
        );
    }

    #[test]
    fn pointer_cuts_long_text() {
        let text = format!("{}){}", "x".repeat(100), "y".repeat(100));
        let lines: Vec<String> = pointer(&text, 101).lines().map(String::from).collect();
        assert!(lines[0].starts_with("  ...x") && lines[0].ends_with("y..."));
        assert!(lines[0].len() < 70);
        // the caret is under the ')'
        let caret = lines[1].find('^').unwrap();
        assert_eq!(&lines[0][caret..caret + 1], ")");
        // at the very end (EOF) there is nothing to cut after
        assert_eq!(pointer("(a", 3), "  (a\n    ^");
    }

    #[test]
    fn tokens_of_empty_regex() {
        let mut parser = Parser::new(Scanner::new(String::new()));
        assert!(parser.tokens().is_empty());
    }

    #[test]
    fn eat_and_advance() {
        let regex = "a|b".to_string();
        let scanner = Scanner::new(regex);
        let mut parser = Parser::new(scanner);

        assert_eq!(parser.current_token.type_, TokenType::Char);
        parser.advance();
        assert_eq!(parser.current_token.type_, TokenType::Union);
        assert!(parser.eat(TokenType::Union).is_ok());
        assert_eq!(parser.current_token.type_, TokenType::Char);
    }
}
//grcov-excl-stop
