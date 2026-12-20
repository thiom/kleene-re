use assert_cmd::Command;
use predicates::prelude::*;

fn cli() -> Command {
    Command::cargo_bin("kleene-re").unwrap()
}

/// Asserts that `regex` is rejected with exit code 2, the message on stderr
/// and nothing on stdout
fn assert_regex_error(regex: &str, message: &str) {
    cli()
        .arg(regex)
        .assert()
        .failure()
        .code(2)
        .stdout("")
        .stderr(predicate::str::contains(message))
        .stderr(predicate::str::contains("panicked").not());
}

#[test]
fn trailing_backslash_is_a_parse_error() {
    assert_regex_error("a\\", "Parsing error");
}

#[test]
fn lone_backslash_is_a_parse_error() {
    assert_regex_error("\\", "Parsing error");
}

#[test]
fn syntax_error_goes_to_stderr_with_exit_code_2() {
    assert_regex_error("(a", "Parsing error at position 1: '(' is never closed");
}

#[test]
fn syntax_error_shows_where_it_is() {
    assert_regex_error("a|*b", "a|*b\n    ^");
}

#[test]
fn non_ascii_regex_goes_to_stderr_with_exit_code_2() {
    assert_regex_error("aλ", "must contain valid ASCII characters only");
}

#[test]
fn too_deep_nesting_goes_to_stderr_with_exit_code_2() {
    let regex = format!("{}a{}", "(".repeat(201), ")".repeat(201));
    assert_regex_error(&regex, "nested too deeply");
}

#[test]
fn escaped_backslash_matches_a_backslash() {
    assert_eq!(answers("a\\\\", "a\\\na\n"), ["ACCEPT", "REJECT"]);
}

#[test]
fn print_tokens_rejects_non_ascii_regex() {
    for flag in ["-t", "--print_tokens"] {
        cli()
            .args(["aλ", flag])
            .assert()
            .failure()
            .code(2)
            .stderr(predicate::str::contains(
                "Regular expression must contain valid ASCII characters only",
            ))
            .stdout("");
    }
}

