use crate::charset::{self, Alphabet, CharSet};
use crate::dfa::DFA;
use crate::options::{Options, Syntax};
use crate::parser::Parser;
use crate::scanner::Scanner;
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
    /// The groups of characters that behave the same in the regex, the
    /// "other" group last (see `charset::groups`): the columns of its
    /// complete automaton
    groups: Vec<CharSet>,
    alphabet: Alphabet,
}

impl Regex {
    /// Compiles `regex` in the classic syntax: union `|`, concatenation,
    /// star `*`, grouping `( )` and `\\` escapes, over ASCII.
    ///
    /// Fails with a message (`Parsing error at position N: …` and a pointer
    /// into the regex) if the regex is not ASCII or not well formed.
    pub fn new(regex: &str) -> Result<Regex, String> {
        Regex::with_options(regex, Options::default())
    }

    /// Compiles `regex` in the given syntax, over ASCII.
    ///
    /// ```
    /// use kleene_re::{Regex, Syntax};
    ///
    /// let regex = Regex::with_syntax("[a-z]+[0-9]{2}", Syntax::Extended).unwrap();
    /// assert_eq!(regex.matches("abc42"), Ok(true));
    /// assert!(Regex::with_syntax("[a-z", Syntax::Extended).is_err());
    /// ```
    pub fn with_syntax(regex: &str, syntax: Syntax) -> Result<Regex, String> {
        Regex::with_options(
            regex,
            Options {
                syntax,
                ..Options::default()
            },
        )
    }

    /// Compiles `regex` with the given options: syntax, searching (match
    /// anywhere inside a string, `.*regex.*`) and alphabet.
    ///
    /// ```
    /// use kleene_re::{Options, Regex};
    ///
    /// let options = Options { search: true, ..Options::default() };
    /// let regex = Regex::with_options("cat", options).unwrap();
    /// assert_eq!(regex.matches("the cat sat"), Ok(true));
    /// ```
    pub fn with_options(regex: &str, options: Options) -> Result<Regex, String> {
        if !options.alphabet.allows(regex) {
            return Err("Regex was not ascii".to_string());
        }
        let mut parser = Parser::new(Scanner::with_options(regex.to_string(), options));
        let nfa = parser.expr()?;
        // The regex parsed, so every Char token is a character of the
        // regex, and every class or dot stands for its characters. The `.*`
        // that searching adds tells no characters apart
        // Characters are collected without duplicates first: a long regex
        // repeats the same few characters
        let mut characters = BTreeSet::new();
        let mut sets: Vec<CharSet> = Vec::new();
        for token in Parser::new(Scanner::with_options(regex.to_string(), options)).tokens() {
            match token.type_ {
                TokenType::Char => {
                    characters.insert(token.value);
                }
                TokenType::Class(set, _) => sets.push(set),
                TokenType::Dot => sets.push(CharSet::all(options.alphabet)),
                _ => {}
            }
        }
        sets.extend(characters.into_iter().map(CharSet::single));
        let mut dfa = nfa.to_dfa();
        dfa.set_limit(options.cache_limit);
        Ok(Regex {
            dfa,
            groups: charset::groups(&sets, options.alphabet),
            alphabet: options.alphabet,
        })
    }

    /// The groups of characters that behave the same, "other" last
    pub(crate) fn groups(&self) -> &[CharSet] {
        &self.groups
    }

    /// The alphabet the regex was compiled over
    pub fn alphabet(&self) -> Alphabet {
        self.alphabet
    }

    pub(crate) fn dfa(&self) -> &DFA {
        &self.dfa
    }

    /// How many DFA states are cached now, and how many times the cache has
    /// been emptied because it was full (see `Options::cache_limit`)
    pub fn cache_stats(&self) -> (usize, usize) {
        (self.dfa.cached_states(), self.dfa.cache_clears())
    }

    /// Is `string` in the language of the regex? The whole string must
    /// match (unless the regex was compiled with `search`). Fails if the
    /// string has characters outside the alphabet (for ASCII: if it is not
    /// ASCII).
    ///
    /// Matching takes time linear in the length of the string: DFA states
    /// are built the first time the input reaches them and then cached in
    /// the `Regex`, so later calls get faster.
    pub fn matches(&self, string: &str) -> Result<bool, String> {
        if !self.alphabet.allows(string) {
            return Err("Input string was not ascii".to_string());
        }
        let mut recognizer = self.dfa.recognizer();
        Ok(recognizer.accepts(string))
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
        let groups = |regex: &str, syntax| -> usize {
            Regex::with_syntax(regex, syntax).unwrap().groups().len()
        };
        // classic: one group per character, plus the rest
        assert_eq!(groups("b(a|c)*", Syntax::Classic), 4);
        // . tells no characters apart
        assert_eq!(groups("a.*", Syntax::Extended), 2);
        assert_eq!(groups(".", Syntax::Extended), 1);
        // a class is one group, however many characters it has: here
        // a-w and y-z together, x, and the rest
        assert_eq!(groups("[a-z]+x?", Syntax::Extended), 3);
    }

