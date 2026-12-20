use crate::dfa::DFA;
use std::collections::HashSet;

/// Nondeterministic finite automaton
/// https://en.wikipedia.org/wiki/Nondeterministic_finite_automaton
pub struct NFA {
    start_state: i32,
    accept_states: HashSet<i32>,
    transitions: Box<dyn Fn(i32, Option<u8>) -> Result<HashSet<i32>, String> + Send>,
}

impl NFA {
    pub fn new(
        start_state: i32,
        accept_states: HashSet<i32>,
        transitions: Box<dyn Fn(i32, Option<u8>) -> Result<HashSet<i32>, String> + Send>,
    ) -> Self {
        NFA {
            start_state,
            accept_states,
            transitions,
        }
    }

    /// Finds the destination state from a given state and a symbol
    fn find_transitions(&self, state: i32, character: Option<u8>) -> Result<HashSet<i32>, String> {
        (self.transitions)(state, character)
    }

    /// Eliminates the epsilon transitions for the dfa conversion: returns the
    /// ε-closure of `set`, i.e. every state reachable from it through ε-edges
    fn transform_transitions(&self, set: HashSet<i32>) -> HashSet<i32> {
        let mut not_visited: Vec<i32> = set.iter().copied().collect();
        let mut visited = set;
        while let Some(state) = not_visited.pop() {
            if let Ok(states) = self.find_transitions(state, None) {
                for next in states {
                    // insert() returns false if the state was already seen
                    if visited.insert(next) {
                        not_visited.push(next);
                    }
                }
            }
        }
        visited
    }

    /// Converts the NFA into an equivalent DFA
    pub fn to_dfa(self) -> DFA {
        let start = self.transform_transitions(vec![self.start_state].into_iter().collect());
        let accept = self.accept_states.clone();
        let transition_set = move |set: HashSet<i32>, character: u8| {
            let mut result = HashSet::<i32>::new();
            for state in set {
                // Add to the result in place; `&result | &set` would build a
                // new set for every NFA state
                if let Ok(targets) = self.find_transitions(state, Some(character)) {
                    result.extend(targets);
                }
            }
            self.transform_transitions(result)
        };
        DFA::new(start, accept, Box::new(transition_set))
    }
}

#[cfg(test)]
mod tests {
    use crate::parser::Parser;
    use crate::scanner::Scanner;

    #[test]
    fn start_state() {
        let regex = "ab".to_string();
        let scanner = Scanner::new(regex);
        let mut parser = Parser::new(scanner);
        let nfa = parser.expr();
        assert!(nfa.is_ok());
        assert_eq!(nfa.unwrap().start_state, 2);
    }

    #[test]
    fn accept_state() {
        let regex = "ab".to_string();
        let scanner = Scanner::new(regex);
        let mut parser = Parser::new(scanner);
        let nfa = parser.expr();
        assert!(nfa.is_ok());
        assert!(nfa.unwrap().accept_states.contains(&mut 5));
    }

    #[test]
    fn to_dfa_start() {
        let regex = "ab".to_string();
        let scanner = Scanner::new(regex);
        let mut parser = Parser::new(scanner);
        let nfa = parser.expr();
        assert!(nfa.is_ok());
        let dfa = nfa.unwrap().to_dfa();
        assert!(dfa.start_state().contains(&2));
    }

    #[test]
    fn to_dfa_acc() {
        let regex = "ab".to_string();
        let scanner = Scanner::new(regex);
        let mut parser = Parser::new(scanner);
        let nfa = parser.expr();
        assert!(nfa.is_ok());
        let dfa = nfa.unwrap().to_dfa();
        assert!(dfa.accept_states.contains(&mut 5));
    }

    #[test]
    fn find_transitions() {
        let regex = "a(b|c)".to_string();
        let scanner = Scanner::new(regex);
        let mut parser = Parser::new(scanner);
        let nfa = parser.expr().unwrap();
        let result = nfa.find_transitions(2, Some('a' as u8)).unwrap();
        assert!(result.contains(&mut 3));
    }

    #[test]
    fn trasform_epsilon() {
        let regex = "a|b".to_string();
        let scanner = Scanner::new(regex);
        let mut parser = Parser::new(scanner);
        let nfa = parser.expr().unwrap();
        let start_states =
            nfa.transform_transitions(vec![nfa.start_state.clone()].into_iter().collect());
        assert!(start_states.contains(&mut 4));
        assert!(start_states.contains(&mut 2));
    }
}