#[test]
fn print_tokens_still_works_for_ascii() {
    cli()
        .args(["a(b|c)*", "-t"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Token(Char, a)"))
        .stdout(predicate::str::contains("Token(Star, *)"));
}

#[test]
fn print_tokens_of_empty_regex_prints_nothing() {
    cli().args(["", "-t"]).assert().success().stdout("");
}

#[test]
fn empty_group_accepts_the_empty_string() {
    // the first empty line is matched, the second one exits
    cli()
        .arg("()")
        .write_stdin("\n\n")
        .assert()
        .success()
        .stdout(predicate::str::contains("ACCEPT"))
        .stdout(predicate::str::contains("REJECT").not());
}

#[test]
fn empty_regex_accepts_the_empty_string() {
    cli()
        .arg("")
        .write_stdin("a\n\n\n")
        .assert()
        .success()
        .stdout(predicate::str::contains("REJECT"))
        .stdout(predicate::str::contains("ACCEPT"));
}

#[test]
fn non_ascii_input_is_rejected_and_the_loop_continues() {
    cli()
        .arg("a")
        .write_stdin("ä\na\n\n\n")
        .assert()
        .success()
        .stderr(predicate::str::contains(
            "The string must contain valid ASCII characters only. Try again",
        ))
        // the next string after the non-ASCII one is still matched
        .stdout(predicate::str::contains("ACCEPT"))
        .stderr(predicate::str::contains("panicked").not());
}

/// The ACCEPT / REJECT answers the program printed, in order
fn answers(regex: &str, stdin: &str) -> Vec<String> {
    let output = cli().arg(regex).write_stdin(stdin).output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .filter(|line| *line == "ACCEPT" || *line == "REJECT")
        .map(String::from)
        .collect()
}

#[test]
fn piped_input_gets_one_answer_per_line() {
    assert_eq!(
        answers("a(b|c)*", "a\nabc\nb\n"),
        ["ACCEPT", "ACCEPT", "REJECT"]
    );
}

#[test]
fn last_line_without_newline_is_tested() {
    assert_eq!(answers("a(b|c)*", "b\nabc"), ["REJECT", "ACCEPT"]);
}

#[test]
fn empty_input_gets_no_answers() {
    assert!(answers("a*", "").is_empty());
}

#[test]
fn empty_line_is_still_tested_before_end_of_input() {
    assert_eq!(answers("a*", "\n"), ["ACCEPT"]);
    assert_eq!(answers("a", "a\n\n"), ["ACCEPT", "REJECT"]);
}

#[test]
fn blank_lines_in_piped_input_do_not_stop_it() {
    // stdin is a pipe here, not a terminal, so only the end of input stops
    // reading; the two-empty-lines rule is tested in main.rs
    assert_eq!(answers("a", "\n\na\n"), ["REJECT", "REJECT", "ACCEPT"]);
}

#[test]
fn invalid_utf8_input_is_rejected_and_the_loop_continues() {
    // 0xE4 is 'ä' in Latin-1 and not valid UTF-8 on its own
    let output = cli()
        .arg("a")
        .write_stdin(b"a\n\xe4\na\n".to_vec())
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    let answers: Vec<&str> = stdout
        .lines()
        .filter(|line| *line == "ACCEPT" || *line == "REJECT")
        .collect();
    assert_eq!(answers, ["ACCEPT", "ACCEPT"]);
    assert!(stderr.contains("must contain valid ASCII characters only"));
    assert!(!stderr.contains("panicked"));
}

#[test]
fn closed_output_pipe_ends_quietly() {
    // Like `printf ... | kleene-re a | head -1`: read one line, then close
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};

    let mut child = Command::new(assert_cmd::cargo::cargo_bin("kleene-re"))
        .arg("a")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || {
        // Fails once the program has exited; that is expected
        let _ = stdin.write_all("a\n".repeat(100_000).as_bytes());
    });
    let mut first_line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut first_line)
        .unwrap();
    // dropping the reader above closed the pipe
    let output = child.wait_with_output().unwrap();
    writer.join().unwrap();

    assert_eq!(first_line, "ACCEPT\n");
    assert!(output.status.success(), "{:?}", output.status);
    assert_eq!(String::from_utf8_lossy(&output.stderr), "");
}

#[test]
fn spaces_at_the_ends_of_the_regex_are_kept() {
    assert_eq!(answers(" a", " a\na\n"), ["ACCEPT", "REJECT"]);
    assert_eq!(answers("a ", "a \na\n"), ["ACCEPT", "REJECT"]);
    // an escaped space is an ordinary character too
    assert_eq!(answers("a\\ ", "a \na\n"), ["ACCEPT", "REJECT"]);
    // a regex of only spaces
    assert_eq!(answers("  ", "  \n \n"), ["ACCEPT", "REJECT"]);
}

#[test]
fn piped_output_is_one_answer_per_line() {
    cli()
        .arg("a(b|c)*")
        .write_stdin("a\nabc\nb\n\n")
        .assert()
        .success()
        .stdout("ACCEPT\nACCEPT\nREJECT\nREJECT\n");
}

#[test]
fn unknown_option_exits_with_2() {
    cli()
        .arg("--bogus")
        .assert()
        .failure()
        .code(2)
        .stderr(predicate::str::contains("--bogus"));
}

#[test]
fn equivalent_regexes_exit_with_0() {
    for (first, second) in [
        ("a*", "a**"),
        ("(a|b)*", "(a*b*)*"),
        ("colo(u|)r", "color|colour"),
    ] {
        cli()
            .args([first, "--equiv", second])
            .assert()
            .success()
            .stdout("EQUIVALENT\n");
    }
}

#[test]
fn different_regexes_exit_with_1_and_show_the_shortest_difference() {
    cli()
        .args(["ab|c", "--equiv", "a(b|c)"])
        .assert()
        .code(1)
        .stdout("NOT EQUIVALENT\n\"c\" is accepted by REGEX but not by REGEX2\n");
    // the empty string is shown as ""
    cli()
        .args(["(0|1)*1", "-e", "(0|1)*"])
        .assert()
        .code(1)
        .stdout("NOT EQUIVALENT\n\"\" is accepted by REGEX2 but not by REGEX\n");
}

