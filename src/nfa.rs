use crate::dfa::DFA;
use crate::nfa_fragment::Label;
use std::collections::{HashMap, HashSet};

/// Nondeterministic finite automaton
/// https://en.wikipedia.org/wiki/Nondeterministic_finite_automaton
pub struct NFA {
    start_state: i32,
    accept_states: HashSet<i32>,
    /// state -> (label, state reached with it)
    transitions: HashMap<i32, Vec<(Label, i32)>>,
}

impl NFA {
    pub fn new(
        start_state: i32,
        accept_states: HashSet<i32>,
        transitions: HashMap<i32, Vec<(Label, i32)>>,
    ) -> Self {
        NFA {
            start_state,
            accept_states,
            transitions,
        }
    }

    /// The transitions from `state`
    fn from(&self, state: i32) -> impl Iterator<Item = &(Label, i32)> {
        self.transitions.get(&state).into_iter().flatten()
    }

    /// The states reached from `state` with `character`
    fn find_transitions(&self, state: i32, character: char) -> impl Iterator<Item = i32> + '_ {
        self.from(state)
            .filter(move |(label, _)| match label {
                Label::Char(c) => *c == character,
                Label::Set(set) => set.contains(character),
                Label::Epsilon => false,
            })
            .map(|&(_, to)| to)
    }

    /// Eliminates the epsilon transitions for the dfa conversion: returns the
    /// ε-closure of `set`, i.e. every state reachable from it through ε-edges
    fn transform_transitions(&self, set: HashSet<i32>) -> HashSet<i32> {
        let mut not_visited: Vec<i32> = set.iter().copied().collect();
        let mut visited = set;
        while let Some(state) = not_visited.pop() {
            for (_, next) in self
                .from(state)
                .filter(|(label, _)| *label == Label::Epsilon)
            {
                let next = *next;
                // insert() returns false if the state was already seen
                if visited.insert(next) {
                    not_visited.push(next);
                }
            }
        }
        visited
    }

    /// Converts the NFA into an equivalent DFA
    pub fn to_dfa(self) -> DFA {
        let start = self.transform_transitions(vec![self.start_state].into_iter().collect());
        let accept = self.accept_states.clone();
        let transition_set = move |set: HashSet<i32>, character: char| {
            let mut result = HashSet::<i32>::new();
            for state in set {
                result.extend(self.find_transitions(state, character));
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
        let result: Vec<i32> = nfa.find_transitions(2, 'a').collect();
        assert_eq!(result, [3]);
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
