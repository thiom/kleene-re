use crate::dfa::DFA;
use crate::parser::Parser;
use crate::scanner::Scanner;
use crate::tokens::TokenType;
use std::collections::BTreeSet;

pub struct Regex {
    dfa: DFA,
    /// The characters that appear in the regex. Any other character leads
    /// straight to the dead state, so these are the only ones that matter
    /// when exploring the automaton
    alphabet: BTreeSet<u8>,
}

impl Regex {
    pub fn new(regex: &str) -> Result<Regex, String> {
        if !regex.is_ascii() {
            return Err("Regex was not ascii".to_string());
        }
        let scanner = Scanner::new(regex.to_string());
        let mut parser = Parser::new(scanner);
        let nfa = parser.expr()?;
        // The regex parsed, so every Char token is a character of the regex
        let alphabet = Parser::new(Scanner::new(regex.to_string()))
            .tokens()
            .into_iter()
            .filter(|token| token.type_ == TokenType::Char)
            .map(|token| token.value)
            .collect();
        Ok(Regex {
            dfa: nfa.to_dfa(),
            alphabet,
        })
    }

    /// The characters that appear in the regex
    pub fn alphabet(&self) -> &BTreeSet<u8> {
        &self.alphabet
    }

    pub(crate) fn dfa(&self) -> &DFA {
        &self.dfa
    }

    /// Tries to recognize the input string against the DFA
    pub fn matches(&self, string: &str) -> Result<bool, String> {
        if !string.is_ascii() {
            return Err("Input string was not ascii".to_string());
        }
        let mut recognizer = self.dfa.recognizer();
        Ok(recognizer.accepts(string.as_bytes()))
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
