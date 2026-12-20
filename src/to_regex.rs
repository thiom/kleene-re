//! From an automaton back to a regular expression (`--to-regex`), by state
//! elimination

use crate::automaton::Automaton;
use crate::charset::{self, Alphabet, CharSet};
use crate::options::Syntax;
use crate::parser::Parser;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::rc::Rc;

/// A regular expression while it is being built. The constructors below
/// simplify as they go, so the result stays readable. Children are shared
/// (`Rc`), so copying an expression, which state elimination does a lot, is
/// cheap however large it is
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Expr {
    /// ∅: no string at all (an edge that does not exist)
    Nothing,
    /// ε: the empty string
    Empty,
    Char(char),
    /// One of two or more characters: a class in the extended syntax, a
    /// union of characters in the classic one
    Set(CharSet),
    /// Two or more alternatives, sorted, no duplicates, no nested unions,
    /// at most one `Char` or `Set` (characters are merged into one set)
    Union(Rc<Vec<Expr>>),
    /// Two or more items, no nested concatenations, no ε
    Concat(Rc<Vec<Expr>>),
    Star(Rc<Expr>),
}

/// r | s, simplified: ∅ disappears, nested unions are flattened, single
/// characters are merged into one set, duplicates removed, and ε is dropped
/// when another alternative is a star (which already contains ε)
fn union(r: Expr, s: Expr) -> Expr {
    let mut alternatives = Vec::new();
    let mut characters = CharSet::empty();
    for e in [r, s] {
        let parts = match e {
            Expr::Nothing => continue,
            Expr::Union(inner) => inner.iter().cloned().collect(),
            other => vec![other],
        };
        for part in parts {
            match part {
                Expr::Char(c) => characters = characters.union(&CharSet::single(c)),
                Expr::Set(set) => characters = characters.union(&set),
                other => alternatives.push(other),
            }
        }
    }
    match characters.len() {
        0 => {}
        1 => alternatives.push(Expr::Char(characters.first().expect("one character"))),
        _ => alternatives.push(Expr::Set(characters)),
    }
    alternatives.sort();
    alternatives.dedup();
    if alternatives.contains(&Expr::Empty)
        && alternatives.iter().any(|e| matches!(e, Expr::Star(_)))
    {
        alternatives.retain(|e| *e != Expr::Empty);
    }
    match alternatives.len() {
        0 => Expr::Nothing,
        1 => alternatives.pop().unwrap(),
        _ => Expr::Union(Rc::new(alternatives)),
    }
}

/// r s, simplified: anything with ∅ is ∅, ε disappears, nested
/// concatenations are flattened
fn concat(r: Expr, s: Expr) -> Expr {
    let mut items = Vec::new();
    for e in [r, s] {
        match e {
            Expr::Nothing => return Expr::Nothing,
            Expr::Empty => {}
            Expr::Concat(inner) => items.extend(inner.iter().cloned()),
            other => items.push(other),
        }
    }
    match items.len() {
        0 => Expr::Empty,
        1 => items.pop().unwrap(),
        _ => Expr::Concat(Rc::new(items)),
    }
}

/// r*, simplified: ∅* = ε* = ε, (r*)* = r*, (ε | r)* = r*
fn star(r: Expr) -> Expr {
    match r {
        Expr::Nothing | Expr::Empty => Expr::Empty,
        Expr::Star(_) => r,
        Expr::Union(alternatives) => {
            let without_empty = alternatives
                .iter()
                .filter(|e| **e != Expr::Empty)
                .cloned()
                .fold(Expr::Nothing, union);
            match without_empty {
                Expr::Star(_) => without_empty,
                other => Expr::Star(Rc::new(other)),
            }
        }
        other => Expr::Star(Rc::new(other)),
    }
}

/// Why an automaton could not be turned into a regex
#[derive(Debug, PartialEq)]
pub enum ToRegexError {
    /// The language has no strings, and the syntax has no regex for that
    EmptyLanguage,
    /// The language uses characters that have no column of their own
    /// ("other"): writing them out needs a union of up to 128 characters.
    /// Only in the classic syntax; the extended one has `[^...]`
    OtherCharacters,
    /// The regex would be longer than `MAX_LENGTH` characters
    TooLong,
    /// The regex would nest parentheses deeper than the parser accepts
    TooDeep,
}