    #[test]
    fn search_matches_anywhere() {
        let search = |regex: &str, syntax| {
            let options = Options {
                syntax,
                search: true,
                ..Options::default()
            };
            Regex::with_options(regex, options).unwrap()
        };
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
        assert_eq!(search("ab", Syntax::Classic).groups().len(), 3);
    }

    fn unicode(regex: &str, syntax: Syntax) -> Regex {
        let options = Options {
            syntax,
            alphabet: Alphabet::Unicode,
            ..Options::default()
        };
        Regex::with_options(regex, options).unwrap()
    }

    #[test]
    fn unicode_regexes_and_strings() {
        // ASCII is the default: other characters are refused
        assert!(Regex::new("ä").is_err());
        assert!(Regex::new("a").unwrap().matches("ä").is_err());

        let finnish = unicode("(ä|ö)*y", Syntax::Classic);
        assert_eq!(finnish.matches("äöäy"), Ok(true));
        assert_eq!(finnish.matches("aoy"), Ok(false));
        let any = unicode(".", Syntax::Extended);
        for s in ["a", "ä", "日", "😀", "\u{10ffff}"] {
            assert_eq!(any.matches(s), Ok(true), "{:?}", s);
        }
        assert_eq!(any.matches("日本"), Ok(false));
        let greek = unicode("[α-ω]+", Syntax::Extended);
        assert_eq!(greek.matches("λόγος"), Ok(false)); // ό is not in α-ω
        assert_eq!(greek.matches("λογος"), Ok(true));
        assert_eq!(unicode("[^ä]", Syntax::Extended).matches("ö"), Ok(true));
        // escapes work on any character
        assert_eq!(unicode("\\ä", Syntax::Classic).matches("ä"), Ok(true));
    }

    #[test]
    fn unicode_errors_point_at_characters_not_bytes() {
        let options = Options {
            alphabet: Alphabet::Unicode,
            ..Options::default()
        };
        let error = Regex::with_options("ää|*", options).err().unwrap();
        assert_eq!(
            error,
            "Parsing error at position 4: '*' has nothing to repeat\n  ää|*\n     ^"
        );
    }

    fn limited(regex: &str, cache_limit: usize) -> Regex {
        let options = Options {
            cache_limit,
            ..Options::default()
        };
        Regex::with_options(regex, options).unwrap()
    }

    #[test]
    fn a_small_cache_gives_the_same_answers() {
        use rand::{Rng, SeedableRng};
        let mut rng = rand::rngs::StdRng::seed_from_u64(34);
        // "the 8th character from the end is a": 256 DFA states
        let regex = format!("(a|b)*a{}", "(a|b)".repeat(7));
        let (full, small) = (limited(&regex, 1_000_000), limited(&regex, 10));
        for _ in 0..300 {
            let input: String = (0..rng.gen_range(0..60))
                .map(|_| if rng.gen_bool(0.5) { 'a' } else { 'b' })
                .collect();
            assert_eq!(small.matches(&input), full.matches(&input), "{}", input);
            assert!(small.cache_stats().0 <= 10);
        }
        assert!(small.cache_stats().1 > 0, "the small cache was emptied");
        assert!(full.cache_stats().0 > 200);
        assert_eq!(full.cache_stats().1, 0);
    }

    #[test]
    fn the_cache_stays_bounded_on_long_input() {
        let regex = limited(&format!("(a|b)*a{}", "(a|b)".repeat(11)), 100);
        // pseudo-random a's and b's reach far more than 100 of the 4,096
        // DFA states
        use rand::{Rng, SeedableRng};
        let mut rng = rand::rngs::StdRng::seed_from_u64(35);
        let input: String = (0..20_000)
            .map(|_| if rng.gen_bool(0.5) { 'a' } else { 'b' })
            .collect();
        regex.matches(&input).unwrap();
        let (cached, clears) = regex.cache_stats();
        assert!(cached <= 100 && clears > 0, "{} {}", cached, clears);
    }

    #[test]
    fn many_different_characters_also_fill_the_cache() {
        // one state, but a transition for every character seen
        let options = Options {
            syntax: Syntax::Extended,
            alphabet: Alphabet::Unicode,
            cache_limit: 2,
            ..Options::default()
        };
        let any = Regex::with_options(".*", options).unwrap();
        let input: String = ('\u{100}'..'\u{2000}').collect();
        assert_eq!(any.matches(&input), Ok(true));
        assert!(any.cache_stats().1 > 0);
    }

    #[test]
    fn the_automaton_is_complete_after_the_cache_was_emptied() {
        let regex = format!("(a|b)*a{}", "(a|b)".repeat(5));
        let small = limited(&regex, 3);
        small.matches("abababbbabababaaaab").unwrap();
        assert!(small.cache_stats().1 > 0);
        let fresh = Regex::new(&regex).unwrap();
        assert_eq!(
            crate::automaton::Automaton::new(&small).minimized(),
            crate::automaton::Automaton::new(&fresh).minimized()
        );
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
