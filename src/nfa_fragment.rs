use crate::nfa::NFA;
use std::collections::{HashMap, HashSet};

/// (state, symbol) -> target states; symbol `None` is an ε-transition
type Transitions = HashMap<(i32, Option<u8>), HashSet<i32>>;

#[derive(Debug)]
pub struct NFAFragment {
    pub start_state: i32,
    pub accept_states: HashSet<i32>,
    transitions: Transitions,
}

/// An intermediate stage for processing the AST.
///
/// The operators consume their operand fragments and reuse their transition
/// tables instead of copying them: when two fragments are combined, the
/// smaller table is moved into the larger one. Every transition is therefore
/// moved O(log m) times at most, and building the whole NFA takes
/// O(m log m) for a regex of length m.
impl NFAFragment {
    pub fn new(start_state: i32, accept_states: HashSet<i32>) -> Self {
        NFAFragment {
            start_state,
            accept_states,
            transitions: HashMap::new(),
        }
    }

    /// Creates a transitions for a given symbol between states: from -> to
    pub fn create_transition(&mut self, from: i32, character: Option<u8>, to: i32) {
        self.transitions
            .entry((from, character))
            .or_default()
            .insert(to);
    }

    /// '|' operator in the regex: a new start state `start` with an
    /// ε-transition to each alternative; the accept states of all
    /// alternatives accept
    pub fn union_all(alternatives: Vec<NFAFragment>, start: i32) -> Self {
        let mut alternatives = alternatives.into_iter();
        let mut result = alternatives
            .next()
            .expect("a union has at least one alternative");
        result.create_transition(start, None, result.start_state);
        for other in alternatives {
            let other_start = other.start_state;
            let other_accepts = result.absorb(other);
            let own_accepts = std::mem::take(&mut result.accept_states);
            result.accept_states = merge_sets(own_accepts, other_accepts);
            result.create_transition(start, None, other_start);
        }
        result.start_state = start;
        result
    }

    /// Concatenation in the regex: ε-transitions from the accept states of
    /// this fragment to the start of `other`, whose accept states accept
    pub fn concat(mut self, other: NFAFragment) -> Self {
        self.connect_accepts_to(other.start_state);
        self.accept_states = self.absorb(other);
        self
    }

    /// '*' operator in the regex: a new accepting start state `start`
    /// (zero repetitions) and ε-transitions from the accept states back to
    /// the old start state (more repetitions)
    pub fn star(mut self, start: i32) -> Self {
        let old_start = self.start_state;
        self.connect_accepts_to(old_start);
        self.create_transition(start, None, old_start);
        self.accept_states.insert(start);
        self.start_state = start;
        self
    }

    /// Moves the transitions of `other` into this fragment and returns the
    /// accept states of `other`. Start and accept states of `self` are
    /// left to the caller.
    fn absorb(&mut self, other: NFAFragment) -> HashSet<i32> {
        let NFAFragment {
            transitions: mut smaller,
            accept_states,
            ..
        } = other;
        if smaller.len() > self.transitions.len() {
            std::mem::swap(&mut self.transitions, &mut smaller);
        }
        // State labels are unique across fragments, so keys never actually
        // collide; extend() keeps every target even if they did
        for (key, to_states) in smaller {
            self.transitions.entry(key).or_default().extend(to_states);
        }
        accept_states
    }

    /// Adds an ε-transition from every accept state to `target`
    fn connect_accepts_to(&mut self, target: i32) {
        for &state in &self.accept_states {
            self.transitions
                .entry((state, None))
                .or_default()
                .insert(target);
        }
    }

    /// Every transition as (from, symbol, to), sorted; symbol `None` is ε
    pub fn edges(&self) -> Vec<(i32, Option<u8>, i32)> {
        let mut edges: Vec<(i32, Option<u8>, i32)> = self
            .transitions
            .iter()
            .flat_map(|(&(from, symbol), targets)| {
                targets.iter().map(move |&to| (from, symbol, to))
            })
            .collect();
        edges.sort();
        edges
    }

