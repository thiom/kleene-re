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

/// How a regex is read and run. The default is the classic syntax,
/// whole-string matching, the ASCII alphabet and a cache of 100,000 DFA
/// states.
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Options {
    /// Which syntax to read
    pub syntax: Syntax,
    /// Match anywhere inside a string: the regex r stands for `.*r.*` (-S)
    pub search: bool,
    /// The characters strings are made of (-U for Unicode)
    pub alphabet: Alphabet,
    /// The most DFA states a `Regex` keeps cached while matching (default
    /// 100,000, about 100 MB at most). When the cache is full it is emptied and built again, so
    /// memory stays bounded in a long-running program; a small limit only
    /// costs speed, never correctness
    pub cache_limit: usize,
}

/// The default `Options::cache_limit`
pub const DEFAULT_CACHE_LIMIT: usize = 100_000;

impl Default for Options {
    fn default() -> Self {
        Options {
            syntax: Syntax::default(),
            search: false,
            alphabet: Alphabet::default(),
            cache_limit: DEFAULT_CACHE_LIMIT,
        }
    }
}