/// The longest regex `to_regex` builds, in characters. State elimination
/// can produce regexes exponentially longer than the automaton (for "the
/// n-th character from the end is a" the length grows about 30-fold per
/// step of n), and long before this they are of no use to a reader
pub const MAX_LENGTH: usize = 1_000_000;

/// The graph that state elimination works on: edges labelled with
/// expressions, each with an upper bound on its printed length. The bound
/// only uses addition, so a regex that grows too long is noticed before it
/// is built
struct Graph {
    /// outgoing[p][q] = (label of p → q, length bound); missing means ∅
    outgoing: Vec<BTreeMap<usize, (Expr, usize)>>,
    /// incoming[q] = every p with an edge p → q
    incoming: Vec<BTreeSet<usize>>,
}

impl Graph {
    fn new(nodes: usize) -> Self {
        Graph {
            outgoing: vec![BTreeMap::new(); nodes],
            incoming: vec![BTreeSet::new(); nodes],
        }
    }

    /// Adds `e` as another alternative on the edge p → q
    fn add(&mut self, p: usize, q: usize, e: Expr, length: usize) -> Result<(), ToRegexError> {
        let (old, old_length) = self.outgoing[p].remove(&q).unwrap_or((Expr::Nothing, 0));
        let length = old_length + length + 3; // a '|' and maybe "( )"
        if length > MAX_LENGTH {
            return Err(ToRegexError::TooLong);
        }
        self.outgoing[p].insert(q, (union(old, e), length));
        self.incoming[q].insert(p);
        Ok(())
    }

    /// How many new edges removing k would create: incoming × outgoing,
    /// not counting a loop on k itself
    fn paths_through(&self, k: usize) -> usize {
        let has_loop = self.outgoing[k].contains_key(&k) as usize;
        (self.incoming[k].len() - has_loop) * (self.outgoing[k].len() - has_loop)
    }

    /// Removes state k, adding R(p,k) R(k,k)* R(k,q) to every edge p → q
    /// around it. Returns the states whose edges changed
    fn remove(&mut self, k: usize) -> Result<Vec<usize>, ToRegexError> {
        let (self_loop, loop_length) = self.outgoing[k].remove(&k).unwrap_or((Expr::Nothing, 0));
        self.incoming[k].remove(&k);
        let self_loop = star(self_loop);
        let loop_length = loop_length + 3; // "( )*"
        let outgoing: Vec<(usize, (Expr, usize))> =
            std::mem::take(&mut self.outgoing[k]).into_iter().collect();
        let incoming: Vec<usize> = std::mem::take(&mut self.incoming[k]).into_iter().collect();
        for (q, _) in &outgoing {
            self.incoming[*q].remove(&k);
        }
        let mut changed = Vec::new();
        for &p in &incoming {
            let (into, into_length) = self.outgoing[p].remove(&k).unwrap();
            for (q, (out_of, out_length)) in &outgoing {
                let length = into_length + loop_length + out_length + 4;
                if length > MAX_LENGTH {
                    return Err(ToRegexError::TooLong);
                }
                let through = concat(concat(into.clone(), self_loop.clone()), out_of.clone());
                self.add(p, *q, through, length)?;
                changed.push(*q);
            }
            changed.push(p);
        }
        Ok(changed)
    }
}

