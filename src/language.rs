//! Operations on languages, built on their complete DFAs (`Automaton`)

use crate::automaton::Automaton;
use std::collections::{HashMap, VecDeque};

/// The order in which characters are tried and listed: printable characters
/// (space to `~`) in ASCII order first, then control characters. Plain
/// ASCII order would start every list of a complement with a NUL character.
pub fn display_key(character: u8) -> u16 {
    if (0x20..=0x7e).contains(&character) {
        character as u16
    } else {
        0x100 + character as u16
    }
}

/// Every (character, column) of `automaton`, in display order
fn characters_in_display_order(automaton: &Automaton) -> Vec<(u8, usize)> {
    let mut characters: Vec<(u8, usize)> =
        (0..128u8).map(|c| (c, automaton.column_of(c))).collect();
    characters.sort_by_key(|&(c, _)| display_key(c));
    characters
}

/// The first `limit` strings of the language, shortest first and in display
/// order (see `display_key`) among strings of the same length. Returns fewer
/// if the language is finite and has fewer strings.
///
/// For each length L, the states that accept in exactly L steps tell
/// whether the language has a string of length L at all, and guide a walk
/// that lists exactly those strings without trying dead ends. The work is
/// therefore proportional to what is printed, even when the shortest
/// strings are long, as in `(a|b)*aaaaaaaaaa`.
pub fn shortest_strings(automaton: &Automaton, limit: usize) -> Vec<String> {
    let mut found = Vec::new();
    if limit == 0 || !automaton.live()[Automaton::START] {
        return found;
    }
    // A finite language has no string longer than the number of states:
    // a longer path would repeat a state, i.e. contain a cycle
    let max_length = if automaton.is_infinite() {
        usize::MAX
    } else {
        automaton.len()
    };
    let characters = characters_in_display_order(automaton);
    // accepts_in[k][state]: from `state`, an accepting state is reached in
    // exactly k steps
    let mut accepts_in = vec![automaton.accepting.clone()];
    let mut length = 0;
    loop {
        if accepts_in[length][Automaton::START] {
            list_strings_of_length(
                automaton,
                &characters,
                &accepts_in,
                length,
                limit,
                &mut found,
            );
            if found.len() == limit {
                break;
            }
        }
        if length >= max_length {
            break;
        }
        let next = automaton.accept_in_one_more_step(&accepts_in[length]);
        accepts_in.push(next);
        length += 1;
    }
    found
}

/// Adds the strings of exactly `length` characters in the language to
/// `found`, in display order, until there are `limit` strings. Only steps
/// that can still end in an accepting state after the remaining characters
/// are taken, so every branch produces at least one string.
fn list_strings_of_length(
    automaton: &Automaton,
    characters: &[(u8, usize)],
    accepts_in: &[Vec<bool>],
    length: usize,
    limit: usize,
    found: &mut Vec<String>,
) {
    // Depth-first with an explicit stack (strings can be long); children
    // are pushed in reverse so the first character comes out first
    let mut stack: Vec<(usize, Vec<u8>)> = vec![(Automaton::START, Vec::new())];
    while let Some((state, prefix)) = stack.pop() {
        let remaining = length - prefix.len();
        if remaining == 0 {
            found.push(prefix.iter().map(|&byte| byte as char).collect());
            if found.len() == limit {
                return;
            }
            continue;
        }
        for &(character, column) in characters.iter().rev() {
            let target = automaton.transitions[state][column];
            if accepts_in[remaining - 1][target] {
                let mut longer = prefix.clone();
                longer.push(character);
                stack.push((target, longer));
            }
        }
    }
}

/// A string that one language contains and the other does not
#[derive(Debug, PartialEq)]
pub struct Difference {
    pub string: String,
    /// true if the first language contains `string`, false if the second does
    pub accepted_by_first: bool,
}

