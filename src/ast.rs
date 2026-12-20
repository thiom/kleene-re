use crate::nfa_fragment::NFAFragment;

/// Abstract syntax tree (AST) nodes.
///
/// Union and concatenation hold all their operands in one list instead of a
/// chain of binary nodes, so a long regex such as `abc...` or `a|b|c|...`
/// gives a flat tree. Only parentheses nest, and the parser limits how deep
/// (`Parser::MAX_DEPTH`), so walking or dropping the tree cannot overflow the
/// stack.
#[derive(Debug)]
pub enum Node {
    /// The empty string (epsilon), e.g. `()` or the empty side of `a|`
    Empty,
    Character {
        character: u8,
    },
    /// '|' operator with two or more alternatives
    Union(Vec<Node>),
    /// Concatenation of two or more items, such as 'abc'
    Concat(Vec<Node>),
    Star {
        operand: Box<Node>,
    },
}

impl Node {
    pub fn empty() -> Self {
        Node::Empty
    }

    pub fn character(character: u8) -> Self {
        Node::Character { character }
    }

    /// '|' operator in regex; a single alternative is returned as it is
    pub fn union(mut alternatives: Vec<Node>) -> Self {
        if alternatives.len() == 1 {
            alternatives.pop().unwrap()
        } else {
            Node::Union(alternatives)
        }
    }

    /// Concatenation in regex; a single item is returned as it is
    pub fn concat(mut items: Vec<Node>) -> Self {
        if items.len() == 1 {
            items.pop().unwrap()
        } else {
            Node::Concat(items)
        }
    }

    /// '*' operator in regex
    pub fn star(operand: Node) -> Self {
        Node::Star {
            operand: Box::new(operand),
        }
    }

    /// Converts the AST into NFA fragments. Recursion only goes as deep as
    /// the nesting of the tree; the operands of a union or concatenation
    /// are handled in a loop.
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
            Node::Union(alternatives) => {
                let fragments: Vec<NFAFragment> = alternatives
                    .into_iter()
                    .map(|node| node.to_fragment(counter))
                    .collect();
                let start = counter.new_state();
                NFAFragment::union_all(fragments, start)
            }

            Node::Concat(items) => {
                let mut items = items.into_iter();
                let first = items.next().expect("a concatenation has items");
                let mut fragment = first.to_fragment(counter);
                for item in items {
                    fragment = fragment.concat(item.to_fragment(counter));
                }
                fragment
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