#[test]
fn equiv_does_not_read_stdin() {
    cli()
        .args(["a", "--equiv", "a"])
        .write_stdin("b\n")
        .assert()
        .success()
        .stdout("EQUIVALENT\n");
}

#[test]
fn equiv_regex_may_start_with_a_hyphen() {
    cli().args(["-1", "--equiv", "-1"]).assert().failure(); // REGEX itself still needs -- before it
    cli()
        .args(["--equiv", "-1", "--", "-1"])
        .assert()
        .success()
        .stdout("EQUIVALENT\n");
}

#[test]
fn equiv_errors_name_the_second_regex() {
    cli()
        .args(["a", "--equiv", "(b"])
        .assert()
        .code(2)
        .stdout("")
        .stderr(predicate::str::starts_with(
            "REGEX2: Parsing error at position 1: '(' is never closed",
        ));
    cli()
        .args(["a", "--equiv", "bλ"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains(
            "REGEX2: Regular expression must contain",
        ));
}

#[test]
fn equiv_and_print_tokens_cannot_be_combined() {
    cli()
        .args(["a", "-t", "--equiv", "a"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("cannot be used with"));
}

#[test]
fn examples_lists_the_shortest_strings_quoted() {
    cli()
        .args(["a(b|c)*", "--examples", "4"])
        .write_stdin("this is not read\n")
        .assert()
        .success()
        .stdout("\"a\"\n\"ab\"\n\"ac\"\n\"abb\"\n");
    // the empty string shows as ""
    cli()
        .args(["a*", "-n", "2"])
        .assert()
        .success()
        .stdout("\"\"\n\"a\"\n");
}

#[test]
fn examples_of_a_finite_language_stop_at_its_last_string() {
    cli()
        .args(["colo(u|)r", "-n", "10"])
        .assert()
        .success()
        .stdout("\"color\"\n\"colour\"\n");
}

#[test]
fn examples_needs_a_number() {
    for bad in ["x", "-1", "1.5"] {
        cli()
            .args(["a", "-n", bad])
            .assert()
            .code(2)
            .stdout("")
            .stderr(predicate::str::is_empty().not());
    }
    cli().args(["a", "-n", "0"]).assert().success().stdout("");
}

#[test]
fn examples_cannot_be_combined_with_other_modes() {
    for other in [vec!["-t"], vec!["--equiv", "a"]] {
        cli()
            .arg("a")
            .args(["-n", "3"])
            .args(other)
            .assert()
            .code(2)
            .stderr(predicate::str::contains("cannot be used with"));
    }
}

#[test]
fn graph_prints_graphviz_by_default() {
    cli()
        .args(["x", "--graph", "dfa"])
        .write_stdin("this is not read\n")
        .assert()
        .success()
        .stdout(
            "digraph DFA {\n    rankdir=LR;\n    node [shape=circle];\n    \
             start [shape=point];\n    start -> 0;\n    1 [shape=doublecircle];\n    \
             0 -> 1 [label=\"x\"];\n}\n",
        );
}

#[test]
fn graph_of_the_nfa_shows_epsilon_transitions() {
    cli()
        .args(["ab", "-g", "nfa"])
        .assert()
        .success()
        .stdout(predicate::str::starts_with("digraph NFA {"))
        .stdout(predicate::str::contains("1 -> 2 [label=\"ε\"];"));
}

#[test]
fn graph_in_mermaid() {
    cli()
        .args(["x", "-g", "dfa", "--format", "mermaid"])
        .assert()
        .success()
        .stdout(predicate::str::starts_with("flowchart LR\n"))
        .stdout(predicate::str::contains("s0 -->|\"x\"| s1"));
}

#[test]
fn graph_arguments_are_checked() {
    // unknown automaton or format, --format without --graph, other modes
    for args in [
        vec!["a", "-g", "pdf"],
        vec!["a", "-g", "dfa", "-f", "png"],
        vec!["a", "--format", "dot"],
        vec!["a", "-g", "dfa", "-n", "2"],
        vec!["a", "-g", "dfa", "-e", "a"],
        vec!["a", "-g", "dfa", "-t"],
    ] {
        cli()
            .args(&args)
            .assert()
            .code(2)
            .stdout("")
            .stderr(predicate::str::starts_with("error:"));
    }
}

#[test]
fn graph_of_a_bad_regex_is_an_error() {
    assert_regex_error_with_args(&["(a", "-g", "nfa"], "'(' is never closed");
}

/// Like assert_regex_error, with extra arguments
fn assert_regex_error_with_args(args: &[&str], message: &str) {
    cli()
        .args(args)
        .assert()
        .code(2)
        .stdout("")
        .stderr(predicate::str::contains(message));
}

#[test]
fn stats_prints_the_sizes_of_the_automata() {
    cli()
        .args(["a(b|c)*", "--stats"])
        .write_stdin("this is not read\n")
        .assert()
        .success()
        .stdout("NFA:          8\nDFA:          5 (1 dead)\nminimal DFA:  3 (1 dead)\n");
    cli()
        .args(["(a|b)*", "-s"])
        .assert()
        .success()
        .stdout("NFA:          6\nDFA:          4 (1 dead)\nminimal DFA:  2 (1 dead)\n");
}

#[test]
fn graph_of_the_minimal_dfa() {
    cli()
        .args(["(a|b)*", "--graph", "min-dfa"])
        .assert()
        .success()
        .stdout(
            "digraph MinimalDFA {\n    rankdir=LR;\n    node [shape=circle];\n    \
             start [shape=point];\n    start -> 0;\n    0 [shape=doublecircle];\n    \
             0 -> 0 [label=\"a b\"];\n}\n",
        );
}

#[test]
fn stats_cannot_be_combined_with_other_modes() {
    for other in [
        vec!["-t"],
        vec!["-e", "a"],
        vec!["-n", "2"],
        vec!["-g", "dfa"],
    ] {
        cli()
            .args(["a", "--stats"])
            .args(other)
            .assert()
            .code(2)
            .stderr(predicate::str::contains("cannot be used with"));
    }
}

/// No "aa" in a string of a's and b's: (a|b)* minus (a|b)*aa(a|b)*
const NO_AA: [&str; 3] = ["(a|b)*", "--minus", "(a|b)*aa(a|b)*"];

#[test]
fn minus_changes_the_language_for_every_mode() {
    cli()
        .args(NO_AA)
        .args(["-n", "6"])
        .assert()
        .success()
        .stdout("\"\"\n\"a\"\n\"b\"\n\"ab\"\n\"ba\"\n\"bb\"\n");
    cli()
        .args(NO_AA)
        .args(["--equiv", "(b|ab)*(a|)"])
        .assert()
        .success()
        .stdout("EQUIVALENT\n");
    cli()
        .args(NO_AA)
        .write_stdin("abab\nbaab\n")
        .assert()
        .success()
        .stdout("ACCEPT\nREJECT\n");
}

#[test]
fn stats_of_a_combined_language_have_no_nfa() {
    cli()
        .args(NO_AA)
        .arg("--stats")
        .assert()
        .success()
        .stdout(predicate::str::starts_with("DFA:"))
        .stdout(predicate::str::contains("minimal DFA:  3 (1 dead)"));
}

#[test]
fn and_and_not() {
    // a's and b's with an even number of a's, ending in b
    cli()
        .args(["(aa)*b*", "--and", "(a|b)*b", "-n", "3"])
        .assert()
        .success()
        .stdout("\"b\"\n\"bb\"\n\"aab\"\n");
    // repeated --and: all of them must accept
    cli()
        .args([
            "(a|b|c)*",
            "-a",
            "(a|b|c)*a(a|b|c)*",
            "-a",
            "(a|b|c)*c(a|b|c)*",
            "-n",
            "2",
        ])
        .assert()
        .success()
        .stdout("\"ac\"\n\"ca\"\n");
    // everything that is not a*, printable characters first
    cli()
        .args(["a*", "--not", "-n", "2"])
        .assert()
        .success()
        .stdout("\" \"\n\"!\"\n");
}

#[test]
fn empty_checks_the_language() {
    cli()
        .args(["a", "--and", "b", "--empty"])
        .assert()
        .code(0)
        .stdout("EMPTY\n");
    cli()
        .args(["a*", "--and", "b*", "--empty"])
        .assert()
        .code(1)
        .stdout("NOT EMPTY\n\"\" is in the language\n");
    cli()
        .args(["a*", "--minus", "(aa)*", "--empty"])
        .assert()
        .code(1)
        .stdout("NOT EMPTY\n\"a\" is in the language\n");
}

#[test]
fn combined_language_has_no_nfa_graph() {
    for operation in [vec!["--not"], vec!["--and", "a"], vec!["--minus", "b"]] {
        cli()
            .args(["a", "-g", "nfa"])
            .args(operation)
            .assert()
            .code(2)
            .stderr(predicate::str::contains("--graph nfa is not available"));
    }
    cli()
        .args(["a", "--not", "-g", "dfa"])
        .assert()
        .success()
        .stdout(predicate::str::contains("label=\"other\""));
}

#[test]
fn operation_regex_errors_name_the_option() {
    assert_regex_error_with_args(&["a", "--and", "(b"], "--and: Parsing error at position 1");
    assert_regex_error_with_args(
        &["a", "--minus", "b)"],
        "--minus: Parsing error at position 2",
    );
    assert_regex_error_with_args(
        &["a", "--and", "bλ"],
        "--and: Regular expression must contain",
    );
}

#[test]
fn operations_cannot_be_combined_with_print_tokens() {
    for operation in [vec!["--not"], vec!["--and", "a"], vec!["--minus", "b"]] {
        cli()
            .args(["a", "-t"])
            .args(operation)
            .assert()
            .code(2)
            .stderr(predicate::str::contains("cannot be used with"));
    }
}

#[test]
fn count_strings_of_a_length() {
    for (args, expected) in [
        (vec!["(a|b)*", "--count", "10"], "1024\n"),
        // 2^100: exact, far beyond 64-bit numbers
        (
            vec!["(a|b)*", "-c", "100"],
            "1267650600228229401496703205376\n",
        ),
        (vec!["a(b|c)*", "-c", "0"], "0\n"),
        // complements count every ASCII character: 128^2 - 1
        (vec!["a*", "--not", "-c", "2"], "16383\n"),
        // no "aa": the Fibonacci numbers
        (
            vec!["(a|b)*", "-m", "(a|b)*aa(a|b)*", "-c", "20"],
            "17711\n",
        ),
    ] {
        cli().args(&args).assert().success().stdout(expected);
    }
}

#[test]
fn count_all_strings() {
    cli()
        .args(["colo(u|)r", "--count", "all"])
        .assert()
        .success()
        .stdout("2\n");
    cli()
        .args(["a*", "--count", "all"])
        .assert()
        .success()
        .stdout("infinite\n");
    cli()
        .args(["a", "--and", "b", "--count", "all"])
        .assert()
        .success()
        .stdout("0\n");
}

#[test]
fn count_arguments_are_checked() {
    for bad in ["x", "-1", "1.5", "ALL"] {
        cli().args(["a", "-c", bad]).assert().code(2).stdout("");
    }
    cli()
        .args(["a", "-c", "2", "-n", "2"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("cannot be used with"));
}

#[test]
fn to_regex_writes_a_regex_for_the_language() {
    cli()
        .args(NO_AA)
        .arg("--to-regex")
        .assert()
        .success()
        .stdout("(b|ab)*(a|)\n");
    cli()
        .args(["(aa)*b*", "--and", "(a|b)*b", "-r"])
        .assert()
        .success()
        .stdout("(aa)*bb*\n");
    cli()
        .args(["a(b|c)*", "-r"])
        .assert()
        .success()
        .stdout("a(b|c)*\n");
}

#[test]
fn to_regex_output_reads_back_as_the_same_language() {
    let output = cli().args(NO_AA).arg("-r").output().unwrap();
    let regex = String::from_utf8(output.stdout).unwrap();
    cli()
        .args(NO_AA)
        .args(["--equiv", regex.trim_end_matches('\n')])
        .assert()
        .success()
        .stdout("EQUIVALENT\n");
}

#[test]
fn to_regex_explains_when_there_is_no_answer() {
    assert_regex_error_with_args(&["a", "--and", "b", "-r"], "The language is empty");
    assert_regex_error_with_args(
        &["a*", "--not", "-r"],
        "characters that none of the regexes mention",
    );
    let eighth_from_the_end = format!("(a|b)*a{}", "(a|b)".repeat(7));
    assert_regex_error_with_args(
        &[&eighth_from_the_end, "-r"],
        "longer than 1000000 characters",
    );
}

#[test]
fn help_describes_the_program() {
    cli()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Tests strings from stdin against a regular expression",
        ))
        .stdout(predicate::str::contains(
            "Regular expression, e.g. 'a(b|c)*'",
        ))
        .stdout(predicate::str::contains("SYNTAX:"))
        .stdout(predicate::str::contains("expession").not());
}

#[test]
fn version_comes_from_cargo_toml() {
    cli()
        .arg("--version")
        .assert()
        .success()
        .stdout(format!("kleene-re {}\n", env!("CARGO_PKG_VERSION")));
}

#[test]
fn filter_prints_the_matching_lines() {
    cli()
        .args(["a(b|c)*", "--filter"])
        .write_stdin("a\nabc\nb\n\nabd\nacb")
        .assert()
        .success()
        .stdout("a\nabc\nacb\n");
}

#[test]
fn filter_with_not_prints_the_other_lines() {
    cli()
        .args(["a(b|c)*", "--not", "-x"])
        .write_stdin("a\nabc\nb\n\nabd\n")
        .assert()
        .success()
        .stdout("b\n\nabd\n");
}

#[test]
fn filter_works_on_a_combined_language() {
    cli()
        .args(NO_AA)
        .arg("-x")
        .write_stdin("abab\naab\nba\nbaa\n")
        .assert()
        .success()
        .stdout("abab\nba\n");
}

#[test]
fn filter_exits_with_1_when_no_line_matches() {
    cli()
        .args(["a", "-x"])
        .write_stdin("b\nc\n")
        .assert()
        .code(1)
        .stdout("");
}

#[test]
fn filter_is_a_mode_of_its_own() {
    cli()
        .args(["a", "-x", "--count", "1"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("cannot be used with"));
}

#[test]
fn extended_syntax_matches_with_e() {
    cli()
        .args(["-E", "[a-z]+[0-9]?"])
        .write_stdin("abc\nabc1\nabc12\n1\nx.y\n")
        .assert()
        .success()
        .stdout("ACCEPT\nACCEPT\nREJECT\nREJECT\nREJECT\n");
}

#[test]
fn without_e_the_shorthands_are_characters() {
    cli()
        .args(["a.b+"])
        .write_stdin("a.b+\naxb\n")
        .assert()
        .success()
        .stdout("ACCEPT\nREJECT\n");
}

#[test]
fn extended_syntax_applies_to_every_regex() {
    cli()
        .args(["-E", "a{2,3}", "--equiv", "aaa?"])
        .assert()
        .success()
        .stdout("EQUIVALENT\n");
    cli()
        .args([
            "-E",
            ".*",
            "--minus",
            ".*[0-9].*",
            "--and",
            "[a-c]*",
            "-n",
            "3",
        ])
        .assert()
        .success()
        .stdout("\"\"\n\"a\"\n\"b\"\n");
    assert_regex_error_with_args(&["-E", "a", "--and", "[a"], "--and: Parsing error");
}

#[test]
fn extended_to_regex_writes_complements() {
    cli()
        .args(["-E", "a*", "--not", "-r"])
        .assert()
        .success()
        .stdout("a*[^a].*\n");
    // the classic syntax cannot, and says that -E can
    assert_regex_error_with_args(&["a*", "--not", "-r"], "With -E it can");
}

#[test]
fn extended_tokens_and_errors() {
    cli()
        .args(["-E", "-t", "[^a-c]x{2,}"])
        .assert()
        .success()
        .stdout("Token(Class, [^a-c])\nToken(Char, x)\nToken(Repeat, {2,})\n");
    assert_regex_error_with_args(
        &["-E", "a|[bc"],
        "Parsing error at position 3: '[' is never closed\n  a|[bc\n    ^",
    );
    assert_regex_error_with_args(&["-E", "+a"], "'+' has nothing to repeat");
    assert_regex_error_with_args(&["-E", "(a{1000}){1000}"], "over 10000 positions");
}

#[test]
fn search_matches_anywhere_in_the_line() {
    cli()
        .args(["-S", "ab"])
        .write_stdin("xxabyy\nab\nba\n\n")
        .assert()
        .success()
        .stdout("ACCEPT\nACCEPT\nREJECT\nREJECT\n");
}

#[test]
fn search_with_filter_works_like_grep() {
    cli()
        .args(["-S", "cat", "-x"])
        .write_stdin("the cat\ndog\ncatalog\n")
        .assert()
        .success()
        .stdout("the cat\ncatalog\n");
    // every regex is searched: contains foo but not bar
    cli()
        .args(["-S", "foo", "--minus", "bar", "-x"])
        .write_stdin("foo bar\nfoo\nbar\nxfoox\n")
        .assert()
        .success()
        .stdout("foo\nxfoox\n");
    // --not: lines that do not contain b, like grep -v
    cli()
        .args(["-S", "b", "--not", "-x"])
        .write_stdin("abc\nxyz\n")
        .assert()
        .success()
        .stdout("xyz\n");
}

#[test]
fn search_works_in_the_language_modes() {
    // strings of length 3 that contain ab: ab? and ?ab, 128 each
    cli()
        .args(["-S", "ab", "-c", "3"])
        .assert()
        .success()
        .stdout("256\n");
    cli()
        .args(["-S", "ab", "-E", "--equiv", ".*ab.*"])
        .assert()
        .success()
        .stdout("EQUIVALENT\n");
    cli()
        .args(["-S", "-E", "ab", "-r"])
        .assert()
        .success()
        .stdout(predicate::str::ends_with("b.*\n"));
}

#[test]
fn unicode_needs_u() {
    assert_regex_error("ä", "valid ASCII characters only (-U allows Unicode)");
    cli()
        .args(["-U", "(ä|ö)*"])
        .write_stdin("äö\nao\n\n")
        .assert()
        .success()
        .stdout("ACCEPT\nREJECT\nACCEPT\n");
}

#[test]
fn unicode_languages() {
    cli()
        .args(["-U", "-E", ".", "-c", "1"])
        .assert()
        .success()
        .stdout("1112064\n");
    cli()
        .args(["-U", "-E", "[α-ω]+", "-n", "2"])
        .assert()
        .success()
        .stdout("\"α\"\n\"β\"\n");
    cli()
        .args(["-U", "-E", "ä", "--not", "-r"])
        .assert()
        .success()
        .stdout("(([^ä]|ä.).*)?\n");
    cli()
        .args(["-U", "-S", "ï", "-x"])
        .write_stdin("naïve\nnaive\n")
        .assert()
        .success()
        .stdout("naïve\n");
}

#[test]
fn unicode_rejects_invalid_utf8_lines() {
    cli()
        .args(["-U", "-E", "caf."])
        .write_stdin(b"caf\xe9\ncaf\xc3\xa9\n".as_slice())
        .assert()
        .success()
        .stdout("ACCEPT\n")
        .stderr(predicate::str::contains("must be valid UTF-8"));
}

#[test]
fn a_language_without_characters_can_be_infinite() {
    // every non-empty string: an earlier version counted 16512
    cli()
        .args(["()", "--not", "-c", "all"])
        .assert()
        .success()
        .stdout("infinite\n");
}

#[test]
fn a_tiny_cache_gives_the_same_answers() {
    let regex = "(a|b)*a(a|b)(a|b)(a|b)";
    let input = "abab\nbbbb\naaaaaaab\nbabbb\nab\n";
    let expected = "ACCEPT\nREJECT\nACCEPT\nACCEPT\nREJECT\n";
    for limit in ["2", "5", "100000"] {
        cli()
            .args([regex, "--cache-limit", limit])
            .write_stdin(input)
            .assert()
            .success()
            .stdout(expected);
    }
    assert_regex_error_with_args(
        &["a", "--cache-limit", "lots"],
        "--cache-limit needs a number of states, not 'lots'",
    );
}
