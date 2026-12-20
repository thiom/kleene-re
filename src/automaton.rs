//! A complete, explicit DFA, for the operations that need to see the whole
//! automaton at once (listing strings, exporting, minimising, combining
//! languages). Matching a plain regex does not need it: it uses the lazy DFA.

use crate::dfa::{StateId, DFA};
use crate::regex::Regex;
use std::collections::HashMap;

/// How many characters there are: the program works on ASCII
const ASCII: usize = 128;

/// A complete DFA over all ASCII characters: every DFA state reachable from
/// the start, numbered 0.. in breadth-first order (0 is the start).
///
/// The columns of the transition table are the characters in `symbols`, in
/// ASCII order, followed by one more column, "other", that stands for every
/// ASCII character not in `symbols` (they all behave the same). If `symbols`
/// already has all 128 characters there is no "other" column.
#[derive(Debug, PartialEq)]
pub struct Automaton {
    /// The characters with a column of their own, in ASCII order
    pub(crate) symbols: Vec<u8>,
    /// transitions[state][column] = the state reached with that column's
    /// character(s)
    pub(crate) transitions: Vec<Vec<usize>>,
    pub(crate) accepting: Vec<bool>,
}

/// How a product automaton combines the answers of its two parts
#[derive(Clone, Copy, Debug)]
pub enum Combine {
    /// Intersection: both accept
    And,
    /// Difference: the first accepts, the second does not
    Minus,
}

impl Automaton {
    pub(crate) const START: usize = 0;

    /// Builds the reachable part of `regex`'s DFA. The number of states can
    /// be exponential in the length of the regex.
    pub fn new(regex: &Regex) -> Self {
        let dfa = regex.dfa();
        let symbols: Vec<u8> = regex.alphabet().iter().copied().collect();
        // Every character outside the regex leads to the dead state; any one
        // of them computes the "other" column
        let stand_in = (0..ASCII as u8).find(|c| !regex.alphabet().contains(c));
        let columns: Vec<u8> = symbols.iter().copied().chain(stand_in).collect();
        let mut number: HashMap<StateId, usize> = HashMap::from([(DFA::START, 0)]);
        let mut order = vec![DFA::START];
        let mut transitions = Vec::new();
        let mut next_to_visit = 0;
        while next_to_visit < order.len() {
            let state = order[next_to_visit];
            next_to_visit += 1;
            let row = columns
                .iter()
                .map(|&symbol| {
                    let target = dfa.next_state(state, symbol);
                    *number.entry(target).or_insert_with(|| {
                        order.push(target);
                        order.len() - 1
                    })
                })
                .collect();
            transitions.push(row);
        }
        let accepting = order.iter().map(|&state| dfa.is_accepting(state)).collect();
        Automaton {
            symbols,
            transitions,
            accepting,
        }
    }

    /// Is there an "other" column (some ASCII character without its own)?
    #[cfg(test)]
    pub(crate) fn has_other(&self) -> bool {
        self.symbols.len() < ASCII
    }

    /// The column that `character` (ASCII) belongs to
    pub(crate) fn column_of(&self, character: u8) -> usize {
        self.symbols
            .binary_search(&character)
            .unwrap_or(self.symbols.len())
    }

    /// Does the automaton accept `input` (ASCII)?
    pub fn accepts(&self, input: &[u8]) -> bool {
        let mut state = Automaton::START;
        for &byte in input {
            state = self.transitions[state][self.column_of(byte)];
        }
        self.accepting[state]
    }

    /// The same automaton with a column for each of `symbols`, which must
    /// include all of `self.symbols` (in ASCII order). Characters that move
    /// from "other" to a column of their own get a copy of the "other" column
    pub(crate) fn with_symbols(&self, symbols: &[u8]) -> Automaton {
        let other = symbols.len() < ASCII;
        let transitions = self
            .transitions
            .iter()
            .map(|row| {
                let mut new_row: Vec<usize> =
                    symbols.iter().map(|&c| row[self.column_of(c)]).collect();
                if other {
                    new_row.push(row[self.symbols.len()]);
                }
                new_row
            })
            .collect();
        Automaton {
            symbols: symbols.to_vec(),
            transitions,
            accepting: self.accepting.clone(),
        }
    }

