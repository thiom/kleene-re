use crate::ast::{Counter, Node};
use crate::nfa::NFA;
use crate::scanner::Scanner;
use crate::tokens::{Token, TokenType};

#[derive(Debug)]
pub struct Parser {
    scanner: Scanner,
    current_token: Token,
    /// How many parentheses are open at the current token
    depth: usize,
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
            depth: 0,
        };
        parser.advance();
        parser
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
            return Err("Parsing error. Check the syntax of the regular expression.".to_string());
        }
        self.advance();
        Ok(())
    }

    pub fn advance(&mut self) {
        self.current_token = self.scanner.get_next_token()
    }

    /// Corresponds to the production:
    /// <factor> -> '(' <subexpr> ')' | ASCII_CHAR
    fn factor(&mut self) -> Result<Node, String> {
        match self.current_token.type_ {
            TokenType::LeftParen => {
                if self.depth == Parser::MAX_DEPTH {
                    return Err(format!(
                        "Regular expression is nested too deeply (maximum {} levels of parentheses).",
                        Parser::MAX_DEPTH
                    ));
                }
                self.depth += 1;
                self.eat(TokenType::LeftParen)?;
                let node = self.subexpr()?;
                self.eat(TokenType::RightParen)?;
                self.depth -= 1;
                Ok(node)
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
    ///
    /// Any number of stars may follow a factor. (x*)* = x*, so repeated
    /// stars are collapsed into one Star node.
    fn star(&mut self) -> Result<Node, String> {
        let node = self.factor()?;
        if self.current_token.type_ != TokenType::Star {
            return Ok(node);
        }
        while self.current_token.type_ == TokenType::Star {
            self.eat(TokenType::Star)?;
        }
        Ok(Node::star(node))
    }

    /// Corresponds to the production:
    /// <seq> -> <subseq> | ''
    fn seq(&mut self) -> Result<Node, String> {
        match self.current_token.type_ {
            TokenType::LeftParen => self.subseq(),
            TokenType::Char => self.subseq(),
            _ => Ok(Node::empty()),
        }
    }

    /// Corresponds to the production:
    /// <subseq> -> <star>+
    fn subseq(&mut self) -> Result<Node, String> {
        let mut items = vec![self.star()?];
        while matches!(
            self.current_token.type_,
            TokenType::LeftParen | TokenType::Char
        ) {
            items.push(self.star()?);
        }
        Ok(Node::concat(items))
    }

    /// Corresponds to the production:
    /// <expr> -> <subexpr> EOF
    pub fn expr(&mut self) -> Result<NFA, String> {
        let node = self.subexpr()?;
        self.eat(TokenType::EOF)?;

        let mut counter = Counter::new();
        let fragment = node.to_fragment(&mut counter);
        Ok(fragment.to_nfa())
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
        //parser.eat(TokenType::Union);
        let node = parser.subexpr().unwrap();
        match node {
            Node::Union(_) => assert!(true),
            _ => assert!(false),
        }
    }

    #[test]
    fn subseq() {
        let regex = "ab".to_string();
        let scanner = Scanner::new(regex);
        let mut parser = Parser::new(scanner);
        let node = parser.subseq().unwrap();
        match node {
            Node::Concat(_) => assert!(true),
            _ => assert!(false),
        }
    }

    #[test]
    fn seq() {
        let regex = "a".to_string();
        let scanner = Scanner::new(regex);
        let mut parser = Parser::new(scanner);
        let node = parser.seq().unwrap();
        match node {
            Node::Character { character: _ } => assert!(true),
            _ => assert!(false),
        }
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
        let mut correct = false;
        match node {
            Node::Star { operand: _ } => correct = true,
            _ => assert!(false),
        }
        assert!(correct);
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
        match node {
            Node::Character { character: _ } => assert!(true),
            _ => assert!(false),
        }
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
