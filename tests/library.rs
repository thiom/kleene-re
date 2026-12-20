//! The crate used as a library, through its public API only

use kleene_re::{
    graph, language, to_regex, Alphabet, Automaton, Combine, Options, Regex, Syntax, TokenType,
};

fn automaton(regex: &str) -> Automaton {
    Automaton::new(&Regex::new(regex).unwrap())
}

#[test]
fn matching() {
    let regex = Regex::new("a(b|c)*").unwrap();
    assert_eq!(regex.matches("abcb"), Ok(true));
    assert_eq!(regex.matches("abd"), Ok(false));
    assert!(regex.matches("ä").is_err());

    let error = Regex::new("(a").err().unwrap();
    assert!(
        error.starts_with("Parsing error at position 1"),
        "{}",
        error
    );

    let extended = Regex::with_syntax("[0-9]{3}-[0-9]{4}", Syntax::Extended).unwrap();
    assert_eq!(extended.matches("555-0123"), Ok(true));
    let options = Options {
        search: true,
        ..Options::default()
    };
    let search = Regex::with_options("needle", options).unwrap();
    assert_eq!(search.matches("haystack with a needle in it"), Ok(true));
}

#[test]
fn a_regex_can_be_moved_to_another_thread() {
    // Regex is not Sync (its DFA cache is filled while matching), but it
    // can be moved to another thread
    let regex = Regex::new("(a|b)*abb").unwrap();
    let answer = std::thread::spawn(move || regex.matches("ababb"))
        .join()
        .unwrap();
    assert_eq!(answer, Ok(true));
}

#[test]
fn languages() {
    let no_aa = automaton("(a|b)*").product(&automaton("(a|b)*aa(a|b)*"), Combine::Minus);
    assert_eq!(language::shortest_strings(&no_aa, 3), ["", "a", "b"]);
    assert_eq!(language::count_strings(&no_aa, 3).to_string(), "5");
    assert_eq!(language::count_all_strings(&no_aa), None); // infinite
    assert!(no_aa.is_infinite());
    assert!(no_aa.accepts("abab") && !no_aa.accepts("baab"));

    let same = automaton("(b|ab)*(a|)");
    assert_eq!(language::shortest_difference(&no_aa, &same), None);

    let minimal = automaton("(a|b)*abb").minimized();
    assert_eq!((minimal.len(), minimal.dead_states()), (5, 1));
    assert_eq!(
        to_regex::to_regex(&automaton("a*").complement(), Syntax::Extended),
        Ok("a*[^a].*".to_string())
    );
}

#[test]
fn graphs_and_tokens() {
    let graph = graph::dfa_graph(&automaton("ab").minimized());
    assert_eq!(graph.states, 3);
    assert!(graph::to_dot(&graph, "G").starts_with("digraph G {"));
    assert!(graph::to_mermaid(&graph).starts_with("flowchart LR"));

    let options = Options {
        syntax: Syntax::Extended,
        ..Options::default()
    };
    let types: Vec<TokenType> = kleene_re::tokens("[ab]+", options)
        .into_iter()
        .map(|token| token.type_)
        .collect();
    assert_eq!(types.len(), 2);
    assert_eq!(types[1], TokenType::Plus);
}

#[test]
fn unicode() {
    let options = Options {
        syntax: Syntax::Extended,
        alphabet: Alphabet::Unicode,
        ..Options::default()
    };
    let regex = Regex::with_options("[äöå]+", options).unwrap();
    assert_eq!(regex.alphabet(), Alphabet::Unicode);
    assert_eq!(regex.matches("åäö"), Ok(true));
    let not_a = Automaton::new(&Regex::with_options("a", options).unwrap()).complement();
    assert_eq!(language::count_strings(&not_a, 1).to_string(), "1112063");
    assert!(not_a.accepts("日"));
}

#[test]
fn the_cache_can_be_limited() {
    let options = Options {
        cache_limit: 4,
        ..Options::default()
    };
    let regex = Regex::with_options("(a|b)*a(a|b)(a|b)", options).unwrap();
    assert_eq!(regex.matches("bbabaabbbaab"), Ok(true));
    let (cached, clears) = regex.cache_stats();
    assert!(cached <= 4 && clears > 0);
}
