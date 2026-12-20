#![warn(missing_docs)]
//! `kleene-re`: regular expressions in the sense of formal language theory.
//!
//! A regex is compiled through a classic interpreter pipeline: scanner,
//! recursive-descent parser, abstract syntax tree, Thompson NFA, and a DFA
//! built lazily by the subset construction. On top of matching, the crate
//! answers questions about the *languages* regexes describe: equivalence,
//! listing and counting strings, combining languages, minimising, drawing,
//! and turning an automaton back into a regex.
//!
//! # Matching
//!
//! ```
//! use kleene_re::{Regex, Syntax};
//!
//! // The classic syntax: | * ( ) and \ escapes. The whole string must match
//! let regex = Regex::new("(a|b)*abb").unwrap();
//! assert_eq!(regex.matches("babb"), Ok(true));
//! assert_eq!(regex.matches("abba"), Ok(false));
//!
//! // The extended syntax adds . [a-z] [^ab] + ? {n,m}
//! let word = Regex::with_syntax("[a-z]+", Syntax::Extended).unwrap();
//! assert_eq!(word.matches("kleene"), Ok(true));
//! ```
//!
//! # Languages
//!
//! An [`Automaton`] is the complete DFA of a regex, over all ASCII
//! characters. The functions in [`language`], [`graph`] and [`to_regex`]
//! work on it.
//!
//! ```
//! use kleene_re::{language, to_regex, Automaton, Combine, Regex, Syntax};
//!
//! let all = Automaton::new(&Regex::new("(a|b)*").unwrap());
//! let with_aa = Automaton::new(&Regex::new("(a|b)*aa(a|b)*").unwrap());
//! // strings of a's and b's without "aa"
//! let no_aa = all.product(&with_aa, Combine::Minus);
//!
//! assert_eq!(language::shortest_strings(&no_aa, 4), ["", "a", "b", "ab"]);
//! assert_eq!(language::count_strings(&no_aa, 10).to_string(), "144");
//! assert_eq!(
//!     to_regex::to_regex(&no_aa, Syntax::Classic).unwrap(),
//!     "(b|ab)*(a|)"
//! );
//!
//! // equivalence, with the shortest string that tells two languages apart
//! let other = Automaton::new(&Regex::new("(b|ab)*").unwrap());
//! let difference = language::shortest_difference(&no_aa, &other).unwrap();
//! assert_eq!(difference.string, "a");
//! assert!(difference.accepted_by_first);
//! ```
//!
//! The alphabet is ASCII by default: regexes and strings with other
//! characters are rejected with an error. With [`Alphabet::Unicode`] (in
//! [`Options`]) strings are made of any Unicode characters, and `.`,
//! `[^…]` and complements are taken over all of them.

mod ast;
mod automaton;
mod charset;
mod dfa;
pub mod graph;
pub mod language;
mod natural;
mod nfa;
mod nfa_fragment;
mod options;
mod parser;
mod regex;
mod scanner;
pub mod to_regex;
mod tokens;

pub use crate::automaton::{Automaton, Combine};
pub use crate::charset::CharSet;
pub use crate::natural::Natural;
pub use crate::options::{Alphabet, Options, Syntax};
pub use crate::regex::Regex;
pub use crate::tokens::{Token, TokenType};

/// The deepest nesting of parentheses a regex may have
pub const MAX_DEPTH: usize = parser::Parser::MAX_DEPTH;

/// The tokens of `regex`, as the scanner reads them, up to the end or to the
/// first invalid one (for `kleene-re -t`).
///
/// ```
/// use kleene_re::{tokens, Options};
///
/// let shown: Vec<String> = tokens("a*", Options::default())
///     .iter()
///     .map(|token| token.to_string())
///     .collect();
/// assert_eq!(shown, ["Token(Char, a)", "Token(Star, *)"]);
/// ```
pub fn tokens(regex: &str, options: Options) -> Vec<Token> {
    parser::Parser::new(scanner::Scanner::with_options(regex.to_string(), options)).tokens()
}