/// A regex for the language of `automaton`, by state elimination on its
/// minimal DFA.
///
/// The live states become the nodes of a graph whose edges are labelled with
/// expressions, plus a new start (ε to the old start) and a new end (ε from
/// every accepting state). States are then removed one by one; removing k
/// adds R(p,k) R(k,k)* R(k,q) to every edge p → q around it. When only the
/// new start and end are left, the label between them is the regex. The
/// state with the fewest paths through it goes first, which keeps the
/// result shorter.
///
/// In the extended syntax the result uses classes (`[a-z]`, `[^ab]`, `.`),
/// `r?` and `r+`; in the classic syntax only the basic operators.
pub fn to_regex(automaton: &Automaton, syntax: Syntax) -> Result<String, ToRegexError> {
    let minimal = automaton.minimized();
    let live = minimal.live();
    if !live[Automaton::START] {
        return Err(ToRegexError::EmptyLanguage);
    }
    let mut graph = Graph::new(minimal.len() + 2);
    let (start, end) = (minimal.len(), minimal.len() + 1);
    graph.add(start, Automaton::START, Expr::Empty, 2)?;
    let alphabet = minimal.alphabet;
    for state in (0..minimal.len()).filter(|&s| live[s]) {
        if minimal.accepting[state] {
            graph.add(state, end, Expr::Empty, 2)?;
        }
        for (column, &target) in minimal.transitions[state].iter().enumerate() {
            if !live[target] {
                continue;
            }
            let characters = &minimal.columns[column];
            if characters.len() == 1 {
                let character = characters.first().expect("one character");
                graph.add(state, target, Expr::Char(character), 2)?
            } else if syntax == Syntax::Extended {
                let length = charset::class_text(characters, alphabet).len();
                graph.add(state, target, Expr::Set(characters.clone()), length)?
            } else {
                // In the classic syntax only the "other" column has more
                // than one character
                return Err(ToRegexError::OtherCharacters);
            }
        }
    }

    // Remove the states, cheapest (fewest paths through) first. Costs change
    // as edges are added, so the queue may hold stale entries: a popped
    // entry whose cost is out of date is put back with the current cost
    let mut queue: BinaryHeap<Reverse<(usize, usize)>> = (0..minimal.len())
        .filter(|&s| live[s])
        .map(|k| Reverse((graph.paths_through(k), k)))
        .collect();
    let mut removed = vec![false; minimal.len()];
    while let Some(Reverse((cost, k))) = queue.pop() {
        if removed[k] {
            continue;
        }
        let current = graph.paths_through(k);
        if current != cost {
            queue.push(Reverse((current, k)));
            continue;
        }
        removed[k] = true;
        for neighbour in graph.remove(k)? {
            if neighbour < minimal.len() && !removed[neighbour] {
                queue.push(Reverse((graph.paths_through(neighbour), neighbour)));
            }
        }
    }

    let text = match graph.outgoing[start].remove(&end).map(|(e, _)| e) {
        None | Some(Expr::Nothing) => return Err(ToRegexError::EmptyLanguage),
        // ε alone would print as an empty regex, which is easy to miss
        Some(Expr::Empty) => "()".to_string(),
        Some(regex) => print(&regex, Level::Union, syntax, alphabet),
    };
    // A regex the program itself cannot read back is no use
    if nesting(&text, syntax) > Parser::MAX_DEPTH {
        return Err(ToRegexError::TooDeep);
    }
    Ok(text)
}

/// The deepest nesting of parentheses in a regex (escaped ones, and in the
/// extended syntax those inside a class, do not count). Only used on regexes
/// printed by `print`, which escapes every `]` inside a class
fn nesting(text: &str, syntax: Syntax) -> usize {
    let (mut depth, mut deepest, mut escaped) = (0usize, 0, false);
    let mut in_class = false;
    for c in text.chars() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '[' if syntax == Syntax::Extended => in_class = true,
            ']' => in_class = false,
            _ if in_class => {}
            '(' => {
                depth += 1;
                deepest = deepest.max(depth);
            }
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    deepest
}

/// Where an expression is printed, which decides whether it needs
/// parentheses: inside a concatenation a union needs them, and as the
/// operand of a star anything but a single character or group does
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Level {
    Union,
    Concat,
    Star,
}

fn print(e: &Expr, level: Level, syntax: Syntax, alphabet: Alphabet) -> String {
    let extended = syntax == Syntax::Extended;
    match e {
        // ∅ never reaches the printer: it disappears in union and concat,
        // and an empty result is reported as an error
        Expr::Nothing => unreachable!("∅ is never printed"),
        Expr::Empty => "()".to_string(),
        Expr::Char(c) => escaped(*c, syntax),
        Expr::Set(set) if extended => charset::class_text(set, alphabet),
        Expr::Set(set) => {
            let text = set
                .chars()
                .map(|c| escaped(c, syntax))
                .collect::<Vec<_>>()
                .join("|");
            if level == Level::Union {
                text
            } else {
                format!("({})", text)
            }
        }
        // r? for r | ε, and (r|s)? for r | s | ε
        Expr::Union(alternatives) if extended && alternatives.contains(&Expr::Empty) => {
            let rest: Vec<&Expr> = alternatives.iter().filter(|a| **a != Expr::Empty).collect();
            match rest.as_slice() {
                [single] => format!("{}?", print(single, Level::Star, syntax, alphabet)),
                _ => format!(
                    "({})?",
                    rest.iter()
                        .map(|a| print(a, Level::Union, syntax, alphabet))
                        .collect::<Vec<_>>()
                        .join("|")
                ),
            }
        }
        Expr::Union(alternatives) => {
            // ε is written as an empty alternative, last: (color|colour)
            // stays as it is, and (u|ε) becomes (u|)
            let mut parts: Vec<String> = alternatives
                .iter()
                .filter(|a| **a != Expr::Empty)
                .map(|a| print(a, Level::Union, syntax, alphabet))
                .collect();
            if alternatives.contains(&Expr::Empty) {
                parts.push(String::new());
            }
            let text = parts.join("|");
            if level == Level::Union {
                text
            } else {
                format!("({})", text)
            }
        }
        Expr::Concat(items) => {
            let text: String = if extended {
                print_with_plus(items, syntax, alphabet).concat()
            } else {
                items
                    .iter()
                    .map(|i| print(i, Level::Concat, syntax, alphabet))
                    .collect()
            };
            if level == Level::Star {
                format!("({})", text)
            } else {
                text
            }
        }
        Expr::Star(operand) => format!("{}*", print(operand, Level::Star, syntax, alphabet)),
    }
}

