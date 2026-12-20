mod ast;
mod automaton;
mod dfa;
mod graph;
mod language;
mod nfa;
mod nfa_fragment;
mod parser;
mod regex;
mod scanner;
mod tokens;

use crate::automaton::Automaton;
use crate::parser::Parser;
use crate::regex::Regex;
use crate::scanner::Scanner;
use clap::{crate_version, App, Arg};
use std::error::Error;
use std::io::{self, stdin, stdout, BufRead, IsTerminal, Write};

type MyResult<T> = Result<T, Box<dyn Error>>;

/// Exit status, following grep and diff: 0 = success (or equivalent),
/// 1 = a negative answer (not equivalent), 2 = error
const EXIT_OK: i32 = 0;
const EXIT_NO: i32 = 1;
const EXIT_ERROR: i32 = 2;

#[derive(Debug)]
pub struct Config {
    regex: String,
    print_tokens: bool,
    /// The regex to compare REGEX with (--equiv)
    equiv: Option<String>,
    /// How many strings of the language to list (--examples)
    examples: Option<usize>,
    /// Which automaton to draw (--graph): "nfa" or "dfa"
    graph: Option<String>,
    /// How to draw it (--format): "dot" or "mermaid"
    format: String,
    /// Print the sizes of the automata (--stats)
    stats: bool,
}

fn main() {
    match get_args().and_then(run) {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            // The reader of our output has gone away (e.g. `| head -1`):
            // there is nobody left to tell, so stop quietly like other
            // command-line tools
            if let Some(io_error) = e.downcast_ref::<io::Error>() {
                if io_error.kind() == io::ErrorKind::BrokenPipe {
                    std::process::exit(EXIT_OK);
                }
            }
            eprintln!("{}", e);
            std::process::exit(EXIT_ERROR);
        }
    }
}

fn get_args() -> MyResult<Config> {
    let matches = App::new("kleene-re")
        .version(crate_version!())
        .author("thiom")
        .about("Tests strings from stdin against a regular expression, one line at a time")
        .arg(
            Arg::with_name("regex")
                .value_name("REGEX")
                .required(true)
                .help("Regular expression, e.g. 'a(b|c)*' (put -- first if it starts with -)"),
        )
        .arg(
            Arg::with_name("print_tokens")
                .takes_value(false)
                .short("t")
                .long("print_tokens")
                .help("Prints the tokens of REGEX and exits"),
        )
        .arg(
            Arg::with_name("equiv")
                .short("e")
                .long("equiv")
                .value_name("REGEX2")
                .takes_value(true)
                .allow_hyphen_values(true)
                .conflicts_with("print_tokens")
                .help(
                    "Checks whether REGEX and REGEX2 describe the same language; if not, \
                     prints the shortest string that only one of them accepts",
                ),
        )
        .arg(
            Arg::with_name("examples")
                .short("n")
                .long("examples")
                .value_name("N")
                .takes_value(true)
                .conflicts_with_all(&["print_tokens", "equiv"])
                .help("Lists the N shortest strings that REGEX accepts"),
        )
        .arg(
            Arg::with_name("graph")
                .short("g")
                .long("graph")
                .value_name("AUTOMATON")
                .takes_value(true)
                .possible_values(&["nfa", "dfa", "min-dfa"])
                .conflicts_with_all(&["print_tokens", "equiv", "examples", "stats"])
                .help("Prints REGEX's automaton as a graph (see --format)"),
        )
        .arg(
            Arg::with_name("stats")
                .short("s")
                .long("stats")
                .takes_value(false)
                .conflicts_with_all(&["print_tokens", "equiv", "examples"])
                .help("Prints the number of states of REGEX's NFA, DFA and minimal DFA"),
        )
        .arg(
            Arg::with_name("format")
                .short("f")
                .long("format")
                .value_name("FORMAT")
                .takes_value(true)
                .possible_values(&["dot", "mermaid"])
                .requires("graph")
                .help("Graph format for --graph: Graphviz (default) or Mermaid"),
        )
        .after_help(
            "SYNTAX:\n    \
             ab     concatenation      a|b    union\n    \
             a*     zero or more a     (ab)   group\n    \
             ()     empty string       \\*     literal * (also \\| \\( \\) \\\\)\n\n\
             The whole string must match. In a terminal, two empty lines in a row\n\
             or Ctrl-D end the program; piped input is read to the end.\n\n\
             EXIT STATUS:\n    \
             0  success; with --equiv: equivalent\n    \
             1  with --equiv: not equivalent\n    \
             2  error, e.g. a syntax error in a regex\n\n\
             More: docs/user_guide.md",
        )
        .get_matches_safe()
        .unwrap_or_else(|e| {
            // --help and --version are "errors" that clap prints to stdout
            // and exits with 0; real argument errors exit with 2 like ours
            if e.use_stderr() {
                eprintln!("{}", e.message);
                std::process::exit(EXIT_ERROR);
            }
            e.exit()
        });

    Ok(Config {
        // Used exactly as given: the shell has already removed the quotes, and
        // spaces at the ends are part of the regex (e.g. an escaped `a\ `)
        regex: matches.value_of_lossy("regex").unwrap().to_string(),
        print_tokens: matches.is_present("print_tokens"),
        equiv: matches
            .value_of_lossy("equiv")
            .map(|regex| regex.to_string()),
        examples: match matches.value_of("examples") {
            None => None,
            Some(n) => Some(
                n.parse()
                    .map_err(|_| format!("--examples needs a number of strings, not '{}'", n))?,
            ),
        },
        graph: matches.value_of("graph").map(String::from),
        format: matches.value_of("format").unwrap_or("dot").to_string(),
        stats: matches.is_present("stats"),
    })
}