    /// The complement: every ASCII string this automaton rejects. The
    /// automaton is complete, so swapping accepting and rejecting is enough
    pub fn complement(&self) -> Automaton {
        Automaton {
            symbols: self.symbols.clone(),
            transitions: self.transitions.clone(),
            accepting: self.accepting.iter().map(|&a| !a).collect(),
        }
    }

    /// The product automaton: its states are pairs (state of `self`, state of
    /// `other`), both read the same characters, and `combine` decides from
    /// the two answers whether a pair accepts. Only pairs reachable from the
    /// start are built, numbered breadth-first
    pub fn product(&self, other: &Automaton, combine: Combine) -> Automaton {
        let mut symbols: Vec<u8> = self.symbols.iter().chain(&other.symbols).copied().collect();
        symbols.sort();
        symbols.dedup();
        let (a, b) = (self.with_symbols(&symbols), other.with_symbols(&symbols));

        let start = (Automaton::START, Automaton::START);
        let mut number: HashMap<(usize, usize), usize> = HashMap::from([(start, 0)]);
        let mut order = vec![start];
        let mut transitions = Vec::new();
        let mut next_to_visit = 0;
        while next_to_visit < order.len() {
            let (p, q) = order[next_to_visit];
            next_to_visit += 1;
            let row = (0..a.transitions[p].len())
                .map(|column| {
                    let target = (a.transitions[p][column], b.transitions[q][column]);
                    *number.entry(target).or_insert_with(|| {
                        order.push(target);
                        order.len() - 1
                    })
                })
                .collect();
            transitions.push(row);
        }
        let accepting = order
            .iter()
            .map(|&(p, q)| match combine {
                Combine::And => a.accepting[p] && b.accepting[q],
                Combine::Minus => a.accepting[p] && !b.accepting[q],
            })
            .collect();
        Automaton {
            symbols,
            transitions,
            accepting,
        }
    }

    /// The number of states, the dead state included. Never 0: there is
    /// always a start state (so there is no `is_empty`; an automaton for the
    /// empty language still has one state)
    #[allow(clippy::len_without_is_empty)]
    pub fn len(&self) -> usize {
        self.transitions.len()
    }