/// The items of a concatenation, printed, with r r* written as r+ (also
/// when r is itself a concatenation: ab(ab)* is (ab)+)
fn print_with_plus(items: &[Expr], syntax: Syntax, alphabet: Alphabet) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    // items[first_free..] have one part each, so they can still be merged
    let mut first_free = 0;
    for (i, item) in items.iter().enumerate() {
        if let Expr::Star(operand) = item {
            let repeated: &[Expr] = match &**operand {
                Expr::Concat(inner) => inner,
                single => std::slice::from_ref(single),
            };
            let k = repeated.len();
            if i >= first_free + k && items[i - k..i] == *repeated {
                parts.truncate(parts.len() - k);
                parts.push(format!(
                    "{}+",
                    print(operand, Level::Star, syntax, alphabet)
                ));
                first_free = i + 1;
                continue;
            }
        }
        parts.push(print(item, Level::Concat, syntax, alphabet));
    }
    parts
}

/// A character as it is written in a regex: the operators and the backslash
/// need a backslash
fn escaped(c: char, syntax: Syntax) -> String {
    match c {
        '|' | '*' | '(' | ')' | '\\' => format!("\\{}", c),
        '.' | '[' | ']' | '+' | '?' | '{' | '}' if syntax == Syntax::Extended => {
            format!("\\{}", c)
        }
        _ => c.to_string(),
    }
}

//grcov-excl-start

#[cfg(test)]
mod tests {
    use super::*;
    use crate::automaton::Combine;
    use crate::language::shortest_difference;
    use crate::regex::Regex;

    fn automaton(regex: &str) -> Automaton {
        Automaton::new(&Regex::new(regex).unwrap())
    }

    /// to_regex, and a check that the result describes the same language
    fn round_trip(language: &Automaton) -> String {
        let text = to_regex(language, Syntax::Classic).unwrap();
        let back = Regex::new(&text).unwrap_or_else(|e| panic!("{}: {}", text, e));
        assert_eq!(
            shortest_difference(language, &Automaton::new(&back)),
            None,
            "{}",
            text
        );
        text
    }

    #[test]
    fn simple_regexes_come_back_short() {
        assert_eq!(round_trip(&automaton("(a|b)*")), "(a|b)*");
        assert_eq!(round_trip(&automaton("a*")), "a*");
        assert_eq!(round_trip(&automaton("a(b|c)*")), "a(b|c)*");
        assert_eq!(round_trip(&automaton("ab")), "ab");
        assert_eq!(round_trip(&automaton("a|b")), "a|b");
        // equivalent, but state elimination does not factor out the common
        // ending r, so this is not the hand-written colo(u|)r
        assert_eq!(round_trip(&automaton("colo(u|)r")), "colo(r|ur)");
    }

    #[test]
    fn the_empty_string() {
        assert_eq!(round_trip(&automaton("")), "()");
        assert_eq!(round_trip(&automaton("()*")), "()");
        assert_eq!(round_trip(&automaton("a|")), "a|");
    }

    #[test]
    fn special_characters_are_escaped() {
        assert_eq!(
            round_trip(&automaton("\\*\\|\\(\\)\\\\")),
            "\\*\\|\\(\\)\\\\"
        );
        assert_eq!(round_trip(&automaton("a b")), "a b");
    }

