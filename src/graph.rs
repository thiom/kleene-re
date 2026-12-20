//! Drawing the automata of a regex (`--graph`): Graphviz DOT or Mermaid

use crate::automaton::Automaton;
use crate::charset::CharSet;
use crate::options::Options;
use crate::parser::Parser;
use crate::scanner::Scanner;
use std::collections::{BTreeMap, HashMap, VecDeque};

/// What an edge is labelled with
#[derive(Clone, Debug, PartialEq, Eq)]
enum Symbol {
    Epsilon,
    Chars(CharSet),
    /// Every character without a column of its own in the DFA
    Other,
}

/// An automaton ready to draw: states 0..states, 0 is the start
#[derive(Debug, PartialEq)]
pub struct Graph {
    /// The number of states
    pub states: usize,
    /// `accepting[state]`: is the state accepting?
    pub accepting: Vec<bool>,
    /// (from, to, label), one edge per pair of states, sorted
    pub edges: Vec<(usize, usize, String)>,
}

/// The ε-NFA from Thompson's construction (section 7 of architecture.md),
/// with states renumbered 0.. in breadth-first order from the start
pub fn nfa_graph(regex: &str, options: Options) -> Result<Graph, String> {
    let fragment = Parser::new(Scanner::with_options(regex.to_string(), options)).fragment()?;
    let edges = fragment.edges();

    // Renumber breadth-first from the start, following edges in order
    let mut outgoing: BTreeMap<i32, Vec<i32>> = BTreeMap::new();
    for (from, _, to) in &edges {
        outgoing.entry(*from).or_default().push(*to);
    }
    let mut number: HashMap<i32, usize> = HashMap::from([(fragment.start_state, 0)]);
    let mut queue = VecDeque::from([fragment.start_state]);
    while let Some(state) = queue.pop_front() {
        for &to in outgoing.get(&state).into_iter().flatten() {
            if !number.contains_key(&to) {
                number.insert(to, number.len());
                queue.push_back(to);
            }
        }
    }
    let mut accepting = vec![false; number.len()];
    for state in &fragment.accept_states {
        accepting[number[state]] = true;
    }
    let edges = edges
        .into_iter()
        .map(|(from, characters, to)| {
            let symbol = match characters {
                None => Symbol::Epsilon,
                Some(set) => Symbol::Chars(set),
            };
            (number[&from], symbol, number[&to])
        })
        .collect();
    Ok(Graph {
        states: number.len(),
        accepting,
        edges: grouped(edges),
    })
}

/// A DFA (the one from the subset construction, or the minimal one),
/// without the dead state and any other state that can no longer accept: a
/// missing transition means the string is rejected
pub fn dfa_graph(automaton: &Automaton) -> Graph {
    let live = automaton.live();
    // Keep the live states (and always the start), numbered in order
    let mut number = vec![None; automaton.len()];
    let mut count = 0;
    for state in 0..automaton.len() {
        if live[state] || state == Automaton::START {
            number[state] = Some(count);
            count += 1;
        }
    }
    let other_column = automaton.other.then(|| automaton.columns.len() - 1);
    let mut accepting = vec![false; count];
    let mut edges = Vec::new();
    for (state, row) in automaton.transitions.iter().enumerate() {
        let Some(from) = number[state] else { continue };
        accepting[from] = automaton.accepting[state];
        for (column, &target) in row.iter().enumerate() {
            if let Some(to) = number[target] {
                let symbol = if Some(column) == other_column {
                    Symbol::Other
                } else {
                    Symbol::Chars(automaton.columns[column].clone())
                };
                edges.push((from, symbol, to));
            }
        }
    }
    Graph {
        states: count,
        accepting,
        edges: grouped(edges),
    }
}

/// One edge per pair of states, labelled with all of its symbols
fn grouped(edges: Vec<(usize, Symbol, usize)>) -> Vec<(usize, usize, String)> {
    let mut symbols: BTreeMap<(usize, usize), Vec<Symbol>> = BTreeMap::new();
    for (from, symbol, to) in edges {
        symbols.entry((from, to)).or_default().push(symbol);
    }
    symbols
        .into_iter()
        .map(|((from, to), symbols)| (from, to, label(symbols)))
        .collect()
}