    /// Converts the fragment into NFA
    pub fn to_nfa(self) -> NFA {
        let accepts_copy = self.accept_states.clone();
        let start_copy = self.start_state;
        let t = move |start: i32, character: Option<u8>| match self
            .transitions
            .get(&(start, character))
        {
            None => Err("Can't make transitions".to_string()),
            Some(to_states) => Ok(to_states.clone()),
        };
        NFA::new(start_copy, accepts_copy, Box::new(t))
    }
}

/// Union of two sets, inserting the smaller one into the larger one
fn merge_sets(mut a: HashSet<i32>, mut b: HashSet<i32>) -> HashSet<i32> {
    if a.len() < b.len() {
        std::mem::swap(&mut a, &mut b);
    }
    a.extend(b);
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(states: &[i32]) -> HashSet<i32> {
        states.iter().copied().collect()
    }

    /// A fragment for a single character: start -c-> accept
    fn character(start: i32, c: u8, accept: i32) -> NFAFragment {
        let mut fragment = NFAFragment::new(start, set(&[accept]));
        fragment.create_transition(start, Some(c), accept);
        fragment
    }

    fn targets(fragment: &NFAFragment, from: i32, symbol: Option<u8>) -> HashSet<i32> {
        fragment
            .transitions
            .get(&(from, symbol))
            .cloned()
            .unwrap_or_default()
    }

    #[test]
    fn union() {
        let fragment =
            NFAFragment::union_all(vec![character(2, b'a', 3), character(4, b'b', 5)], 6);
        assert_eq!(fragment.start_state, 6);
        assert_eq!(fragment.accept_states, set(&[3, 5]));
        assert_eq!(targets(&fragment, 6, None), set(&[2, 4]));
        assert_eq!(targets(&fragment, 2, Some(b'a')), set(&[3]));
        assert_eq!(targets(&fragment, 4, Some(b'b')), set(&[5]));
    }

    #[test]
    fn union_of_many() {
        let alternatives = (0..5)
            .map(|i| character(2 * i + 2, b'a' + i as u8, 2 * i + 3))
            .collect();
        let fragment = NFAFragment::union_all(alternatives, 100);
        assert_eq!(fragment.start_state, 100);
        assert_eq!(fragment.accept_states, set(&[3, 5, 7, 9, 11]));
        assert_eq!(targets(&fragment, 100, None), set(&[2, 4, 6, 8, 10]));
        assert_eq!(targets(&fragment, 10, Some(b'e')), set(&[11]));
    }

    #[test]
    fn concat() {
        let fragment = character(2, b'a', 3).concat(character(4, b'b', 5));
        assert_eq!(fragment.start_state, 2);
        assert_eq!(fragment.accept_states, set(&[5]));
        assert_eq!(targets(&fragment, 3, None), set(&[4]));
        assert_eq!(targets(&fragment, 2, Some(b'a')), set(&[3]));
        assert_eq!(targets(&fragment, 4, Some(b'b')), set(&[5]));
    }

    #[test]
    fn star() {
        let fragment = character(2, b'a', 3).star(4);
        assert_eq!(fragment.start_state, 4);
        assert_eq!(fragment.accept_states, set(&[3, 4]));
        assert_eq!(targets(&fragment, 4, None), set(&[2]));
        assert_eq!(targets(&fragment, 3, None), set(&[2]));
        assert_eq!(targets(&fragment, 2, Some(b'a')), set(&[3]));
    }

    #[test]
    fn combining_keeps_every_transition_of_both_sides() {
        // the bigger table is reused whichever side it is on
        let small = character(2, b'a', 3);
        let big = character(4, b'b', 5).concat(character(6, b'c', 7));
        for fragment in [
            small.concat(big),
            character(4, b'b', 5)
                .concat(character(6, b'c', 7))
                .concat(character(2, b'a', 3)),
        ] {
            assert_eq!(targets(&fragment, 2, Some(b'a')), set(&[3]));
            assert_eq!(targets(&fragment, 4, Some(b'b')), set(&[5]));
            assert_eq!(targets(&fragment, 6, Some(b'c')), set(&[7]));
            assert_eq!(targets(&fragment, 5, None), set(&[6]));
        }
    }
}