/// Returns the exit status. Errors are returned, so main() prints them to
/// stderr and exits with 2. Output goes through writeln!, which returns
/// write errors (such as a closed pipe) instead of panicking like println!
fn run(config: Config) -> MyResult<i32> {
    let mut out = stdout();

    // Checked before every mode: tokens hold one byte, so non-ASCII
    // characters would be truncated by the token dump too
    if !config.regex.is_ascii() {
        return Err("Regular expression must contain valid ASCII characters only.".into());
    };
    if config.print_tokens {
        let scanner = Scanner::new(config.regex);
        let mut parser = Parser::new(scanner);
        for token in parser.tokens() {
            writeln!(out, "{}", token)?;
        }
        return Ok(EXIT_OK);
    }

    let regex = Regex::new(&config.regex)?;
    if let Some(other) = &config.equiv {
        return compare(&regex, other, &mut out);
    }
    if let Some(limit) = config.examples {
        return list_examples(&regex, limit, &mut out);
    }
    if config.stats {
        return print_stats(&regex, &config.regex, &mut out);
    }
    if let Some(automaton) = &config.graph {
        let (graph, name) = match automaton.as_str() {
            "nfa" => (graph::nfa_graph(&config.regex)?, "NFA"),
            "dfa" => (graph::dfa_graph(&Automaton::new(&regex)), "DFA"),
            _ => (
                graph::dfa_graph(&Automaton::new(&regex).minimized()),
                "MinimalDFA",
            ),
        };
        let text = if config.format == "mermaid" {
            graph::to_mermaid(&graph)
        } else {
            graph::to_dot(&graph, name)
        };
        write!(out, "{}", text)?;
        return Ok(EXIT_OK);
    }
    let interactive = stdin().is_terminal();
    if interactive {
        writeln!(out, "Regex read successfully")?;
    }
    test_strings(
        &regex,
        &config.regex,
        &mut stdin().lock(),
        &mut out,
        interactive,
    )?;
    Ok(EXIT_OK)
}

/// --stats: the number of states of each automaton built from the regex.
/// The DFAs are complete, so their counts include the dead state, if any
fn print_stats(regex: &Regex, regex_text: &str, out: &mut impl Write) -> MyResult<i32> {
    let nfa_states = graph::nfa_graph(regex_text)?.states;
    let dfa = Automaton::new(regex);
    let minimal = dfa.minimized();
    writeln!(out, "NFA:          {}", nfa_states)?;
    writeln!(
        out,
        "DFA:          {}",
        with_dead(dfa.len(), dfa.dead_states())
    )?;
    writeln!(
        out,
        "minimal DFA:  {}",
        with_dead(minimal.len(), minimal.dead_states())
    )?;
    Ok(EXIT_OK)
}

/// "5" or "5 (1 dead)"
fn with_dead(states: usize, dead: usize) -> String {
    if dead == 0 {
        states.to_string()
    } else {
        format!("{} ({} dead)", states, dead)
    }
}

/// --examples: prints the `limit` shortest strings of the language, one per
/// line and quoted, so the empty string shows as "". Exit status 0, or 1 if
/// the language has no strings at all
fn list_examples(regex: &Regex, limit: usize, out: &mut impl Write) -> MyResult<i32> {
    let strings = language::shortest_strings(regex, limit);
    for string in &strings {
        writeln!(out, "{:?}", string)?;
    }
    if strings.is_empty() && limit > 0 {
        Ok(EXIT_NO)
    } else {
        Ok(EXIT_OK)
    }
}

/// --equiv: compares the languages of `regex` and `other`. Prints EQUIVALENT
/// (exit status 0), or NOT EQUIVALENT and the shortest string that only one
/// of them accepts (exit status 1)
fn compare(regex: &Regex, other: &str, out: &mut impl Write) -> MyResult<i32> {
    if !other.is_ascii() {
        return Err("REGEX2: Regular expression must contain valid ASCII characters only.".into());
    }
    let other = Regex::new(other).map_err(|err| format!("REGEX2: {}", err))?;
    match language::shortest_difference(regex, &other) {
        None => {
            writeln!(out, "EQUIVALENT")?;
            Ok(EXIT_OK)
        }
        Some(difference) => {
            let (accepts, rejects) = if difference.accepted_by_first {
                ("REGEX", "REGEX2")
            } else {
                ("REGEX2", "REGEX")
            };
            writeln!(out, "NOT EQUIVALENT")?;
            // {:?} quotes the string, so the empty string shows as ""
            writeln!(
                out,
                "{:?} is accepted by {} but not by {}",
                difference.string, accepts, rejects
            )?;
            Ok(EXIT_NO)
        }
    }
}