    /// The minimal DFA for the same language (Hopcroft's algorithm).
    ///
    /// States start in two blocks, accepting and non-accepting, and a block
    /// is split whenever some character takes part of it into a block (the
    /// "splitter") and the rest elsewhere: such states can be told apart by
    /// what follows. When no block can be split, each block becomes one
    /// state. Only the smaller half of a split needs to be used as a new
    /// splitter, which makes this O(n log n · σ).
    ///
    /// The result is numbered breadth-first from the start, so it is
    /// canonical: two regexes for the same language (and alphabet) give
    /// identical minimal automata.
    pub fn minimized(&self) -> Automaton {
        let n = self.len();
        let k = self.transitions.first().map_or(0, |row| row.len());
        // predecessors[c][t] = states that go to t with symbols[c]
        let mut predecessors = vec![vec![Vec::new(); n]; k];
        for (state, row) in self.transitions.iter().enumerate() {
            for (c, &target) in row.iter().enumerate() {
                predecessors[c][target].push(state);
            }
        }

        let (accepting, rejecting): (Vec<usize>, Vec<usize>) =
            (0..n).partition(|&state| self.accepting[state]);
        let mut blocks: Vec<Vec<usize>> = [accepting, rejecting]
            .into_iter()
            .filter(|block| !block.is_empty())
            .collect();
        let mut block_of = vec![0; n];
        for (b, block) in blocks.iter().enumerate() {
            for &state in block {
                block_of[state] = b;
            }
        }
        // Splitting by one of two blocks also splits by the other, so the
        // smaller one is enough to start with
        let mut worklist: Vec<usize> = Vec::new();
        let mut in_worklist = vec![false; blocks.len()];
        if blocks.len() == 2 {
            let smaller = if blocks[0].len() <= blocks[1].len() {
                0
            } else {
                1
            };
            worklist.push(smaller);
            in_worklist[smaller] = true;
        }

        let mut marked = vec![false; n];
        while let Some(splitter) = worklist.pop() {
            in_worklist[splitter] = false;
            let splitter_states = blocks[splitter].clone();
            for c in 0..k {
                // The states that go into the splitter with symbol c, by block.
                // A DFA has one transition per state and symbol, so no state
                // is listed twice
                let mut touched: Vec<(usize, Vec<usize>)> = Vec::new();
                let mut index_of: std::collections::HashMap<usize, usize> =
                    std::collections::HashMap::new();
                for &target in &splitter_states {
                    for &state in &predecessors[c][target] {
                        let b = block_of[state];
                        let i = *index_of.entry(b).or_insert_with(|| {
                            touched.push((b, Vec::new()));
                            touched.len() - 1
                        });
                        touched[i].1.push(state);
                    }
                }
                for (b, inside) in touched {
                    if inside.len() == blocks[b].len() {
                        continue; // the whole block goes there: no split
                    }
                    for &state in &inside {
                        marked[state] = true;
                    }
                    let outside: Vec<usize> =
                        blocks[b].iter().copied().filter(|&s| !marked[s]).collect();
                    for &state in &inside {
                        marked[state] = false;
                    }
                    let new_block = blocks.len();
                    for &state in &inside {
                        block_of[state] = new_block;
                    }
                    blocks[b] = outside;
                    blocks.push(inside);
                    in_worklist.push(false);
                    if in_worklist[b] {
                        // both halves must still be used
                        worklist.push(new_block);
                        in_worklist[new_block] = true;
                    } else {
                        let smaller = if blocks[b].len() <= blocks[new_block].len() {
                            b
                        } else {
                            new_block
                        };
                        worklist.push(smaller);
                        in_worklist[smaller] = true;
                    }
                }
            }
        }

        // One state per block, numbered breadth-first from the start's block
        let mut number: Vec<Option<usize>> = vec![None; blocks.len()];
        let mut order = vec![block_of[Automaton::START]];
        number[block_of[Automaton::START]] = Some(0);
        let mut transitions = Vec::new();
        let mut next_to_visit = 0;
        while next_to_visit < order.len() {
            let representative = blocks[order[next_to_visit]][0];
            next_to_visit += 1;
            let row = self.transitions[representative]
                .iter()
                .map(|&target| {
                    let b = block_of[target];
                    *number[b].get_or_insert_with(|| {
                        order.push(b);
                        order.len() - 1
                    })
                })
                .collect();
            transitions.push(row);
        }
        let accepting = order
            .iter()
            .map(|&b| self.accepting[blocks[b][0]])
            .collect();
        Automaton {
            symbols: self.symbols.clone(),
            transitions,
            accepting,
        }
    }

    /// How many states cannot reach acceptance any more (dead states).
    /// The DFA from the subset construction has at most one (the empty set),
    /// and so does the minimal DFA
    pub fn dead_states(&self) -> usize {
        self.live().iter().filter(|&&live| !live).count()
    }

    /// For every state: can an accepting state be reached from it? States
    /// that cannot are dead ends.
    pub(crate) fn live(&self) -> Vec<bool> {
        let mut predecessors = vec![Vec::new(); self.len()];
        for (state, row) in self.transitions.iter().enumerate() {
            for &target in row {
                predecessors[target].push(state);
            }
        }
        let mut live = self.accepting.clone();
        let mut stack: Vec<usize> = (0..self.len()).filter(|&s| live[s]).collect();
        while let Some(state) = stack.pop() {
            for &previous in &predecessors[state] {
                if !live[previous] {
                    live[previous] = true;
                    stack.push(previous);
                }
            }
        }
        live
    }

    /// Is the language infinite? It is exactly when some cycle runs through
    /// live states (every state here is reachable from the start, and live
    /// states reach acceptance, so such a cycle can be repeated forever).
    pub fn is_infinite(&self) -> bool {
        let live = self.live();
        // Iterative depth-first search for a cycle among live states:
        // 0 = not visited, 1 = on the current path, 2 = done
        let mut mark = vec![0u8; self.len()];
        for root in (0..self.len()).filter(|&s| live[s]) {
            if mark[root] != 0 {
                continue;
            }
            let mut stack = vec![(root, 0)];
            mark[root] = 1;
            while let Some(&mut (state, ref mut next_index)) = stack.last_mut() {
                if *next_index < self.symbols.len() {
                    let target = self.transitions[state][*next_index];
                    *next_index += 1;
                    if !live[target] {
                        continue;
                    }
                    match mark[target] {
                        1 => return true,
                        0 => {
                            mark[target] = 1;
                            stack.push((target, 0));
                        }
                        _ => {}
                    }
                } else {
                    mark[state] = 2;
                    stack.pop();
                }
            }
        }
        false
    }

