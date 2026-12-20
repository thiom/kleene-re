//! How regexes are read: syntax, searching and alphabet

pub use crate::charset::Alphabet;

/// Which regex syntax to read
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Syntax {
    /// Union, concatenation, star and grouping only
    #[default]
    Classic,
    /// Also `.`, `[...]`, `+`, `?` and `{n,m}` (-E)
    Extended,
}

/// How a regex is read. The default is the classic syntax, whole-string
/// matching and the ASCII alphabet.
///
/// ```
/// use kleene_re::{Alphabet, Options, Regex, Syntax};
///
/// let options = Options {
///     syntax: Syntax::Extended,
///     alphabet: Alphabet::Unicode,
///     ..Options::default()
/// };
/// let regex = Regex::with_options("[äöå]+", options).unwrap();
/// assert_eq!(regex.matches("äö"), Ok(true));
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Options {
    /// Which syntax to read
    pub syntax: Syntax,
    /// Match anywhere inside a string: the regex r stands for `.*r.*` (-S)
    pub search: bool,
    /// The characters strings are made of (-U for Unicode)
    pub alphabet: Alphabet,
}