/// "ε" for ε-transitions, then the characters in code point order separated
/// by spaces (runs of three or more consecutive characters become "a-z"),
/// then "other" for every character without a column of its own
fn label(symbols: Vec<Symbol>) -> String {
    let mut parts = Vec::new();
    if symbols.contains(&Symbol::Epsilon) {
        parts.push("ε".to_string());
    }
    let characters = symbols
        .iter()
        .fold(CharSet::empty(), |set, symbol| match symbol {
            Symbol::Chars(more) => set.union(more),
            _ => set,
        });
    for (first, last) in characters.ranges() {
        let run: Vec<char> = CharSet::range(first, last).chars().take(3).collect();
        if run.len() >= 3 {
            parts.push(format!("{}-{}", shown(first), shown(last)));
        } else {
            parts.extend(run.into_iter().map(shown));
        }
    }
    if symbols.contains(&Symbol::Other) {
        parts.push("other".to_string());
    }
    parts.join(" ")
}

/// A character as it is shown in a label: a space as ␣, control characters
/// as escapes, everything else as it is
fn shown(c: char) -> String {
    match c {
        ' ' => "␣".to_string(),
        '\t' => "\\t".to_string(),
        '\n' => "\\n".to_string(),
        '\r' => "\\r".to_string(),
        _ if c.is_ascii_control() => format!("\\x{:02x}", c as u32),
        _ if c.is_control() => format!("\\u{{{:x}}}", c as u32),
        _ => c.to_string(),
    }
}

/// Graphviz DOT: render with e.g. `dot -Tsvg > automaton.svg`
pub fn to_dot(graph: &Graph, name: &str) -> String {
    let mut out = format!(
        "digraph {} {{\n    rankdir=LR;\n    node [shape=circle];\n    start [shape=point];\n    start -> 0;\n",
        name
    );
    for (state, &accepting) in graph.accepting.iter().enumerate() {
        if accepting {
            out += &format!("    {} [shape=doublecircle];\n", state);
        }
    }
    for (from, to, label) in &graph.edges {
        let escaped = label.replace('\\', "\\\\").replace('"', "\\\"");
        out += &format!("    {} -> {} [label=\"{}\"];\n", from, to, escaped);
    }
    out + "}\n"
}

/// Mermaid flowchart: paste into a ```mermaid block, e.g. in Markdown on GitHub
pub fn to_mermaid(graph: &Graph) -> String {
    // Nodes first, then edges, so every shape is set before it is used
    let mut out = String::from("flowchart LR\n    start[\" \"]\n");
    for (state, &accepting) in graph.accepting.iter().enumerate() {
        if accepting {
            out += &format!("    s{}((({})))\n", state, state);
        } else {
            out += &format!("    s{}(({}))\n", state, state);
        }
    }
    out += "    start --> s0\n";
    for (from, to, label) in &graph.edges {
        // Mermaid reads entity codes like #quot; inside labels
        let escaped = label
            .replace('#', "#35;")
            .replace('"', "#quot;")
            .replace('<', "#lt;")
            .replace('>', "#gt;");
        out += &format!("    s{} -->|\"{}\"| s{}\n", from, escaped, to);
    }
    out + "    classDef hidden fill:none,stroke:none\n    class start hidden\n"
}