/// Reads strings from `input`, one per line, and writes ACCEPT or REJECT for
/// each to `out`.
///
/// Reading stops at the end of input. When `interactive` (stdin is a
/// terminal), two empty lines in a row also stop it, so the user can quit
/// without Ctrl-D. Piped input is always read to the end, so blank lines in
/// a file of test strings are just tested as empty strings.
///
/// Prompts are only written when `interactive`, so piped output is exactly
/// one ACCEPT or REJECT per input line.
fn test_strings(
    regex: &Regex,
    regex_text: &str,
    input: &mut impl BufRead,
    out: &mut impl Write,
    interactive: bool,
) -> MyResult<()> {
    let mut empty_strings = 0;
    loop {
        if interactive {
            writeln!(
                out,
                "\nGive a string (two consecutive empty strings will exit the program)"
            )?;
            writeln!(out, "Regular expression is: {}", regex_text)?;
            out.flush()?;
        }
        // Read raw bytes: read_line() fails on invalid UTF-8. Invalid bytes
        // become U+FFFD, which is not ASCII, so the line gets the usual
        // non-ASCII warning below
        let mut line = Vec::new();
        let bytes_read = input.read_until(b'\n', &mut line)?;
        // End of input (Ctrl-D, or the end of piped input): there is no
        // string to test. An empty line is still read as "\n", so it is
        // tested as ""
        if bytes_read == 0 {
            break;
        }
        let mut string = String::from_utf8_lossy(&line).into_owned();
        if let Some('\n') = string.chars().next_back() {
            string.pop();
        }
        if let Some('\r') = string.chars().next_back() {
            string.pop();
        }
        if string.is_empty() {
            empty_strings += 1;
        } else {
            empty_strings = 0;
        }
        if interactive && empty_strings >= 2 {
            break;
        }

        match regex.matches(&string) {
            Ok(true) => writeln!(out, "ACCEPT")?,
            Ok(false) => writeln!(out, "REJECT")?,
            // A warning, not an answer: stdout only gets answers
            Err(_) => eprintln!("The string must contain valid ASCII characters only. Try again"),
        }
    }
    Ok(())
}

//grcov-excl-start

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// The answers `test_strings` gives for `input`
    fn answers(regex: &str, input: &str, interactive: bool) -> Vec<String> {
        let compiled = Regex::new(regex).unwrap();
        let mut out = Vec::new();
        test_strings(
            &compiled,
            regex,
            &mut Cursor::new(input),
            &mut out,
            interactive,
        )
        .unwrap();
        String::from_utf8(out)
            .unwrap()
            .lines()
            .filter(|line| *line == "ACCEPT" || *line == "REJECT")
            .map(String::from)
            .collect()
    }

    #[test]
    fn interactive_two_empty_lines_stop_reading() {
        assert_eq!(answers("a", "a\n\n\na\nb\n", true), ["ACCEPT", "REJECT"]);
    }

    #[test]
    fn interactive_single_empty_line_is_tested() {
        assert_eq!(answers("a*", "\na\n", true), ["ACCEPT", "ACCEPT"]);
    }

    #[test]
    fn piped_input_is_read_to_the_end() {
        assert_eq!(
            answers("a", "a\n\n\na\nb\n", false),
            ["ACCEPT", "REJECT", "REJECT", "ACCEPT", "REJECT"]
        );
    }

    #[test]
    fn end_of_input_stops_both_modes() {
        for interactive in [true, false] {
            assert_eq!(answers("a", "a\nb", interactive), ["ACCEPT", "REJECT"]);
            assert!(answers("a", "", interactive).is_empty());
        }
    }

    /// Everything `test_strings` writes for `input`
    fn output(input: &str, interactive: bool) -> String {
        let compiled = Regex::new("a").unwrap();
        let mut out = Vec::new();
        test_strings(
            &compiled,
            "a",
            &mut Cursor::new(input),
            &mut out,
            interactive,
        )
        .unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn piped_output_is_only_the_answers() {
        assert_eq!(output("a\nb\n", false), "ACCEPT\nREJECT\n");
    }

    #[test]
    fn interactive_output_has_prompts() {
        let text = output("a\n", true);
        assert!(text.contains("Give a string"));
        assert!(text.contains("Regular expression is: a"));
        assert!(text.contains("ACCEPT"));
    }

    #[test]
    fn crlf_line_endings() {
        assert_eq!(answers("a", "a\r\nb\r\n", false), ["ACCEPT", "REJECT"]);
    }
}

//grcov-excl-stop
