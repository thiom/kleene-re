use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};

/// Index of a DFA state in the cache
pub type StateId = usize;

/// Deterministic finite automaton
/// https://en.wikipedia.org/wiki/Deterministic_finite_automaton
///
/// A DFA state is a set of NFA states. The states and transitions are built
/// lazily, only when the input reaches them, and cached: the first time a
/// (state, character) pair is seen, the next state is computed with
/// `transitions`; after that it is a single table lookup.
pub struct DFA {
    pub accept_states: HashSet<i32>,
    pub transitions: Box<dyn Fn(HashSet<i32>, u8) -> HashSet<i32> + Send>,
    cache: RefCell<Cache>,
}

/// The DFA states and transitions discovered so far
#[derive(Default)]
struct Cache {
    /// NFA state set -> its id. BTreeSet because HashSet is not hashable
    ids: HashMap<BTreeSet<i32>, StateId>,
    /// id -> NFA state set
    states: Vec<HashSet<i32>>,
    /// id -> does the set contain an NFA accept state
    accepting: Vec<bool>,
    /// id -> the set is empty, i.e. nothing can be accepted any more
    dead: Vec<bool>,
    /// (id, character) -> id of the next state
    next: HashMap<(StateId, u8), StateId>,
}

impl DFA {
    /// The start state is always the first state in the cache
    pub const START: StateId = 0;

    pub fn new(
        start_state: HashSet<i32>,
        accept_states: HashSet<i32>,
        transitions: Box<dyn Fn(HashSet<i32>, u8) -> HashSet<i32> + Send>,
    ) -> Self {
        let dfa = DFA {
            accept_states,
            transitions,
            cache: RefCell::new(Cache::default()),
        };
        dfa.state_id(start_state);
        dfa
    }

    pub fn recognizer(&self) -> Recognizer<'_> {
        Recognizer::new(self)
    }

    /// Computes the next state without the cache
    pub fn get_transition(&self, state: HashSet<i32>, character: u8) -> HashSet<i32> {
        (self.transitions)(state, character)
    }

    /// Returns the id of a set of NFA states, adding it to the cache if new
    fn state_id(&self, set: HashSet<i32>) -> StateId {
        let key: BTreeSet<i32> = set.iter().copied().collect();
        let mut cache = self.cache.borrow_mut();
        if let Some(&id) = cache.ids.get(&key) {
            return id;
        }
        let id = cache.states.len();
        cache.accepting.push(!set.is_disjoint(&self.accept_states));
        cache.dead.push(set.is_empty());
        cache.states.push(set);
        cache.ids.insert(key, id);
        id
    }

    /// The state reached from `state` with `character`, computed once and cached
    pub(crate) fn next_state(&self, state: StateId, character: u8) -> StateId {
        if let Some(&next) = self.cache.borrow().next.get(&(state, character)) {
            return next;
        }
        let set = self.cache.borrow().states[state].clone();
        let next = self.state_id(self.get_transition(set, character));
        self.cache
            .borrow_mut()
            .next
            .insert((state, character), next);
        next
    }

    pub(crate) fn is_accepting(&self, state: StateId) -> bool {
        self.cache.borrow().accepting[state]
    }

    fn is_dead(&self, state: StateId) -> bool {
        self.cache.borrow().dead[state]
    }

    /// The NFA states in the start state
    #[cfg(test)]
    pub fn start_state(&self) -> HashSet<i32> {
        self.cache.borrow().states[DFA::START].clone()
    }

    #[cfg(test)]
    fn cached_states(&self) -> usize {
        self.cache.borrow().states.len()
    }
}

/// The runtime for recognizing the input strings
pub struct Recognizer<'a> {
    dfa: &'a DFA,
    current_state: StateId,
}

impl<'a> Recognizer<'a> {
    pub fn new(dfa: &'a DFA) -> Self {
        Recognizer {
            dfa,
            current_state: DFA::START,
        }
    }

    fn make_transition(&mut self, character: u8) {
        self.current_state = self.dfa.next_state(self.current_state, character)
    }

    /// Check if the current state is an accept state
    fn is_accept_state(&self) -> bool {
        self.dfa.is_accepting(self.current_state)
    }