    /// The states from which an accepting state is reached in exactly one
    /// more step than from the states in `previous`, i.e. given the states
    /// that accept in exactly k steps, the ones that accept in k + 1
    pub(crate) fn accept_in_one_more_step(&self, previous: &[bool]) -> Vec<bool> {
        self.transitions
            .iter()
            .map(|row| row.iter().any(|&target| previous[target]))
            .collect()
    }
}

//grcov-excl-start

#[cfg(test)]
mod tests {
    use super::*;

    fn automaton(regex: &str) -> Automaton {
        Automaton::new(&Regex::new(regex).unwrap())
    }

    #[test]
    fn states_and_transitions() {
        // a(b|c)*: start, after a (accepting), after b or c (accepting),
        // possibly split by the NFA labels, plus the dead state
        let a = automaton("a(b|c)*");
        assert_eq!(a.symbols, b"abc");
        assert!(!a.accepting[Automaton::START]);
        let after_a = a.transitions[Automaton::START][0];
        assert!(a.accepting[after_a]);
        // b from the start leads to the dead state, which loops
        let dead = a.transitions[Automaton::START][1];
        assert!(!a.accepting[dead]);
        assert!(a.transitions[dead].iter().all(|&t| t == dead));
        assert!(a.len() <= 5);
    }

    #[test]
    fn live_states() {
        let a = automaton("ab");
        let live = a.live();
        assert!(live[Automaton::START]);
        // the dead state (reached with b from the start) is not live
        assert!(!live[a.transitions[Automaton::START][1]]);
    }

    #[test]
    fn finite_and_infinite_languages() {
        for regex in ["", "()", "a", "ab|c", "(a|b)(a|b)(a|b)", "colo(u|)r", "()*"] {
            assert!(!automaton(regex).is_infinite(), "{}", regex);
        }
        for regex in ["a*", "a(b|c)*", "(ab)*c", "x(y|z*)"] {
            assert!(automaton(regex).is_infinite(), "{}", regex);
        }
        // the dead state loops, but that loop does not make it infinite
        assert!(!automaton("abc").is_infinite());
    }

    /// Runs `automaton` on `input`; characters outside its symbols reject
    fn accepts(automaton: &Automaton, input: &str) -> bool {
        let mut state = Automaton::START;
        for byte in input.bytes() {
            match automaton.symbols.iter().position(|&s| s == byte) {
                Some(c) => state = automaton.transitions[state][c],
                None => return false,
            }
        }
        automaton.accepting[state]
    }

    #[test]
    fn minimal_sizes() {
        let cases = [
            // (regex, states of the minimal DFA, of which dead). The DFAs
            // are complete over all of ASCII, so any character outside the
            // regex leads to a dead state
            ("(a|b)*", 2, 1),
            ("a*", 2, 1),
            ("a(b|c)*", 3, 1),
            ("(a|b)*abb", 5, 1), // the classic textbook example, plus dead
            ("ab|ac", 4, 1),
            ("", 2, 1),
            ("x", 3, 1),
        ];
        for (regex, states, dead) in cases {
            let minimal = automaton(regex).minimized();
            assert_eq!(minimal.len(), states, "{}", regex);
            assert_eq!(minimal.dead_states(), dead, "{}", regex);
        }
    }

    #[test]
    fn minimisation_merges_equivalent_states() {
        // the subset construction gives (a|b)* three states that behave
        // alike (plus the dead state)
        let dfa = automaton("(a|b)*");
        assert_eq!(dfa.len(), 4);
        assert_eq!(dfa.minimized().len(), 2);
    }

    #[test]
    fn nth_character_from_the_end_needs_2_to_the_n_states() {
        for n in 1..=5 {
            let regex = format!("(a|b)*a{}", "(a|b)".repeat(n - 1));
            // 2^n live states, plus the dead state for other characters
            assert_eq!(
                automaton(&regex).minimized().len(),
                (1 << n) + 1,
                "n = {}",
                n
            );
        }
    }