/// Compares two languages. Returns `None` if they are equal, otherwise the
/// shortest string that only one of them contains (and, among strings of
/// that length, the first in display order).
///
/// Walks the product of the two DFAs breadth-first: a state is a pair
/// (state of the first DFA, state of the second), and the languages differ
/// exactly when a reachable pair has one accepting and one non-accepting
/// state. Breadth-first order makes the first such pair the shortest
/// difference.
pub fn shortest_difference(first: &Automaton, second: &Automaton) -> Option<Difference> {
    let mut symbols: Vec<u8> = first
        .symbols
        .iter()
        .chain(&second.symbols)
        .copied()
        .collect();
    symbols.sort();
    symbols.dedup();
    let (a, b) = (first.with_symbols(&symbols), second.with_symbols(&symbols));
    // One character per column is enough for a shortest difference: the
    // first one in display order, so the answer is the first in that order
    let mut columns: Vec<(u8, usize)> = Vec::new();
    for (character, column) in characters_in_display_order(&a) {
        if !columns.iter().any(|&(_, seen)| seen == column) {
            columns.push((character, column));
        }
    }
    let start = (Automaton::START, Automaton::START);

    // How each pair was first reached, for rebuilding the string
    let mut reached_from: HashMap<(usize, usize), Option<((usize, usize), u8)>> = HashMap::new();
    reached_from.insert(start, None);
    let mut queue = VecDeque::from([start]);

    while let Some(pair) = queue.pop_front() {
        let (accepts_a, accepts_b) = (a.accepting[pair.0], b.accepting[pair.1]);
        if accepts_a != accepts_b {
            return Some(Difference {
                string: path_to(pair, &reached_from),
                accepted_by_first: accepts_a,
            });
        }
        for &(character, column) in &columns {
            let next = (a.transitions[pair.0][column], b.transitions[pair.1][column]);
            if !reached_from.contains_key(&next) {
                reached_from.insert(next, Some((pair, character)));
                queue.push_back(next);
            }
        }
    }
    None
}

/// Rebuilds the string that leads from the start to `pair`
fn path_to(
    mut pair: (usize, usize),
    reached_from: &HashMap<(usize, usize), Option<((usize, usize), u8)>>,
) -> String {
    let mut reversed = Vec::new();
    while let Some(&Some((previous, symbol))) = reached_from.get(&pair) {
        reversed.push(symbol);
        pair = previous;
    }
    reversed.iter().rev().map(|&byte| byte as char).collect()
}

