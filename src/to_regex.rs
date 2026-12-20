//! From an automaton back to a regular expression (`--to-regex`), by state
//! elimination

use crate::automaton::Automaton;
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
    Char(u8),
    /// Two or more alternatives, sorted, no duplicates, no nested unions
    Union(Rc<Vec<Expr>>),
    /// Two or more items, no nested concatenations, no ε
    Concat(Rc<Vec<Expr>>),
    Star(Rc<Expr>),
}

/// r | s, simplified: ∅ disappears, nested unions are flattened, duplicates
/// removed, and ε is dropped when another alternative is a star (which
/// already contains ε)
fn union(r: Expr, s: Expr) -> Expr {
    let mut alternatives = Vec::new();
    for e in [r, s] {
        match e {
            Expr::Nothing => {}
            Expr::Union(inner) => alternatives.extend(inner.iter().cloned()),
            other => alternatives.push(other),
        }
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
    /// ("other"): writing them out needs a union of up to 128 characters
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
pub fn to_regex(automaton: &Automaton) -> Result<String, ToRegexError> {
    let minimal = automaton.minimized();
    let live = minimal.live();
    if !live[Automaton::START] {
        return Err(ToRegexError::EmptyLanguage);
    }
    let mut graph = Graph::new(minimal.len() + 2);
    let (start, end) = (minimal.len(), minimal.len() + 1);
    graph.add(start, Automaton::START, Expr::Empty, 2)?;
    for state in (0..minimal.len()).filter(|&s| live[s]) {
        if minimal.accepting[state] {
            graph.add(state, end, Expr::Empty, 2)?;
        }
        for (column, &target) in minimal.transitions[state].iter().enumerate() {
            if !live[target] {
                continue;
            }
            match minimal.symbols.get(column) {
                Some(&character) => graph.add(state, target, Expr::Char(character), 2)?,
                None => return Err(ToRegexError::OtherCharacters),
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
        Some(regex) => print(&regex, Level::Union),
    };
    // A regex the program itself cannot read back is no use
    if nesting(&text) > Parser::MAX_DEPTH {
        return Err(ToRegexError::TooDeep);
    }
    Ok(text)
}

/// The deepest nesting of parentheses in a regex (escaped ones do not count)
fn nesting(text: &str) -> usize {
    let (mut depth, mut deepest, mut escaped) = (0usize, 0, false);
    for c in text.chars() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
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

fn print(e: &Expr, level: Level) -> String {
    match e {
        // ∅ never reaches the printer: it disappears in union and concat,
        // and an empty result is reported as an error
        Expr::Nothing => unreachable!("∅ is never printed"),
        Expr::Empty => "()".to_string(),
        Expr::Char(c) => escaped(*c),
        Expr::Union(alternatives) => {
            // ε is written as an empty alternative, last: (color|colour)
            // stays as it is, and (u|ε) becomes (u|)
            let mut parts: Vec<String> = alternatives
                .iter()
                .filter(|a| **a != Expr::Empty)
                .map(|a| print(a, Level::Union))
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
            let text: String = items.iter().map(|i| print(i, Level::Concat)).collect();
            if level == Level::Star {
                format!("({})", text)
            } else {
                text
            }
        }
        Expr::Star(operand) => format!("{}*", print(operand, Level::Star)),
    }
}

/// A character as it is written in a regex: the operators and the backslash
/// need a backslash
fn escaped(c: u8) -> String {
    match c {
        b'|' | b'*' | b'(' | b')' | b'\\' => format!("\\{}", c as char),
        _ => (c as char).to_string(),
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
        let text = to_regex(language).unwrap();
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
        assert_eq!(to_regex(&nothing), Err(ToRegexError::EmptyLanguage));
        assert_eq!(
            to_regex(&automaton("a*").complement()),
            Err(ToRegexError::OtherCharacters)
        );
        // a complement that stays within the regexes' characters works
        let within = automaton("(a|b)*").product(&automaton("a*").complement(), Combine::And);
        round_trip(&within);
    }

    #[test]
    fn simplifications() {
        let a = || Expr::Char(b'a');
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
        assert_eq!(to_regex(&automaton(&regex)), Err(ToRegexError::TooLong));
        // the 3rd from the end is still fine
        round_trip(&automaton("(a|b)*a(a|b)(a|b)"));
    }

    #[test]
    fn nesting_counts_parentheses_but_not_escaped_ones() {
        assert_eq!(nesting("a"), 0);
        assert_eq!(nesting("(a(b))*c"), 2);
        assert_eq!(nesting("\\(\\(a"), 0);
        assert_eq!(nesting("\\\\(a)"), 1);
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
