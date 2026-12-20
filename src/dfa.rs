use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// A DFA state's NFA states, sorted: one copy, shared by the cache's index
/// and its list of states
type StateSet = Arc<[i32]>;

/// Index of a DFA state in the cache
pub type StateId = usize;

/// Deterministic finite automaton
/// https://en.wikipedia.org/wiki/Deterministic_finite_automaton
///
/// A DFA state is a set of NFA states. The states and transitions are built
/// lazily, only when the input reaches them, and cached: the first time a
/// (state, character) pair is seen, the next state is computed with
/// `transitions`; after that it is a single table lookup.
///
/// While matching, the cache holds at most `limit` states (and
/// `TRANSITIONS_PER_STATE` times as many transitions). When it is full and
/// another state is needed, it is emptied and filled again from the start
/// state: answers stay the same, and memory stays bounded however much
/// input goes through one DFA
pub struct DFA {
    pub accept_states: HashSet<i32>,
    pub transitions: Box<dyn Fn(&[i32], char) -> HashSet<i32> + Send>,
    cache: RefCell<Cache>,
    /// The start state's NFA states, to put back after emptying the cache
    start: StateSet,
    /// The most DFA states the cache holds while matching
    limit: usize,
}

/// How many transitions the cache may hold per state of its limit, on
/// average: with Unicode input, one state can be left with many different
/// characters
pub const TRANSITIONS_PER_STATE: usize = 64;

/// The DFA states and transitions discovered so far
#[derive(Default)]
struct Cache {
    /// NFA state set -> its id
    ids: HashMap<StateSet, StateId>,
    /// id -> NFA state set
    states: Vec<StateSet>,
    /// id -> does the set contain an NFA accept state
    accepting: Vec<bool>,
    /// id -> the set is empty, i.e. nothing can be accepted any more
    dead: Vec<bool>,
    /// (id, character) -> id of the next state
    next: HashMap<(StateId, char), StateId>,
    /// How many times the cache has been emptied
    clears: usize,
}

impl DFA {
    /// The start state is always the first state in the cache
    pub const START: StateId = 0;

    pub fn new(
        start_state: HashSet<i32>,
        accept_states: HashSet<i32>,
        transitions: Box<dyn Fn(&[i32], char) -> HashSet<i32> + Send>,
    ) -> Self {
        let start = sorted(start_state);
        let dfa = DFA {
            accept_states,
            transitions,
            cache: RefCell::new(Cache::default()),
            start: start.clone(),
            limit: crate::options::DEFAULT_CACHE_LIMIT,
        };
        dfa.state_id(start);
        dfa
    }

    /// Sets the most DFA states the cache holds while matching (at least 2:
    /// the start state and one more)
    pub fn set_limit(&mut self, limit: usize) {
        self.limit = limit.max(2);
    }

    /// Empties the cache and puts the start state back, as `START`
    fn clear(&self) {
        {
            let mut cache = self.cache.borrow_mut();
            let clears = cache.clears + 1;
            *cache = Cache {
                clears,
                ..Cache::default()
            };
        }
        self.state_id(self.start.clone());
    }

    pub fn recognizer(&self) -> Recognizer<'_> {
        Recognizer::new(self)
    }

    /// Computes the next state without the cache
    pub fn get_transition(&self, state: &[i32], character: char) -> StateSet {
        sorted((self.transitions)(state, character))
    }

    /// Returns the id of a set of NFA states, adding it to the cache if new
    fn state_id(&self, set: StateSet) -> StateId {
        let mut cache = self.cache.borrow_mut();
        if let Some(&id) = cache.ids.get(&set) {
            return id;
        }
        let id = cache.states.len();
        cache
            .accepting
            .push(set.iter().any(|state| self.accept_states.contains(state)));
        cache.dead.push(set.is_empty());
        cache.states.push(set.clone());
        cache.ids.insert(set, id);
        id
    }

    /// The state reached from `state` with `character`, computed once and cached
    pub(crate) fn next_state(&self, state: StateId, character: char) -> StateId {
        if let Some(&next) = self.cache.borrow().next.get(&(state, character)) {
            return next;
        }
        let set = self.cache.borrow().states[state].clone();
        let next = self.state_id(self.get_transition(&set, character));
        self.cache
            .borrow_mut()
            .next
            .insert((state, character), next);
        next
    }

    /// Like `next_state`, but within the cache limit: if the next state is
    /// new and the cache is full, the cache is emptied first. The returned
    /// id is valid, but ids from before may not be any more, so this is only
    /// for walking one string (`Recognizer`), never for exploring the whole
    /// DFA (`Automaton::new` uses `next_state`)
    fn step(&self, state: StateId, character: char) -> StateId {
        if let Some(&next) = self.cache.borrow().next.get(&(state, character)) {
            return next;
        }
        let set = self.cache.borrow().states[state].clone();
        let next_set = self.get_transition(&set, character);
        let full = {
            let cache = self.cache.borrow();
            let new_state = !cache.ids.contains_key(&next_set);
            (new_state && cache.states.len() >= self.limit)
                || cache.next.len() >= self.limit * TRANSITIONS_PER_STATE
        };
        if full {
            // `state` has no id any more: the transition is not stored
            self.clear();
            return self.state_id(next_set);
        }
        let next = self.state_id(next_set);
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
        self.cache.borrow().states[DFA::START]
            .iter()
            .copied()
            .collect()
    }

    /// How many DFA states the cache holds now
    pub(crate) fn cached_states(&self) -> usize {
        self.cache.borrow().states.len()
    }

    /// How many times the cache has been emptied
    pub(crate) fn cache_clears(&self) -> usize {
        self.cache.borrow().clears
    }
}

/// A set of NFA states as a sorted slice
fn sorted(set: HashSet<i32>) -> StateSet {
    let mut states: Vec<i32> = set.into_iter().collect();
    states.sort_unstable();
    states.into()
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

    fn make_transition(&mut self, character: char) {
        self.current_state = self.dfa.step(self.current_state, character)
    }

    /// Check if the current state is an accept state
    fn is_accept_state(&self) -> bool {
        self.dfa.is_accepting(self.current_state)
    }

    /// Make transitions along the dfa given by the input string and check if
    /// We end up in an accept state
    pub fn accepts(&mut self, input: &str) -> bool {
        for symbol in input.chars() {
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
        recognizer.make_transition('a');
        assert!(!recognizer.is_accept_state());
        recognizer.make_transition('b');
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
        let input = "ab".to_string();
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
        let input = "a".to_string();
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
        let start: Vec<i32> = dfa.start_state().into_iter().collect();
        let state: std::collections::HashSet<i32> =
            dfa.get_transition(&start, 'a').iter().copied().collect();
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
        assert!(dfa.recognizer().accepts(&long));
        assert_eq!(dfa.cached_states(), 4);
        assert!(!dfa.recognizer().accepts("ad"));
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
                assert_eq!(dfa.recognizer().accepts(input), expected, "{}", input);
            }
        }
    }

    #[test]
    fn dead_state_rejects_early() {
        let dfa = dfa_for("ab");
        let mut recognizer = dfa.recognizer();
        // 'x' leads to the dead state; nothing after it can make the string accepted
        assert!(!recognizer.accepts("xab"));
        assert!(dfa.is_dead(recognizer.current_state));
    }
}
