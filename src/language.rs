//! Operations on the languages of regular expressions, built on their DFAs

use crate::dfa::{StateId, DFA};
use crate::regex::Regex;
use std::collections::{BTreeSet, HashMap, VecDeque};

/// A string that one regex accepts and the other rejects
#[derive(Debug, PartialEq)]
pub struct Difference {
    pub string: String,
    /// true if the first regex accepts `string`, false if the second one does
    pub accepted_by_first: bool,
}

/// Compares the languages of two regexes. Returns `None` if they are equal,
/// otherwise the shortest string that only one of them accepts (and, among
/// strings of that length, the first in ASCII order).
///
/// Walks the product of the two DFAs breadth-first: a state is a pair
/// (state of the first DFA, state of the second), and the languages differ
/// exactly when a reachable pair has one accepting and one non-accepting
/// state. Breadth-first order makes the first such pair the shortest
/// difference.
pub fn shortest_difference(first: &Regex, second: &Regex) -> Option<Difference> {
    let symbols = symbols(&[first, second]);
    let (a, b) = (first.dfa(), second.dfa());
    let start = (DFA::START, DFA::START);

    // How each pair was first reached, for rebuilding the string
    let mut reached_from: HashMap<(StateId, StateId), Option<((StateId, StateId), u8)>> =
        HashMap::new();
    reached_from.insert(start, None);
    let mut queue = VecDeque::from([start]);

    while let Some(pair) = queue.pop_front() {
        let (accepts_a, accepts_b) = (a.is_accepting(pair.0), b.is_accepting(pair.1));
        if accepts_a != accepts_b {
            return Some(Difference {
                string: path_to(pair, &reached_from),
                accepted_by_first: accepts_a,
            });
        }
        for &symbol in &symbols {
            let next = (a.next_state(pair.0, symbol), b.next_state(pair.1, symbol));
            if !reached_from.contains_key(&next) {
                reached_from.insert(next, Some((pair, symbol)));
                queue.push_back(next);
            }
        }
    }
    None
}

/// The symbols worth trying when exploring the given regexes together: every
/// character that appears in any of them, plus one character that appears in
/// none (if there is one). All characters outside the regexes behave the
/// same, leading straight to the dead state, so one of them represents all.
fn symbols(regexes: &[&Regex]) -> BTreeSet<u8> {
    let mut symbols: BTreeSet<u8> = regexes
        .iter()
        .flat_map(|regex| regex.alphabet().iter().copied())
        .collect();
    // Prefer a readable stand-in for "any other character"
    let candidates = (b'a'..=b'z')
        .chain(b'0'..=b'9')
        .chain(b' '..=b'~')
        .chain(0..=127);
    if let Some(other) = candidates.into_iter().find(|c| !symbols.contains(c)) {
        symbols.insert(other);
    }
    symbols
}

/// Rebuilds the string that leads from the start to `pair`
fn path_to(
    mut pair: (StateId, StateId),
    reached_from: &HashMap<(StateId, StateId), Option<((StateId, StateId), u8)>>,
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

    fn difference(first: &str, second: &str) -> Option<Difference> {
        shortest_difference(&Regex::new(first).unwrap(), &Regex::new(second).unwrap())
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
            let found = shortest_difference(&a, &b).unwrap();
            assert_eq!(a.matches(&found.string).unwrap(), found.accepted_by_first);
            assert_eq!(b.matches(&found.string).unwrap(), !found.accepted_by_first);
        }
    }

    #[test]
    fn symbols_add_one_stand_in_for_other_characters() {
        let ab = Regex::new("a|b").unwrap();
        let bc = Regex::new("b*c").unwrap();
        // a, b and c from the regexes, plus 'd' for everything else
        assert_eq!(
            symbols(&[&ab, &bc]),
            BTreeSet::from([b'a', b'b', b'c', b'd'])
        );
        // when all lowercase letters are taken, a digit stands in
        let letters = Regex::new("abcdefghijklmnopqrstuvwxyz").unwrap();
        assert!(symbols(&[&letters]).contains(&b'0'));
        // an empty alphabet still gets the stand-in
        assert_eq!(
            symbols(&[&Regex::new("()").unwrap()]),
            BTreeSet::from([b'a'])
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