    /// Make transitions along the dfa given by the input string and check if
    /// We end up in an accept state
    pub fn accepts(&mut self, input: &[u8]) -> bool {
        for &symbol in input {
            self.make_transition(symbol);
            // No way out of the dead state: the rest of the input can't change the answer
            if self.dfa.is_dead(self.current_state) {
                return false;
            }
        }
        self.is_accept_state()
    }
}

#[cfg(test)]
mod tests {
    use crate::parser::Parser;
    use crate::scanner::Scanner;

    #[test]
    fn is_accept_state() {
        let regex = "ab".to_string();
        let scanner = Scanner::new(regex);
        let mut parser = Parser::new(scanner);
        let nfa = parser.expr();
        assert!(nfa.is_ok());
        let dfa = nfa.unwrap().to_dfa();
        let mut recognizer = dfa.recognizer();
        recognizer.make_transition('a' as u8);
        assert!(!recognizer.is_accept_state());
        recognizer.make_transition('b' as u8);
        assert!(recognizer.is_accept_state());
    }

    #[test]
    fn accepts() {
        let regex = "ab".to_string();
        let scanner = Scanner::new(regex);
        let mut parser = Parser::new(scanner);
        let nfa = parser.expr();
        assert!(nfa.is_ok());
        let dfa = nfa.unwrap().to_dfa();
        let mut recognizer = dfa.recognizer();
        let input = "ab".to_string().into_bytes();
        assert!(recognizer.accepts(&input));
    }

    #[test]
    fn rejects() {
        let regex = "ab".to_string();
        let scanner = Scanner::new(regex);
        let mut parser = Parser::new(scanner);
        let nfa = parser.expr();
        assert!(nfa.is_ok());
        let dfa = nfa.unwrap().to_dfa();
        let mut recognizer = dfa.recognizer();
        let input = "a".to_string().into_bytes();
        assert!(!recognizer.accepts(&input));
    }

    #[test]
    fn get_transition() {
        let regex = "ab".to_string();
        let scanner = Scanner::new(regex);
        let mut parser = Parser::new(scanner);
        let nfa = parser.expr();
        assert!(nfa.is_ok());
        let dfa = nfa.unwrap().to_dfa();
        let state = dfa.get_transition(dfa.start_state(), 'a' as u8);
        assert!(state.contains(&mut 3));
    }

    fn dfa_for(regex: &str) -> crate::dfa::DFA {
        let mut parser = Parser::new(Scanner::new(regex.to_string()));
        parser.expr().unwrap().to_dfa()
    }

    #[test]
    fn only_the_start_state_is_built_up_front() {
        let dfa = dfa_for("a(b|c)*");
        assert_eq!(dfa.cached_states(), 1);
    }

    #[test]
    fn states_are_reused() {
        // a(b|c)* has 4 reachable DFA states plus the dead state (architecture.md 8.2)
        let dfa = dfa_for("a(b|c)*");
        let long: String = "a".to_string() + &"bc".repeat(10_000);
        assert!(dfa.recognizer().accepts(long.as_bytes()));
        assert_eq!(dfa.cached_states(), 4);
        assert!(!dfa.recognizer().accepts(b"ad"));
        assert_eq!(dfa.cached_states(), 5);
    }

    #[test]
    fn cached_transitions_give_the_same_answers() {
        let dfa = dfa_for("(ab|a)*b");
        let cases: [(&str, bool); 6] = [
            ("b", true),
            ("abb", true),
            ("aab", true),
            ("ab", true),
            ("a", false),
            ("ba", false),
        ];
        // Second round runs entirely from the cache
        for _ in 0..2 {
            for (input, expected) in cases {
                assert_eq!(
                    dfa.recognizer().accepts(input.as_bytes()),
                    expected,
                    "{}",
                    input
                );
            }
        }
    }

    #[test]
    fn dead_state_rejects_early() {
        let dfa = dfa_for("ab");
        let mut recognizer = dfa.recognizer();
        // 'x' leads to the dead state; nothing after it can make the string accepted
        assert!(!recognizer.accepts(b"xab"));
        assert!(dfa.is_dead(recognizer.current_state));
    }
}