//grcov-excl-start

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regex::Regex;

    fn dfa(regex: &str) -> Automaton {
        Automaton::new(&Regex::new(regex).unwrap())
    }

    #[test]
    fn minimal_dfa_graph() {
        // (a|b)*: one accepting state with a loop
        assert_eq!(
            dfa_graph(&dfa("(a|b)*").minimized()),
            Graph {
                states: 1,
                accepting: vec![true],
                edges: vec![edge(0, 0, "a b")],
            }
        );
    }

    fn edge(from: usize, to: usize, label: &str) -> (usize, usize, String) {
        (from, to, label.to_string())
    }

    #[test]
    fn nfa_of_a_concatenation() {
        // a: 0 -a-> 1, then ε to b's start 2, 2 -b-> 3
        assert_eq!(
            nfa_graph("ab", Options::default()).unwrap(),
            Graph {
                states: 4,
                accepting: vec![false, false, false, true],
                edges: vec![edge(0, 1, "a"), edge(1, 2, "ε"), edge(2, 3, "b")],
            }
        );
    }

    #[test]
    fn nfa_of_a_star() {
        // new accepting start 0 -ε-> a's start 1, 1 -a-> 2, 2 -ε-> 1
        assert_eq!(
            nfa_graph("a*", Options::default()).unwrap(),
            Graph {
                states: 3,
                accepting: vec![true, false, true],
                edges: vec![edge(0, 1, "ε"), edge(1, 2, "a"), edge(2, 1, "ε")],
            }
        );
    }

    #[test]
    fn nfa_of_a_syntax_error() {
        assert!(nfa_graph("(a", Options::default())
            .unwrap_err()
            .contains("never closed"));
    }

    #[test]
    fn dfa_leaves_out_the_dead_state() {
        // a(b|c)*: start -a-> accepting state, which loops on b and c
        // (the subset construction may split it into a few states)
        let graph = dfa_graph(&dfa("a(b|c)*"));
        assert!(!graph.accepting[0]);
        assert!(graph.accepting[1..].iter().all(|&a| a));
        assert_eq!(graph.edges[0], edge(0, 1, "a"));
        // nothing goes back to the start
        assert!(graph.edges.iter().all(|(_, to, _)| *to != 0));
    }

    #[test]
    fn dfa_is_not_minimised() {
        // (a|b)* gets separate states for "start", "after a" and "after b",
        // which all behave the same; minimisation would merge them
        assert_eq!(
            dfa_graph(&dfa("(a|b)*")),
            Graph {
                states: 3,
                accepting: vec![true, true, true],
                edges: vec![
                    edge(0, 1, "a"),
                    edge(0, 2, "b"),
                    edge(1, 1, "a"),
                    edge(1, 2, "b"),
                    edge(2, 1, "a"),
                    edge(2, 2, "b"),
                ],
            }
        );
    }

    #[test]
    fn dfa_of_a_single_character() {
        assert_eq!(
            dfa_graph(&dfa("x")),
            Graph {
                states: 2,
                accepting: vec![false, true],
                edges: vec![edge(0, 1, "x")],
            }
        );
    }

    #[test]
    fn labels() {
        let chars = |text: &str| {
            text.chars()
                .map(|c| Symbol::Chars(CharSet::single(c)))
                .collect::<Vec<_>>()
        };
        assert_eq!(label(chars("ba")), "a b");
        assert_eq!(
            label(vec![Symbol::Epsilon, Symbol::Chars(CharSet::single('x'))]),
            "ε x"
        );
        // runs of three or more become ranges
        let letters: String = ('a'..='z').collect();
        assert_eq!(label(chars(&letters)), "a-z");
        // Unicode characters, and Unicode control characters
        assert_eq!(label(chars("äö\u{85}")), "\\u{85} ä ö");
        assert_eq!(
            label(chars("012").into_iter().chain(chars("5ab")).collect()),
            "0-2 5 a b"
        );
        // special characters
        assert_eq!(label(chars(" \t")), "\\t ␣");
        assert_eq!(label(chars("\x01")), "\\x01");
        // every other character comes last
        assert_eq!(
            label(vec![Symbol::Other, Symbol::Chars(CharSet::single('a'))]),
            "a other"
        );
    }

    #[test]
    fn complement_graph_has_other_edges() {
        // not a*: the start goes to an accepting sink on any character but a
        let not_a_star = dfa("a*").complement();
        let graph = dfa_graph(&not_a_star);
        assert!(graph.edges.iter().any(|(_, _, label)| label == "other"));
        assert!(graph.edges.iter().any(|(_, _, label)| label == "a other"));
    }

    #[test]
    fn dot_output() {
        let graph = Graph {
            states: 2,
            accepting: vec![false, true],
            edges: vec![edge(0, 1, "a \" \\"), edge(1, 1, "b")],
        };
        assert_eq!(
            to_dot(&graph, "DFA"),
            "digraph DFA {\n    rankdir=LR;\n    node [shape=circle];\n    start [shape=point];\n    start -> 0;\n    1 [shape=doublecircle];\n    0 -> 1 [label=\"a \\\" \\\\\"];\n    1 -> 1 [label=\"b\"];\n}\n"
        );
    }

    #[test]
    fn mermaid_output() {
        let graph = Graph {
            states: 2,
            accepting: vec![false, true],
            edges: vec![edge(0, 1, "\" # < >"), edge(1, 1, "b")],
        };
        assert_eq!(
            to_mermaid(&graph),
            "flowchart LR\n    start[\" \"]\n    s0((0))\n    s1(((1)))\n    start --> s0\n    s0 -->|\"#quot; #35; #lt; #gt;\"| s1\n    s1 -->|\"b\"| s1\n    classDef hidden fill:none,stroke:none\n    class start hidden\n"
        );
    }
}

//grcov-excl-stop
