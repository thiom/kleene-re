use crate::charset::CharSet;
use crate::nfa_fragment::{Label, NFAFragment};

/// Abstract syntax tree (AST) nodes.
///
/// Union and concatenation hold all their operands in one list instead of a
/// chain of binary nodes, so a long regex such as `abc...` or `a|b|c|...`
/// gives a flat tree. Only parentheses nest, and the parser limits how deep
/// (`Parser::MAX_DEPTH`), so walking or dropping the tree cannot overflow the
/// stack.
#[derive(Clone, Debug)]
pub enum Node {
    /// The empty string (epsilon), e.g. `()` or the empty side of `a|`
    Empty,
    Character {
        character: char,
    },
    /// Any one character of a set: `.` or `[...]` in the extended syntax
    Class(CharSet),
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

    pub fn character(character: char) -> Self {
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

    /// x{min,max} (no upper limit if `max` is None), written with the basic
    /// operators: x+ = xx*, x? = (x|), x{2,4} = xx(x|)(x|), x{2,} = xxx*.
    /// The copies sit side by side in one concatenation, so the tree gets no
    /// deeper. Fails if the result would have more than `MAX_SIZE`
    /// positions
    pub fn repeat(self, min: u32, max: Option<u32>) -> Result<Node, usize> {
        let copies = min.max(max.unwrap_or(0)) as usize + max.is_none() as usize;
        let size = self.size().saturating_mul(copies);
        if size > MAX_SIZE {
            return Err(size);
        }
        let mut items: Vec<Node> = (0..min).map(|_| self.clone()).collect();
        match max {
            None => items.push(Node::star(self)),
            Some(max) => {
                let optional = Node::union(vec![self, Node::empty()]);
                items.extend((min..max).map(|_| optional.clone()));
            }
        }
        Ok(match items.len() {
            0 => Node::empty(),
            _ => Node::concat(items),
        })
    }

    /// The number of positions (characters, classes and empty strings): the
    /// NFA has about twice as many states
    pub fn size(&self) -> usize {
        match self {
            Node::Empty | Node::Character { .. } | Node::Class(_) => 1,
            Node::Union(nodes) | Node::Concat(nodes) => {
                nodes.iter().map(Node::size).fold(0, usize::saturating_add)
            }
            Node::Star { operand } => operand.size(),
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
                fragment.create_transition(lhs, Label::Char(character), rhs);
                fragment
            }

            // Like a character, with one transition for the whole set (a
            // dot in Unicode stands for a million characters)
            Node::Class(set) => {
                let lhs = counter.new_state();
                let rhs = counter.new_state();
                let mut fragment = NFAFragment::new(lhs, vec![rhs].into_iter().collect());
                fragment.create_transition(lhs, Label::Set(set), rhs);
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

/// The most positions a regex may have after `+`, `?` and `{n,m}` are
/// written out, e.g. `(a{1000}){10}` but not `(a{1000}){100}`. Operations
/// on the complete automaton (--stats, --count, ...) can need a state per
/// position, with a column for each character the regex tells apart
pub const MAX_SIZE: usize = 10_000;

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