//grcov-excl-start

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automaton::Combine;
    use crate::regex::Regex;

    fn automaton(regex: &str) -> Automaton {
        Automaton::new(&Regex::new(regex).unwrap())
    }

    fn difference(first: &str, second: &str) -> Option<Difference> {
        shortest_difference(&automaton(first), &automaton(second))
    }

    #[test]
    fn equivalent_regexes() {
        let pairs = [
            ("a*", "a**"),
            ("a*", "(a*)*"),
            ("(a|b)*", "(a*b*)*"),
            ("(a|b)*", "(b|a)*"),
            ("a|b", "b|a"),
            ("(ab)*a", "a(ba)*"),
            ("colo(u|)r", "color|colour"),
            ("()", ""),
            ("()*", "()"),
            ("a()b", "ab"),
            ("(a|())*", "a*"),
            ("x", "x|x"),
            (
                "(0|(-|()*)(1|2|3|4|5|6|7|8|9)(0|1|2|3|4|5|6|7|8|9)*)",
                "(0|(-|)(1|2|3|4|5|6|7|8|9)(0|1|2|3|4|5|6|7|8|9)*)",
            ),
        ];
        for (first, second) in pairs {
            assert_eq!(difference(first, second), None, "{} vs {}", first, second);
            assert_eq!(difference(second, first), None, "{} vs {}", second, first);
        }
    }

    #[test]
    fn shortest_counterexamples() {
        let cases = [
            // (first, second, string, accepted by first)
            ("a*", "aa*", "", true),
            ("(0|1)*1", "(0|1)*", "", false),
            ("a", "b", "a", true),
            ("ab|c", "a(b|c)", "c", true),
            ("x", "x|y", "y", false),
            ("(a|b)*", "(a|b)*a(a|b)*", "", true),
            // the shortest, and the first in ASCII order among those
            ("(a|b)(a|b)", "aa|bb", "ab", true),
            ("(ab)*", "(a|b)*", "a", false),
            ("a*b*", "(a|b)*", "ba", false),
        ];
        for (first, second, string, accepted_by_first) in cases {
            assert_eq!(
                difference(first, second),
                Some(Difference {
                    string: string.to_string(),
                    accepted_by_first
                }),
                "{} vs {}",
                first,
                second
            );
        }
    }

    #[test]
    fn counterexample_is_really_a_difference() {
        let pairs = [
            ("(a|b)*abb", "(a|b)*bb"),
            ("(0|1)*1(0|1)(0|1)", "(0|1)*1(0|1)"),
            ("Hello( world|)!", "Hello world!"),
        ];
        for (first, second) in pairs {
            let (a, b) = (Regex::new(first).unwrap(), Regex::new(second).unwrap());
            let found = shortest_difference(&Automaton::new(&a), &Automaton::new(&b)).unwrap();
            assert_eq!(a.matches(&found.string).unwrap(), found.accepted_by_first);
            assert_eq!(b.matches(&found.string).unwrap(), !found.accepted_by_first);
        }
    }

    fn strings(regex: &str, limit: usize) -> Vec<String> {
        shortest_strings(&automaton(regex), limit)
    }

    #[test]
    fn shortest_strings_in_order() {
        assert_eq!(
            strings("a(b|c)*", 7),
            ["a", "ab", "ac", "abb", "abc", "acb", "acc"]
        );
        assert_eq!(strings("(0|1)*1", 5), ["1", "01", "11", "001", "011"]);
        assert_eq!(strings("b|a|ab|ba", 10), ["a", "b", "ab", "ba"]);
    }

    #[test]
    fn finite_languages_give_all_their_strings() {
        assert_eq!(strings("colo(u|)r", 10), ["color", "colour"]);
        assert_eq!(strings("Hello( world|)!", 10), ["Hello!", "Hello world!"]);
        assert_eq!(strings("(a|b)(a|b)", 100), ["aa", "ab", "ba", "bb"]);
    }

    #[test]
    fn the_empty_string() {
        assert_eq!(strings("", 5), [""]);
        assert_eq!(strings("()*", 5), [""]);
        assert_eq!(strings("a*", 3), ["", "a", "aa"]);
    }

    #[test]
    fn limit_zero_gives_nothing() {
        assert!(strings("a*", 0).is_empty());
    }

    #[test]
    fn long_shortest_strings_are_found_directly() {
        // 2^30 prefixes would come before the first string in a plain
        // breadth-first search over strings
        let a30 = "a".repeat(30);
        let regex = format!("(a|b)*{}", a30);
        assert_eq!(
            strings(&regex, 3),
            [a30.clone(), format!("a{}", a30), format!("b{}", a30)]
        );
    }

    #[test]
    fn gaps_between_lengths() {
        assert_eq!(strings("(aaaaa)*", 3), ["", "aaaaa", "aaaaaaaaaa"]);
        assert_eq!(strings("a(bbbbbbbbbb)*", 2), ["a", "abbbbbbbbbb"]);
    }

    #[test]
    fn every_listed_string_is_accepted() {
        for regex in [
            "(a|b)*abb",
            "x(y|z*)",
            "(ab|ba)*",
            "(0|(-|)(1|2|3)(0|1|2|3)*)",
        ] {
            let compiled = Regex::new(regex).unwrap();
            let listed = shortest_strings(&Automaton::new(&compiled), 50);
            assert_eq!(listed.len(), 50, "{}", regex);
            for string in &listed {
                assert!(compiled.matches(string).unwrap(), "{} {:?}", regex, string);
            }
            // strictly increasing in (length, ASCII) order, so no repeats
            for pair in listed.windows(2) {
                let key = |s: &String| (s.len(), s.clone());
                assert!(key(&pair[0]) < key(&pair[1]), "{} {:?}", regex, pair);
            }
        }
    }

    #[test]
    fn display_order_puts_printable_characters_first() {
        let mut characters: Vec<u8> = vec![b'b', 0x00, b' ', b'~', b'\t', b'A'];
        characters.sort_by_key(|&c| display_key(c));
        assert_eq!(characters, [b' ', b'A', b'b', b'~', 0x00, b'\t']);
    }

    #[test]
    fn complement() {
        let not_a_star = automaton("a*").complement();
        // everything with a character other than a, starting with the
        // printable ones
        assert_eq!(shortest_strings(&not_a_star, 3), [" ", "!", "\""]);
        assert!(not_a_star.accepts(b"ab"));
        assert!(!not_a_star.accepts(b"aaa"));
        assert!(!not_a_star.accepts(b""));
        // complementing twice gives the language back
        assert_eq!(
            shortest_difference(&not_a_star.complement(), &automaton("a*")),
            None
        );
    }

    #[test]
    fn intersection() {
        // even number of a's, and ends in b
        let both = automaton("(aa)*b*").product(&automaton("(a|b)*b"), Combine::And);
        assert_eq!(shortest_strings(&both, 4), ["b", "bb", "aab", "bbb"]);
        // a* and b* share only the empty string
        let only_empty = automaton("a*").product(&automaton("b*"), Combine::And);
        assert_eq!(shortest_strings(&only_empty, 5), [""]);
    }

    #[test]
    fn difference_of_languages() {
        // strings of a's and b's without "aa"
        let no_aa = automaton("(a|b)*").product(&automaton("(a|b)*aa(a|b)*"), Combine::Minus);
        assert_eq!(
            shortest_strings(&no_aa, 8),
            ["", "a", "b", "ab", "ba", "bb", "aba", "abb"]
        );
        assert!(!no_aa.accepts(b"baab"));
        // the same language written as a regex
        assert_eq!(shortest_difference(&no_aa, &automaton("(b|ab)*(a|)")), None);
    }

    #[test]
    fn empty_languages() {
        let nothing = automaton("a").product(&automaton("b"), Combine::And);
        assert!(shortest_strings(&nothing, 5).is_empty());
        let nothing = automaton("a*").product(&automaton("a*"), Combine::Minus);
        assert!(shortest_strings(&nothing, 5).is_empty());
        // all empty languages are equivalent to each other
        let also_nothing = automaton("x").product(&automaton("y"), Combine::And);
        assert_eq!(shortest_difference(&nothing, &also_nothing), None);
    }

    #[test]
    fn product_with_different_characters() {
        // the product needs columns for a, b and c, and still "other"
        let product = automaton("a(b|c)").product(&automaton("(a|b)*"), Combine::Minus);
        assert_eq!(product.symbols, b"abc");
        assert!(product.has_other());
        assert_eq!(shortest_strings(&product, 5), ["ac"]);
    }

    #[test]
    fn difference_through_other_characters() {
        // only a character that neither regex mentions tells these apart
        let anything_but_a = automaton("a*").complement();
        let b_or_more = automaton("(a|b)*b(a|b)*");
        assert_eq!(
            shortest_difference(&anything_but_a, &b_or_more),
            Some(Difference {
                string: " ".to_string(),
                accepted_by_first: true
            })
        );
    }

    #[test]
    fn regexes_without_characters() {
        assert_eq!(difference("", "()*"), None);
        assert_eq!(
            difference("()", "a*"),
            Some(Difference {
                string: "a".to_string(),
                accepted_by_first: false
            })
        );
    }
}

//grcov-excl-stop
