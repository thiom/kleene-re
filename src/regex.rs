use crate::charset::{self, CharSet, ALL};
use crate::dfa::DFA;
use crate::parser::Parser;
use crate::scanner::{Scanner, Syntax};
use crate::tokens::TokenType;
use std::collections::BTreeSet;

/// A compiled regular expression: its NFA and the lazily built DFA that
/// matches strings against it.
///
/// ```
/// use kleene_re::Regex;
///
/// let regex = Regex::new("a(b|c)*").unwrap();
/// assert_eq!(regex.matches("abcb"), Ok(true));
/// assert_eq!(regex.matches("xab"), Ok(false)); // the whole string must match
/// ```
///
/// A `Regex` can be moved to another thread (`Send`) but not shared between
/// threads (`Sync`): matching fills its DFA cache. Give each thread its own.
pub struct Regex {
    dfa: DFA,
    /// The characters that need a column of their own when exploring the
    /// automaton. All the other characters behave the same in the regex
    /// (in the classic syntax: they lead straight to the dead state), so one
    /// of them stands for all
    alphabet: BTreeSet<u8>,
}

impl Regex {
    /// Compiles `regex` in the classic syntax: union `|`, concatenation,
    /// star `*`, grouping `( )` and `\\` escapes.
    ///
    /// Fails with a message (`Parsing error at position N: …` and a pointer
    /// into the regex) if the regex is not ASCII or not well formed.
    pub fn new(regex: &str) -> Result<Regex, String> {
        Regex::with_syntax(regex, Syntax::Classic)
    }

    /// Compiles `regex` in the given syntax.
    ///
    /// ```
    /// use kleene_re::{Regex, Syntax};
    ///
    /// let regex = Regex::with_syntax("[a-z]+[0-9]{2}", Syntax::Extended).unwrap();
    /// assert_eq!(regex.matches("abc42"), Ok(true));
    /// assert!(Regex::with_syntax("[a-z", Syntax::Extended).is_err());
    /// ```
    pub fn with_syntax(regex: &str, syntax: Syntax) -> Result<Regex, String> {
        Regex::with_options(regex, syntax, false)
    }

    /// Compiles `regex` in the given syntax; with `search`, it matches every
    /// string that contains a match somewhere (`.*regex.*`).
    ///
    /// ```
    /// use kleene_re::{Regex, Syntax};
    ///
    /// let regex = Regex::with_options("cat", Syntax::Classic, true).unwrap();
    /// assert_eq!(regex.matches("the cat sat"), Ok(true));
    /// ```
    pub fn with_options(regex: &str, syntax: Syntax, search: bool) -> Result<Regex, String> {
        if !regex.is_ascii() {
            return Err("Regex was not ascii".to_string());
        }
        let scanner = Scanner::with_syntax(regex.to_string(), syntax);
        let mut parser = Parser::new(scanner).searching(search);
        let nfa = parser.expr()?;
        // The regex parsed, so every Char token is a character of the
        // regex, and every class or dot stands for its characters
        // (a set, so each distinct one splits the groups only once). The
        // `.*` that searching adds tells no characters apart
        let sets: BTreeSet<CharSet> = Parser::new(Scanner::with_syntax(regex.to_string(), syntax))
            .tokens()
            .into_iter()
            .filter_map(|token| match token.type_ {
                TokenType::Char => Some(1 << token.value),
                TokenType::Class(set) => Some(set),
                TokenType::Dot => Some(ALL),
                _ => None,
            })
            .collect();
        let alphabet = charset::chars(ALL & !shared_column(&sets)).collect();
        Ok(Regex {
            dfa: nfa.to_dfa(),
            alphabet,
        })
    }

    /// The characters that need a column of their own (see `alphabet`)
    pub(crate) fn alphabet(&self) -> &BTreeSet<u8> {
        &self.alphabet
    }

    pub(crate) fn dfa(&self) -> &DFA {
        &self.dfa
    }

    /// Is `string` in the language of the regex? The whole string must
    /// match (unless the regex was compiled with `search`). Fails if the
    /// string is not ASCII.
    ///
    /// Matching takes time linear in the length of the string: DFA states
    /// are built the first time the input reaches them and then cached in
    /// the `Regex`, so later calls get faster.
    pub fn matches(&self, string: &str) -> Result<bool, String> {
        if !string.is_ascii() {
            return Err("Input string was not ascii".to_string());
        }
        let mut recognizer = self.dfa.recognizer();
        Ok(recognizer.accepts(string.as_bytes()))
    }
}