    #[test]
    fn combined_languages_get_a_regex() {
        // strings of a's and b's without "aa"
        let no_aa = automaton("(a|b)*").product(&automaton("(a|b)*aa(a|b)*"), Combine::Minus);
        round_trip(&no_aa);
        // even number of a's and ending in b
        let both = automaton("(aa)*b*").product(&automaton("(a|b)*b"), Combine::And);
        round_trip(&both);
    }

    #[test]
    fn languages_without_a_regex() {
        let nothing = automaton("a").product(&automaton("b"), Combine::And);
        assert_eq!(
            to_regex(&nothing, Syntax::Classic),
            Err(ToRegexError::EmptyLanguage)
        );
        assert_eq!(
            to_regex(&automaton("a*").complement(), Syntax::Classic),
            Err(ToRegexError::OtherCharacters)
        );
        // a complement that stays within the regexes' characters works
        let within = automaton("(a|b)*").product(&automaton("a*").complement(), Combine::And);
        round_trip(&within);
    }

    #[test]
    fn simplifications() {
        let a = || Expr::Char('a');
        assert_eq!(union(Expr::Nothing, a()), a());
        assert_eq!(union(a(), a()), a());
        assert_eq!(concat(Expr::Empty, a()), a());
        assert_eq!(concat(Expr::Nothing, a()), Expr::Nothing);
        assert_eq!(star(Expr::Nothing), Expr::Empty);
        assert_eq!(star(star(a())), star(a()));
        // (ε | a)* = a*, and ε | a* = a*
        assert_eq!(star(union(Expr::Empty, a())), star(a()));
        assert_eq!(union(Expr::Empty, star(a())), star(a()));
    }

    #[test]
    fn regexes_that_would_be_too_long_are_refused() {
        // "the 8th character from the end is a": no short regex exists, and
        // state elimination would need far more than MAX_LENGTH characters
        let regex = format!("(a|b)*a{}", "(a|b)".repeat(7));
        assert_eq!(
            to_regex(&automaton(&regex), Syntax::Classic),
            Err(ToRegexError::TooLong)
        );
        // the 3rd from the end is still fine
        round_trip(&automaton("(a|b)*a(a|b)(a|b)"));
    }

    #[test]
    fn nesting_counts_parentheses_but_not_escaped_ones() {
        assert_eq!(nesting("a", Syntax::Classic), 0);
        assert_eq!(nesting("(a(b))*c", Syntax::Classic), 2);
        assert_eq!(nesting("\\(\\(a", Syntax::Classic), 0);
        assert_eq!(nesting("\\\\(a)", Syntax::Classic), 1);
    }

    fn extended(regex: &str) -> Automaton {
        Automaton::new(&Regex::with_syntax(regex, Syntax::Extended).unwrap())
    }

    /// to_regex in the extended syntax, and a check that the result reads
    /// back as the same language
    fn extended_round_trip(language: &Automaton) -> String {
        let text = to_regex(language, Syntax::Extended).unwrap();
        let back = Regex::with_syntax(&text, Syntax::Extended)
            .unwrap_or_else(|e| panic!("{}: {}", text, e));
        assert_eq!(
            shortest_difference(language, &Automaton::new(&back)),
            None,
            "{}",
            text
        );
        text
    }

    #[test]
    fn extended_output() {
        assert_eq!(extended_round_trip(&extended("[a-z]+")), "[a-z]+");
        assert_eq!(extended_round_trip(&extended("a.c")), "a.c");
        assert_eq!(extended_round_trip(&extended("(a|b|c)*")), "[a-c]*");
        assert_eq!(extended_round_trip(&extended("a|")), "a?");
        assert_eq!(extended_round_trip(&extended("ab|cd|")), "(ab|cd)?");
        assert_eq!(extended_round_trip(&extended("ab(ab)*")), "(ab)+");
        assert_eq!(extended_round_trip(&extended("x{3,}")), "xxx+");
        // characters that are operators in the extended syntax are escaped
        assert_eq!(extended_round_trip(&extended("\\.\\+x")), "\\.\\+x");
        assert_eq!(extended_round_trip(&extended("(\\.|\\+)x")), "[+.]x");
    }

    #[test]
    fn extended_output_writes_complements() {
        assert_eq!(
            extended_round_trip(&automaton("a*").complement()),
            "a*[^a].*"
        );
        extended_round_trip(&automaton("(a|b)*abb").complement());
        let no_digit = extended("[ -~]*").product(&extended(".*[0-9].*"), Combine::Minus);
        assert_eq!(extended_round_trip(&no_digit), "[ -/:-~]*");
    }

