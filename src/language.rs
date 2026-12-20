//! Operations on languages, built on their complete DFAs (`Automaton`)

use crate::automaton::Automaton;
use crate::charset::{self, display_key, CharSet};
use crate::natural::Natural;
use std::collections::{HashMap, VecDeque};

/// The first `limit` strings of the language, shortest first and in display
/// order (printable ASCII first, then other characters, control characters
/// last) among strings of the same length. Returns fewer if the language is
/// finite and has fewer strings.
///
/// For each length L, the states that accept in exactly L steps tell
/// whether the language has a string of length L at all, and guide a walk
/// that lists exactly those strings without trying dead ends. The work is
/// therefore proportional to what is printed, even when the shortest
/// strings are long, as in `(a|b)*aaaaaaaaaa`, or when a step could take
/// any of a million Unicode characters.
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
    // accepts_in[k][state]: from `state`, an accepting state is reached in
    // exactly k steps
    let mut accepts_in = vec![automaton.accepting.clone()];
    let mut length = 0;
    loop {
        if accepts_in[length][Automaton::START] {
            list_strings_of_length(automaton, &accepts_in, length, limit, &mut found);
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

/// One step of the walk in `list_strings_of_length`: the characters still
/// to try from `state`, as runs in display order
struct Step {
    state: usize,
    prefix: String,
    runs: Vec<(char, char)>,
    /// The run being tried, and the next character in it
    run: usize,
    next: Option<char>,
}

impl Step {
    /// The characters that lead from `state` to a state that accepts in
    /// exactly `remaining - 1` more steps
    fn new(
        automaton: &Automaton,
        accepts_in: &[Vec<bool>],
        state: usize,
        prefix: String,
        remaining: usize,
    ) -> Step {
        let useful = automaton.transitions[state]
            .iter()
            .enumerate()
            .filter(|&(_, &target)| accepts_in[remaining - 1][target])
            .fold(CharSet::empty(), |set, (column, _)| {
                set.union(&automaton.columns[column])
            });
        let runs = useful.display_ranges();
        let next = runs.first().map(|&(first, _)| first);
        Step {
            state,
            prefix,
            runs,
            run: 0,
            next,
        }
    }

    /// The next character to try, in display order
    fn take(&mut self) -> Option<char> {
        let c = self.next?;
        let (_, last) = self.runs[self.run];
        self.next = if c < last {
            charset::next_char(c)
        } else {
            self.run += 1;
            self.runs.get(self.run).map(|&(first, _)| first)
        };
        Some(c)
    }
}

/// Adds the strings of exactly `length` characters in the language to
/// `found`, in display order, until there are `limit` strings. Only steps
/// that can still end in an accepting state after the remaining characters
/// are taken, so every branch produces at least one string. The characters
/// of a step are taken one at a time, so a step that could take any of a
/// million characters costs no more than the strings it produces
fn list_strings_of_length(
    automaton: &Automaton,
    accepts_in: &[Vec<bool>],
    length: usize,
    limit: usize,
    found: &mut Vec<String>,
) {
    if length == 0 {
        found.push(String::new());
        return;
    }
    // Depth-first with an explicit stack (strings can be long)
    let mut stack = vec![Step::new(
        automaton,
        accepts_in,
        Automaton::START,
        String::new(),
        length,
    )];
    while let Some(step) = stack.last_mut() {
        let Some(c) = step.take() else {
            stack.pop();
            continue;
        };
        let column = automaton.column_of(c).expect("a character of the alphabet");
        let target = automaton.transitions[step.state][column];
        let mut prefix = step.prefix.clone();
        prefix.push(c);
        let remaining = length - stack.len();
        if remaining == 0 {
            found.push(prefix);
            if found.len() == limit {
                return;
            }
        } else {
            stack.push(Step::new(automaton, accepts_in, target, prefix, remaining));
        }
    }
}

/// How many characters each column of `automaton` stands for
fn column_weights(automaton: &Automaton) -> Vec<u32> {
    automaton
        .columns
        .iter()
        .map(|column| column.len() as u32)
        .collect()
}

/// One step of counting: given, for every state, the number of strings of
/// length k that lead from it to acceptance, the numbers for length k + 1.
/// A string of length k + 1 is a first character (each column counts once
/// per character it stands for) followed by a string of length k
fn count_one_more(automaton: &Automaton, weights: &[u32], counts: &[Natural]) -> Vec<Natural> {
    automaton
        .transitions
        .iter()
        .map(|row| {
            let mut total = Natural::zero();
            for (column, &target) in row.iter().enumerate() {
                total.add_scaled(&counts[target], weights[column]);
            }
            total
        })
        .collect()
}

/// The number of strings of exactly `length` characters in the language.
/// O(length · states · columns) big-number additions
pub fn count_strings(automaton: &Automaton, length: usize) -> Natural {
    let weights = column_weights(automaton);
    let mut counts: Vec<Natural> = automaton
        .accepting
        .iter()
        .map(|&accepting| Natural::from(accepting as u64))
        .collect();
    for _ in 0..length {
        counts = count_one_more(automaton, &weights, &counts);
    }
    counts.swap_remove(Automaton::START)
}

/// The number of strings in the whole language, or `None` if it is
/// infinite. A finite language has no string longer than the number of
/// states, so summing the counts up to that length is enough
pub fn count_all_strings(automaton: &Automaton) -> Option<Natural> {
    if automaton.is_infinite() {
        return None;
    }
    let weights = column_weights(automaton);
    let mut counts: Vec<Natural> = automaton
        .accepting
        .iter()
        .map(|&accepting| Natural::from(accepting as u64))
        .collect();
    let mut total = Natural::zero();
    for _ in 0..=automaton.len() {
        total.add_scaled(&counts[Automaton::START], 1);
        counts = count_one_more(automaton, &weights, &counts);
    }
    Some(total)
}

/// A string that one language contains and the other does not
#[derive(Debug, PartialEq)]
pub struct Difference {
    /// The shortest such string (the first in display order among equally
    /// short ones)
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
    let (columns, other) = first.common_columns(second);
    let (a, b) = (
        first.with_columns(&columns, other),
        second.with_columns(&columns, other),
    );
    // One character per column is enough for a shortest difference: the
    // first one in display order, so the answer is the first in that order
    let mut steps: Vec<(char, usize)> = columns
        .iter()
        .enumerate()
        .map(|(column, set)| {
            let c = set.first_in_display_order().expect("columns are not empty");
            (c, column)
        })
        .collect();
    steps.sort_by_key(|&(c, _)| display_key(c));
    let start = (Automaton::START, Automaton::START);

    // How each pair was first reached, for rebuilding the string
    let mut reached_from: HashMap<(usize, usize), Option<((usize, usize), char)>> = HashMap::new();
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
        for &(character, column) in &steps {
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
    reached_from: &HashMap<(usize, usize), Option<((usize, usize), char)>>,
) -> String {
    let mut reversed = Vec::new();
    while let Some(&Some((previous, symbol))) = reached_from.get(&pair) {
        reversed.push(symbol);
        pair = previous;
    }
    reversed.iter().rev().collect()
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

    fn count(regex: &str, length: usize) -> String {
        count_strings(&automaton(regex), length).to_string()
    }

    #[test]
    fn counts_of_simple_languages() {
        assert_eq!(count("(a|b)*", 0), "1");
        assert_eq!(count("(a|b)*", 10), "1024");
        // 2^100, far beyond u64
        assert_eq!(count("(a|b)*", 100), "1267650600228229401496703205376");
        assert_eq!(count("a(b|c)*", 0), "0");
        assert_eq!(count("a(b|c)*", 4), "8");
        assert_eq!(count("colo(u|)r", 5), "1");
        assert_eq!(count("colo(u|)r", 7), "0");
    }

    #[test]
    fn counts_follow_fibonacci_without_aa() {
        // strings of a's and b's without "aa": Fib(n + 2)
        let no_aa = automaton("(a|b)*").product(&automaton("(a|b)*aa(a|b)*"), Combine::Minus);
        let counts: Vec<String> = (0..10)
            .map(|n| count_strings(&no_aa, n).to_string())
            .collect();
        assert_eq!(
            counts,
            ["1", "2", "3", "5", "8", "13", "21", "34", "55", "89"]
        );
    }

    #[test]
    fn counts_include_every_ascii_character() {
        // the complement of a*: all 128^n strings except "aaa…a"
        let not_a_star = automaton("a*").complement();
        assert_eq!(count_strings(&not_a_star, 0).to_string(), "0");
        assert_eq!(count_strings(&not_a_star, 1).to_string(), "127");
        assert_eq!(count_strings(&not_a_star, 2).to_string(), "16383");
        // and 128^20 - 1
        assert_eq!(
            count_strings(&not_a_star, 20).to_string(),
            "1393796574908163946345982392040522594123775"
        );
    }

    #[test]
    fn counting_whole_languages() {
        let all = |regex: &str| count_all_strings(&automaton(regex)).map(|n| n.to_string());
        assert_eq!(all("colo(u|)r").as_deref(), Some("2"));
        assert_eq!(all("(a|b)(a|b)(a|b)").as_deref(), Some("8"));
        assert_eq!(all("").as_deref(), Some("1"));
        assert_eq!(all("a*"), None);
        let nothing = automaton("a").product(&automaton("b"), Combine::And);
        assert_eq!(
            count_all_strings(&nothing)
                .map(|n| n.to_string())
                .as_deref(),
            Some("0")
        );
    }

    #[test]
    fn counts_agree_with_brute_force_on_random_regexes() {
        use rand::{Rng, SeedableRng};
        let mut rng = rand::rngs::StdRng::seed_from_u64(27);
        let pieces = ["a", "b", "(a|b)", "(ab)*", "a*", "(b|())", "(a|bb)*"];
        for _ in 0..200 {
            let regex: String = (0..rng.gen_range(1..5))
                .map(|_| pieces[rng.gen_range(0..pieces.len())])
                .collect();
            let compiled = automaton(&regex);
            // Brute force: try every string of a's and b's up to length 6
            // (the regexes use no other characters, so no other string can
            // be in the language)
            for length in 0..=6 {
                let expected = (0..1u32 << length)
                    .filter(|bits| {
                        let string: String = (0..length)
                            .map(|i| if bits >> i & 1 == 1 { 'b' } else { 'a' })
                            .collect();
                        compiled.accepts(&string)
                    })
                    .count();
                assert_eq!(
                    count_strings(&compiled, length).to_string(),
                    expected.to_string(),
                    "{} length {}",
                    regex,
                    length
                );
            }
        }
    }

    fn unicode(regex: &str) -> Automaton {
        let options = crate::options::Options {
            syntax: crate::options::Syntax::Extended,
            alphabet: crate::charset::Alphabet::Unicode,
            ..Default::default()
        };
        Automaton::new(&Regex::with_options(regex, options).unwrap())
    }

    #[test]
    fn unicode_counts_and_lists() {
        assert_eq!(count_strings(&unicode("."), 1).to_string(), "1112064");
        assert_eq!(
            count_strings(&unicode("a").complement(), 1).to_string(),
            "1112063"
        );
        assert_eq!(count_strings(&unicode("[α-ω]"), 1).to_string(), "25");
        // printable ASCII first, then the rest of Unicode, control
        // characters last
        let strings = shortest_strings(&unicode("[^a]"), 200);
        assert_eq!(strings[..3], [" ", "!", "\""]);
        // the 94 printable ASCII characters other than a, then U+00A0
        assert_eq!(strings[94], "\u{a0}");
        // listing never walks through all million characters
        let many = shortest_strings(&unicode(".."), 100_000);
        assert_eq!(many.len(), 100_000);
        assert_eq!(many[1], " !");
        // a difference only a non-ASCII character shows
        let difference = shortest_difference(&unicode("[a-z]*"), &unicode("[^0-9]*")).unwrap();
        assert_eq!(difference.string, " ");
        let only_umlaut = shortest_difference(&unicode("[a-zä]"), &unicode("[a-z]")).unwrap();
        assert_eq!(only_umlaut.string, "ä");
    }

    #[test]
    fn languages_without_characters_can_be_infinite() {
        // every non-empty string: the only cycle is on "any character",
        // which an earlier version did not follow
        assert!(automaton("()").complement().is_infinite());
        assert_eq!(count_all_strings(&automaton("()").complement()), None);
        assert_eq!(count_all_strings(&unicode(".").complement()), None);
    }

    #[test]
    fn display_order_puts_printable_characters_first() {
        let mut characters = vec!['b', '\0', ' ', '~', '\t', 'A', 'ä'];
        characters.sort_by_key(|&c| display_key(c));
        assert_eq!(characters, [' ', 'A', 'b', '~', 'ä', '\0', '\t']);
    }

    #[test]
    fn complement() {
        let not_a_star = automaton("a*").complement();
        // everything with a character other than a, starting with the
        // printable ones
        assert_eq!(shortest_strings(&not_a_star, 3), [" ", "!", "\""]);
        assert!(not_a_star.accepts("ab"));
        assert!(!not_a_star.accepts("aaa"));
        assert!(!not_a_star.accepts(""));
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
        assert!(!no_aa.accepts("baab"));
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
        let singles: Vec<CharSet> = "abc".chars().map(CharSet::single).collect();
        assert_eq!(product.columns[..3], singles);
        assert!(product.other && product.columns.len() == 4);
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
