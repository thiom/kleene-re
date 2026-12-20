use crate::nfa_fragment::NFAFragment;

#[derive(Debug)]
pub enum Node {
    /// The empty string (epsilon), e.g. `()` or the empty side of `a|`
    Empty,
    Character {
        character: u8,
    },
    Union {
        left: Box<Node>,
        right: Box<Node>,
    },
    Concat {
        left: Box<Node>,
        right: Box<Node>,
    },
    Star {
        operand: Box<Node>,
    },
}

/// Abstract syntax tree (AST) nodes
impl Node {
    pub fn empty() -> Self {
        Node::Empty
    }

    pub fn character(character: u8) -> Self {
        Node::Character { character }
    }

    /// '|' operator in regex
    pub fn union(left: Node, right: Node) -> Self {
        Node::Union {
            left: Box::new(left),
            right: Box::new(right),
        }
    }

    /// contatenation in regex, such as 'aa'
    pub fn concat(left: Node, right: Node) -> Self {
        Node::Concat {
            left: Box::new(left),
            right: Box::new(right),
        }
    }

    /// '*' operator in regex
    pub fn star(operand: Node) -> Self {
        Node::Star {
            operand: Box::new(operand),
        }
    }

    /// Recursively converts the AST into NFA fragments
    pub fn to_fragment(self, counter: &mut Counter) -> NFAFragment {
        match self {
            // A single state that is both the start and an accept state:
            // it accepts the empty string and nothing else
            Node::Empty => {
                let state = counter.new_state();
                NFAFragment::new(state, vec![state].into_iter().collect())
            }

            Node::Character { character } => {
                let lhs = counter.new_state();
                let rhs = counter.new_state();
                let mut fragment = NFAFragment::new(lhs, vec![rhs].into_iter().collect());
                fragment.create_transition(lhs, Some(character), rhs);
                fragment
            }

            // The operands are built first and the new start state is
            // numbered after them
            Node::Union { left, right } => {
                let lhs = left.to_fragment(counter);
                let rhs = right.to_fragment(counter);
                let start = counter.new_state();
                lhs.union(rhs, start)
            }

            Node::Concat { left, right } => {
                let lhs = left.to_fragment(counter);
                let rhs = right.to_fragment(counter);
                lhs.concat(rhs)
            }

            Node::Star { operand } => {
                let fragment = operand.to_fragment(counter);
                let start = counter.new_state();
                fragment.star(start)
            }
        }
    }
}

/// Used for labeling the states
pub struct Counter {
    state_count: i32,
}

impl Counter {
    pub fn new() -> Self {
        Counter { state_count: 1 }
    }

    pub fn new_state(&mut self) -> i32 {
        self.state_count += 1;
        self.state_count
    }
}
