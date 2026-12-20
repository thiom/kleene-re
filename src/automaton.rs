//! A complete, explicit DFA of a regex, for the operations that need to see
//! the whole automaton at once (listing strings, exporting, minimising,
//! counting). Matching does not need it: it uses the lazy DFA directly.

use crate::dfa::{StateId, DFA};
use crate::regex::Regex;
use std::collections::HashMap;

/// Every DFA state reachable from the start, numbered 0.. in breadth-first
/// order (0 is the start), with all transitions on the regex's alphabet.
/// Characters outside the alphabet always lead to the dead state and are
/// left out.
pub struct Automaton {
    /// The characters of the regex, in ASCII order
    pub symbols: Vec<u8>,
    /// transitions[state][i] = state reached with symbols[i]
    pub transitions: Vec<Vec<usize>>,
    pub accepting: Vec<bool>,
}

impl Automaton {
    pub const START: usize = 0;

    /// Builds the reachable part of `regex`'s DFA. The number of states can
    /// be exponential in the length of the regex.
    pub fn new(regex: &Regex) -> Self {
        let dfa = regex.dfa();
        let symbols: Vec<u8> = regex.alphabet().iter().copied().collect();
        let mut number: HashMap<StateId, usize> = HashMap::from([(DFA::START, 0)]);
        let mut order = vec![DFA::START];
        let mut transitions = Vec::new();
        let mut next_to_visit = 0;
        while next_to_visit < order.len() {
            let state = order[next_to_visit];
            next_to_visit += 1;
            let row = symbols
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

    pub fn len(&self) -> usize {
        self.transitions.len()
    }

    /// For every state: can an accepting state be reached from it? States
    /// that cannot are dead ends.
    pub fn live(&self) -> Vec<bool> {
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
    pub fn accept_in_one_more_step(&self, previous: &[bool]) -> Vec<bool> {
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