/// The characters that can share one column of the automaton, given the
/// character sets of the regex (single characters, classes, dots).
///
/// Two characters behave the same in the regex if every set contains both
/// or neither. Splitting ASCII by each set in turn gives these groups; the
/// group with NUL shares the column, unless another group is larger. In the
/// classic syntax that is every character the regex does not mention (NUL
/// cannot be typed in an argument); for `a.*` it is everything but `a`
fn shared_column<'a>(sets: impl IntoIterator<Item = &'a CharSet>) -> CharSet {
    let mut groups: Vec<CharSet> = vec![ALL];
    for &set in sets {
        groups = groups
            .into_iter()
            .flat_map(|group| [group & set, group & !set])
            .filter(|&group| group != 0)
            .collect();
    }
    let with_nul = groups
        .iter()
        .copied()
        .find(|&group| charset::contains(group, 0));
    let largest = groups
        .iter()
        .copied()
        .max_by_key(|group| group.count_ones());
    match (with_nul, largest) {
        (Some(nul), Some(large)) if large.count_ones() > nul.count_ones() => large,
        (Some(nul), _) => nul,
        (None, large) => large.unwrap_or(0),
    }
}

//grcov-excl-start

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::Parser;
    use rand::Rng;

    #[test]
    fn fails() {
        let regex = "(asd";
        let dfa = Regex::new(regex);
        assert!(!dfa.is_ok());
    }

    #[test]
    fn fails2() {
        let regex = "¥";
        let dfa = Regex::new(regex);
        assert!(!dfa.is_ok());
    }

    #[test]
    fn trailing_backslash_fails() {
        for regex in ["\\", "a\\", "(a|b)*\\", "a\\\\\\"] {
            assert!(Regex::new(regex).is_err(), "{}", regex);
        }
    }

    #[test]
    fn escaped_backslash() {
        let dfa = Regex::new("a\\\\").unwrap();
        assert!(dfa.matches("a\\").unwrap());
        assert!(!dfa.matches("a").unwrap());
    }

    /// Asserts that `regex` accepts every string in `accept` and rejects every
    /// string in `reject`
    fn check(regex: &str, accept: &[&str], reject: &[&str]) {
        let dfa = Regex::new(regex).unwrap();
        for s in accept {
            assert!(dfa.matches(s).unwrap(), "{} should accept {:?}", regex, s);
        }
        for s in reject {
            assert!(!dfa.matches(s).unwrap(), "{} should reject {:?}", regex, s);
        }
    }

    #[test]
    fn empty_group_is_epsilon() {
        check("()", &[""], &["\0", "a", " "]);
        check("(())", &[""], &["\0", "a"]);
        check("()()", &[""], &["\0", "\0\0"]);
    }

    #[test]
    fn empty_regex_is_epsilon() {
        check("", &[""], &["\0", "a"]);
    }

    #[test]
    fn star_of_empty_is_epsilon() {
        check("()*", &[""], &["\0", "a"]);
        check("(()*)*", &[""], &["\0", "a"]);
    }

    #[test]
    fn empty_side_of_union() {
        check("a|", &["a", ""], &["\0", "aa", "b"]);
        check("|a", &["a", ""], &["\0", "aa"]);
        check("(a|)b", &["ab", "b"], &["a", "\0b", ""]);
        check("(|)", &[""], &["\0"]);
    }

    #[test]
    fn empty_in_concatenation() {
        check("a()b", &["ab"], &["a\0b", "a", "b", ""]);
        check("()a", &["a"], &["\0a", ""]);
        check("a()", &["a"], &["a\0", ""]);
    }

    #[test]
    fn empty_inside_star() {
        check("(()|a)*", &["", "a", "aaa"], &["\0", "b"]);
        check("(a|())*b", &["b", "ab", "aaab"], &["", "a", "\0b"]);
    }

    #[test]
    fn optional_word() {
        check(
            "(Hello)( world|)!",
            &["Hello!", "Hello world!"],
            &["Hello", "Hello world", "Hello\0!"],
        );
        check(
            "(Hello)( world|()*)!",
            &["Hello!", "Hello world!"],
            &["Hello world world!"],
        );
    }

    #[test]
    fn repeated_stars() {
        check("a**", &["", "a", "aaa"], &["b", "ab"]);
        check("a***b", &["b", "ab", "aaab"], &["", "a", "ba"]);
        check("(ab)**", &["", "ab", "abab"], &["a", "aba"]);
        check("(a|b)**c", &["c", "abbac"], &["", "ab"]);
        check("()**", &[""], &["a"]);
    }

    #[test]
    fn stray_stars_still_fail() {
        for regex in ["*", "**", "*a", "(*)", "a|*", "(a)(*)"] {
            assert!(Regex::new(regex).is_err(), "{}", regex);
        }
    }

    #[test]
    fn large_regexes() {
        // Sizes stay well below the recursion limit of a 2 MB test thread;
        // larger regexes are covered by the release-build benchmark
        // long concatenation
        let word = "ab".repeat(200);
        check(&word, &[&word], &[&word[1..], "ab", ""]);
        // wide union: (a|b|...|z|a|b|...)
        let letters: Vec<String> = "abcdefghijklmnopqrstuvwxyz"
            .repeat(20)
            .chars()
            .map(|c| c.to_string())
            .collect();
        let union = format!("({})", letters.join("|"));
        check(&union, &["a", "z"], &["", "ab", "A"]);
        // many starred groups
        let groups = "(a|b|c)*d".repeat(100);
        check(
            &groups,
            &[&"d".repeat(100), &"abcd".repeat(100)],
            &[&"d".repeat(99), "e"],
        );
    }

    /// Regexes nested `depth` levels deep in the shapes that use the most
    /// stack: plain groups, stars, unions and concatenations
    fn nested(depth: usize) -> Vec<(String, String)> {
        let groups = format!("{}a{}", "(".repeat(depth), ")".repeat(depth));
        let mut stars = "a".to_string();
        let mut unions = "a".to_string();
        let mut concats = "a".to_string();
        for _ in 0..depth {
            stars = format!("({})*", stars);
            unions = format!("(b|{})", unions);
            concats = format!("(a{})", concats);
        }
        vec![
            (groups, "a".to_string()),
            (stars, "aaa".to_string()),
            (unions, "a".to_string()),
            (concats, "a".repeat(depth + 1)),
        ]
    }

    #[test]
    fn nesting_at_the_limit_works() {
        // MAX_DEPTH is chosen to fit a 1 MB stack in a debug build (the
        // Windows main thread); test threads have 2 MB, macOS/Linux main 8 MB
        for (regex, input) in nested(Parser::MAX_DEPTH) {
            let dfa = Regex::new(&regex).unwrap();
            assert!(dfa.matches(&input).unwrap(), "{}", &regex[..20]);
            assert!(!dfa.matches("c").unwrap());
        }
    }

    #[test]
    fn nesting_over_the_limit_is_an_error() {
        for (regex, _) in nested(Parser::MAX_DEPTH + 1) {
            let err = Regex::new(&regex).err().unwrap();
            assert!(err.contains("nested too deeply"), "{}", err);
        }
    }

    #[test]
    fn long_flat_regexes() {
        // A concatenation or union does not nest, so length is not limited
        let word = "ab".repeat(10_000);
        check(&word, &[&word], &[&word[1..], "ab"]);
        let letters: Vec<String> = "abcdefghijklmnopqrstuvwxyz"
            .repeat(800)
            .chars()
            .map(|c| c.to_string())
            .collect();
        check(&letters.join("|"), &["a", "z"], &["", "ab", "A"]);
    }

    #[test]
    fn fails3() {
        let regex = "asd";
        let dfa = Regex::new(regex).unwrap();
        let m = dfa.matches("¥");
        assert!(!m.is_ok());
    }

    #[test]
    fn basic_lowercase() {
        let regex = "aa(b|cc)*a";
        let dfa = Regex::new(regex).unwrap();
        let to_accept = vec!["aaa", "aaba", "aacca", "aabba", "aabbccbbbccbcca"];
        let to_reject = vec!["aa", "aabaa", "aaccca", "aabbac", "bbccbbbccbcca"];
        for s in to_accept {
            assert!(dfa.matches(s).unwrap());
        }
        for s in to_reject {
            assert!(!dfa.matches(s).unwrap());
        }
    }

    #[test]
    fn basic_upper_lower_case() {
        let regex = "(B|cc|GG)*A";
        let dfa = Regex::new(regex).unwrap();
        let to_accept = vec!["BA", "A", "ccGGA", "BBBA", "BBGGBBccA", "ccccccGGBGGA"];
        let to_reject = vec!["B", "", "AA", "cccA", "AB", "BcA", "BB", "BBBBBBB", "F"];
        for s in to_accept {
            assert!(dfa.matches(s).unwrap());
        }
        for s in to_reject {
            assert!(!dfa.matches(s).unwrap());
        }
    }

    #[test]
    fn random_lowercase() {
        let regex = "(a|b|c|d|e|f|g|h|i|j|k|l|m|n|o|p|q|r|s|t|u|v|w|x|y|z)*";
        let dfa = Regex::new(regex).unwrap();
        let mut to_accept = vec!["".to_string()];
        let mut rng = rand::thread_rng();
        let mut s_len = 10;
        while s_len < 1000 {
            let mut s = String::from("");
            for _ in 0..s_len {
                let c = rng.gen_range(97..123) as u8 as char;
                s.push(c.to_owned());
            }
            to_accept.push(s);
            s_len = s_len + 100;
        }
        for string in to_accept {
            assert!(dfa.matches(&string).unwrap());
        }
    }

    #[test]
    fn random_lower_upper_lower() {
        let mut regex = "".to_string();
        let lower = "(a|b|c|d|e|f|g|h|i|j|k|l|m|n|o|p|q|r|s|t|u|v|w|x|y|z)*".to_string();
        let upper = lower.to_uppercase();
        regex.push_str(&lower);
        regex.push_str(&upper);
        regex.push_str(&lower);
        let dfa = Regex::new(&regex).unwrap();
        let mut to_accept = vec!["".to_string()];
        let mut rng = rand::thread_rng();
        let mut s_len = 10;
        while s_len < 500 {
            let mut s = String::from("");
            for _ in 0..s_len {
                let c = rng.gen_range(97..123) as u8 as char;
                s.push(c.to_owned());
            }
            for _ in 0..s_len {
                let c = rng.gen_range(65..91) as u8 as char;
                s.push(c.to_owned());
            }
            for _ in 0..s_len {
                let c = rng.gen_range(97..123) as u8 as char;
                s.push(c.to_owned());
            }
            to_accept.push(s);
            s_len = s_len + 100;
        }
        for string in to_accept {
            assert!(dfa.matches(&string).unwrap());
        }
    }

    #[test]
    fn escape_characters() {
        let regex = "(\\*|\\(|\\)|\\|)*".to_string();
        let dfa = Regex::new(&regex).unwrap();
        let to_accept = vec!["***", "", "()", ")(", "|", "(|)*"];
        for s in to_accept {
            assert!(dfa.matches(s).unwrap());
        }
    }

    #[test]
    fn integers() {
        let regex = "(0|(-|()*)(1|2|3|4|5|6|7|8|9)(0|1|2|3|4|5|6|7|8|9)*)";
        let dfa = Regex::new(regex).unwrap();
        let to_accept = vec!["1", "0", "-1", "9999999", "123123123", "-123123123"];
        let to_reject = vec!["-0", "0.123", "", "asd", "01", "00", "007"];
        for s in to_accept {
            assert!(dfa.matches(s).unwrap());
        }
        for s in to_reject {
            assert!(!dfa.matches(s).unwrap());
        }
    }

    /// Like `check`, in the extended syntax
    fn check_extended(regex: &str, accept: &[&str], reject: &[&str]) {
        let dfa = Regex::with_syntax(regex, Syntax::Extended).unwrap();
        for s in accept {
            assert!(dfa.matches(s).unwrap(), "{} should accept {:?}", regex, s);
        }
        for s in reject {
            assert!(!dfa.matches(s).unwrap(), "{} should reject {:?}", regex, s);
        }
    }

    #[test]
    fn extended_classes() {
        check_extended(".", &["a", " ", "\x01", "\x7f", "."], &["", "ab"]);
        check_extended("[a-c]x", &["ax", "cx"], &["dx", "x", "a"]);
        check_extended("[^ab]", &["c", "\0", "^"], &["a", "b", ""]);
        check_extended("a\\.b", &["a.b"], &["axb"]);
        check_extended("[.]", &["."], &["a"]);
    }

    #[test]
    fn extended_repetition() {
        check_extended("a+", &["a", "aaaa"], &["", "b"]);
        check_extended("ab?c", &["ac", "abc"], &["abbc"]);
        check_extended("(ab)+", &["ab", "abab"], &["", "aba"]);
        check_extended("a{3}", &["aaa"], &["aa", "aaaa"]);
        check_extended("a{2,3}", &["aa", "aaa"], &["a", "aaaa"]);
        check_extended("a{2,}", &["aa", "aaaaaaa"], &["a"]);
        check_extended("a{,2}", &["", "a", "aa"], &["aaa"]);
        check_extended("a{0}b", &["b"], &["ab"]);
        // operators apply one after another: (a{2}){3} and (a?)+
        check_extended("a{2}{3}", &["aaaaaa"], &["aaaa", "aaaaaaaa"]);
        check_extended("a?+", &["", "a", "aaa"], &["b"]);
        check_extended("a+*", &["", "a", "aa"], &["b"]);
        check_extended("(a|b)+c{1,2}", &["ac", "babcc"], &["c", "accc"]);
    }

    #[test]
    fn extended_size_limit() {
        assert!(Regex::with_syntax("(a{1000}){10}", Syntax::Extended).is_ok());
        let error = Regex::with_syntax("(a{1000}){11}", Syntax::Extended)
            .err()
            .unwrap();
        assert!(
            error.contains("over 10000 positions (here 11000)"),
            "{}",
            error
        );
    }

    #[test]
    fn characters_that_behave_the_same_share_a_column() {
        let alphabet = |regex: &str, syntax| -> Vec<u8> {
            Regex::with_syntax(regex, syntax)
                .unwrap()
                .alphabet()
                .iter()
                .copied()
                .collect()
        };
        // classic: the characters of the regex
        assert_eq!(alphabet("b(a|c)*", Syntax::Classic), b"abc");
        // . does not tell any character apart
        assert_eq!(alphabet("a.*", Syntax::Extended), b"a");
        assert_eq!(alphabet(".", Syntax::Extended), b"");
        assert_eq!(alphabet("[^ab]x", Syntax::Extended), b"abx");
        // the printable characters outnumber the control characters, so the
        // control characters get the columns
        let control: Vec<u8> = (0..b' ').chain([0x7f]).collect();
        assert_eq!(alphabet("[ -~]*", Syntax::Extended), control);
        assert_eq!(
            shared_column(&[1 << b'a', ALL & !(1 << b'a')]),
            ALL & !(1 << b'a')
        );
    }

    #[test]
    fn search_matches_anywhere() {
        let search = |regex: &str, syntax| Regex::with_options(regex, syntax, true).unwrap();
        let ab = search("ab", Syntax::Classic);
        for s in ["ab", "xaby", "aab", "abab", "\x01ab\x7f"] {
            assert!(ab.matches(s).unwrap(), "{:?}", s);
        }
        for s in ["", "a", "ba", "a b"] {
            assert!(!ab.matches(s).unwrap(), "{:?}", s);
        }
        // a regex with ε matches every string
        assert!(search("a*", Syntax::Classic).matches("xyz").unwrap());
        assert!(search("[0-9]{3}", Syntax::Extended)
            .matches("tel 555 01")
            .unwrap());
        assert!(!search("[0-9]{3}", Syntax::Extended)
            .matches("tel 55 01")
            .unwrap());
        // the .* around the regex gives no character a column of its own
        assert_eq!(search("ab", Syntax::Classic).alphabet().len(), 2);
    }

    #[test]
    fn random_integers() {
        let regex = "(0|(-|()*)(1|2|3|4|5|6|7|8|9)(0|1|2|3|4|5|6|7|8|9)*)";
        let dfa = Regex::new(regex).unwrap();
        let mut rng = rand::thread_rng();
        for _ in 0..100 {
            let s = rng.gen_range(-999..999).to_string();
            assert!(dfa.matches(&s).unwrap());
        }
    }
}

//grcov-excl-stop