    #[test]
    fn classic_output_spells_out_sets() {
        // the same merged set, printed as a union
        assert_eq!(round_trip(&automaton("a|b|c|dd")), "a|b|c|dd");
        assert_eq!(round_trip(&automaton("x(a|b|c)")), "x(a|b|c)");
    }

    #[test]
    fn extended_nesting_ignores_classes() {
        assert_eq!(nesting("[(]", Syntax::Extended), 0);
        assert_eq!(nesting("[(]", Syntax::Classic), 1);
        assert_eq!(nesting("([\\]()])", Syntax::Extended), 1);
    }

    #[test]
    fn extended_round_trips_on_random_regexes() {
        use rand::{Rng, SeedableRng};
        let mut rng = rand::rngs::StdRng::seed_from_u64(30);
        let pieces = [
            "a",
            "b",
            ".",
            "[ab]",
            "[^a]",
            "a+",
            "b?",
            "(ab){1,2}",
            "[a-c]*",
            "(a|\\.)",
        ];
        for _ in 0..300 {
            let regex: String = (0..rng.gen_range(1..5))
                .map(|_| pieces[rng.gen_range(0..pieces.len())])
                .collect();
            extended_round_trip(&extended(&regex));
            // and complemented, which needs [^...]
            extended_round_trip(&extended(&regex).complement());
        }
    }

    fn unicode(regex: &str) -> Automaton {
        let options = crate::options::Options {
            syntax: Syntax::Extended,
            alphabet: Alphabet::Unicode,
            ..Default::default()
        };
        Automaton::new(&Regex::with_options(regex, options).unwrap())
    }

    /// Like `extended_round_trip`, over Unicode
    fn unicode_round_trip(language: &Automaton) -> String {
        let text = to_regex(language, Syntax::Extended).unwrap();
        let options = crate::options::Options {
            syntax: Syntax::Extended,
            alphabet: Alphabet::Unicode,
            ..Default::default()
        };
        let back =
            Regex::with_options(&text, options).unwrap_or_else(|e| panic!("{}: {}", text, e));
        assert_eq!(
            shortest_difference(language, &Automaton::new(&back)),
            None,
            "{}",
            text
        );
        text
    }

    #[test]
    fn unicode_output() {
        assert_eq!(unicode_round_trip(&unicode("日本(語)?")), "日本語?");
        assert_eq!(unicode_round_trip(&unicode("[α-ω]+")), "[α-ω]+");
        assert_eq!(
            unicode_round_trip(&unicode("ä").complement()),
            "(([^ä]|ä.).*)?"
        );
        // the classic syntax still writes single characters
        let options = crate::options::Options {
            alphabet: Alphabet::Unicode,
            ..Default::default()
        };
        let classic = Automaton::new(&Regex::with_options("(ä|ö)*", options).unwrap());
        assert_eq!(
            to_regex(&classic, Syntax::Classic),
            Ok("(ä|ö)*".to_string())
        );
    }

    #[test]
    fn unicode_round_trips_on_random_regexes() {
        use rand::{Rng, SeedableRng};
        let mut rng = rand::rngs::StdRng::seed_from_u64(33);
        let pieces = [
            "ä", "a", ".", "[äö]", "[^ä]", "ö+", "日?", "[α-ω]", "(ä|ab)*",
        ];
        for _ in 0..200 {
            let regex: String = (0..rng.gen_range(1..4))
                .map(|_| pieces[rng.gen_range(0..pieces.len())])
                .collect();
            unicode_round_trip(&unicode(&regex));
            unicode_round_trip(&unicode(&regex).complement());
        }
    }

    #[test]
    fn round_trips_on_random_regexes() {
        use rand::{Rng, SeedableRng};
        let mut rng = rand::rngs::StdRng::seed_from_u64(28);
        let pieces = [
            "a", "b", "c", "(a|b)", "(ab)*", "a*", "(b|())", "(a|bc)*", "(c*|a)",
        ];
        for _ in 0..300 {
            let regex: String = (0..rng.gen_range(1..6))
                .map(|_| pieces[rng.gen_range(0..pieces.len())])
                .collect();
            round_trip(&automaton(&regex));
        }
    }
}

//grcov-excl-stop