    #[test]
    fn minimal_automata_of_equivalent_regexes_are_identical() {
        let pairs = [
            ("(a|b)*", "(a*b*)*"),
            ("a*", "a**"),
            ("(ab)*a", "a(ba)*"),
            ("colo(u|)r", "color|colour"),
            ("(a|b)*abb", "(a|b)*(abb)"),
        ];
        for (first, second) in pairs {
            assert_eq!(
                automaton(first).minimized(),
                automaton(second).minimized(),
                "{} vs {}",
                first,
                second
            );
        }
    }

    #[test]
    fn minimisation_keeps_the_language() {
        let regexes = [
            "a(b|c)*",
            "(a|b)*abb",
            "(ab|ba)*",
            "x(y|z*)",
            "(0|(-|)(1|2)(0|1|2)*)",
        ];
        let inputs = [
            "", "a", "ab", "abb", "aabb", "abab", "ba", "abc", "acb", "x", "xy", "xzz", "0", "-1",
            "-0", "120", "012", "babb",
        ];
        for regex in regexes {
            let dfa = automaton(regex);
            let minimal = dfa.minimized();
            assert!(minimal.len() <= dfa.len());
            for input in inputs {
                assert_eq!(
                    accepts(&minimal, input),
                    accepts(&dfa, input),
                    "{} {:?}",
                    regex,
                    input
                );
            }
        }
    }

    /// The number of states of the minimal DFA by Moore's algorithm: split
    /// by (own class, classes of the successors) until nothing changes.
    /// Slow but simple, as a check on Hopcroft's algorithm
    fn moore_size(automaton: &Automaton) -> usize {
        let mut class: Vec<usize> = automaton.accepting.iter().map(|&a| a as usize).collect();
        loop {
            let signatures: Vec<(usize, Vec<usize>)> = (0..automaton.len())
                .map(|s| {
                    let next = automaton.transitions[s].iter().map(|&t| class[t]).collect();
                    (class[s], next)
                })
                .collect();
            let mut ids = std::collections::HashMap::new();
            let refined: Vec<usize> = signatures
                .iter()
                .map(|sig| {
                    let next_id = ids.len();
                    *ids.entry(sig.clone()).or_insert(next_id)
                })
                .collect();
            let count = ids.len();
            let previous = class.iter().collect::<std::collections::HashSet<_>>().len();
            class = refined;
            if count == previous {
                return count;
            }
        }
    }

    /// A random regex over {a, b, c} of the given depth
    fn random_regex(rng: &mut impl rand::Rng, depth: u32) -> String {
        let choice = if depth == 0 { 0 } else { rng.gen_range(0..5) };
        match choice {
            0 => ["a", "b", "c", "()"][rng.gen_range(0..4)].to_string(),
            1 => format!(
                "{}{}",
                random_regex(rng, depth - 1),
                random_regex(rng, depth - 1)
            ),
            2 => format!(
                "({}|{})",
                random_regex(rng, depth - 1),
                random_regex(rng, depth - 1)
            ),
            3 => format!("({})*", random_regex(rng, depth - 1)),
            _ => random_regex(rng, depth - 1),
        }
    }

    #[test]
    fn hopcroft_agrees_with_moore_on_random_regexes() {
        use rand::SeedableRng;
        let mut rng = rand::rngs::StdRng::seed_from_u64(25);
        for _ in 0..500 {
            let regex = random_regex(&mut rng, 5);
            let dfa = automaton(&regex);
            let minimal = dfa.minimized();
            assert_eq!(minimal.len(), moore_size(&dfa), "{}", regex);
            // and the minimal one cannot be reduced further
            assert_eq!(moore_size(&minimal), minimal.len(), "{}", regex);
        }
    }

    #[test]
    fn minimising_twice_changes_nothing() {
        for regex in ["a(b|c)*", "(a|b)*abb", "(ab|ba)*"] {
            let once = automaton(regex).minimized();
            assert_eq!(once.minimized(), once, "{}", regex);
        }
    }

    #[test]
    fn accept_in_exactly_k_steps() {
        let a = automaton("aaa|b");
        let mut exact = a.accepting.clone(); // k = 0
        let mut start_lengths = Vec::new();
        for k in 0..5 {
            if exact[Automaton::START] {
                start_lengths.push(k);
            }
            exact = a.accept_in_one_more_step(&exact);
        }
        assert_eq!(start_lengths, [1, 3]);
    }
}

//grcov-excl-stop
