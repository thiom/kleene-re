use clap::{crate_version, App, Arg};
use kleene_re::to_regex::{self, ToRegexError};
use kleene_re::{graph, language, Alphabet, Automaton, Combine, Options, Regex, Syntax, MAX_DEPTH};
use std::error::Error;
use std::io::{self, stdin, stdout, BufRead, IsTerminal, Write};

type MyResult<T> = Result<T, Box<dyn Error>>;

/// Exit status, following grep and diff: 0 = success (or equivalent),
/// 1 = a negative answer (not equivalent), 2 = error
const EXIT_OK: i32 = 0;
const EXIT_NO: i32 = 1;
const EXIT_ERROR: i32 = 2;

/// The error for a non-ASCII regex without -U
const NOT_ASCII: &str =
    "Regular expression must contain valid ASCII characters only (-U allows Unicode).";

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
    /// Language operations: L = REGEX (complemented if `not`) ∩ each of
    /// `and` ∖ each of `minus`
    and: Vec<String>,
    minus: Vec<String>,
    not: bool,
    /// Check whether the language is empty (--empty)
    empty: bool,
    /// Count the strings of one length, or all of them (--count)
    count: Option<Count>,
    /// Print a regex for the language (--to-regex)
    to_regex: bool,
    /// Print the input lines that are in the language (--filter)
    filter: bool,
    /// Read every regex in the extended syntax (-E)
    extended: bool,
    /// Strings are made of Unicode characters, not only ASCII (-U)
    unicode: bool,
    /// Let every regex match anywhere inside a string (-S)
    search: bool,
    /// The most DFA states kept cached while matching (--cache-limit)
    cache_limit: usize,
}

/// What --count counts
#[derive(Debug, PartialEq)]
enum Count {
    Length(usize),
    All,
}

impl Config {
    /// How every regex is read: -E, -S and -U
    fn options(&self) -> Options {
        Options {
            syntax: if self.extended {
                Syntax::Extended
            } else {
                Syntax::Classic
            },
            search: self.search,
            alphabet: if self.unicode {
                Alphabet::Unicode
            } else {
                Alphabet::Ascii
            },
            cache_limit: self.cache_limit,
        }
    }

    /// Is the language more than REGEX itself?
    fn combined(&self) -> bool {
        self.not || !self.and.is_empty() || !self.minus.is_empty()
    }

    /// The line shown above each prompt in a terminal
    fn description(&self) -> String {
        let anywhere = if self.search {
            " (anywhere in the string)"
        } else {
            ""
        };
        if !self.combined() {
            return format!("Regular expression is: {}{}", self.regex, anywhere);
        }
        let mut text = if self.not {
            format!("Language is: NOT '{}'", self.regex)
        } else {
            format!("Language is: '{}'", self.regex)
        };
        for other in &self.and {
            text += &format!(" AND '{}'", other);
        }
        for other in &self.minus {
            text += &format!(" MINUS '{}'", other);
        }
        text + anywhere
    }

    /// Compiles one of the regexes with the -E and -S settings
    fn compile(&self, text: &str) -> Result<Regex, String> {
        Regex::with_options(text, self.options())
    }
}

/// Anything that can answer whether a string is in a language
trait Matcher {
    fn matches(&self, string: &str) -> Result<bool, String>;
    /// The characters strings may have
    fn alphabet(&self) -> Alphabet;
}

impl Matcher for Regex {
    fn matches(&self, string: &str) -> Result<bool, String> {
        Regex::matches(self, string)
    }

    fn alphabet(&self) -> Alphabet {
        Regex::alphabet(self)
    }
}

impl Matcher for Automaton {
    fn matches(&self, string: &str) -> Result<bool, String> {
        if !Automaton::alphabet(self).allows(string) {
            return Err("Input string was not ascii".to_string());
        }
        Ok(self.accepts(string))
    }

    fn alphabet(&self) -> Alphabet {
        Automaton::alphabet(self)
    }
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
            Arg::with_name("and")
                .short("a")
                .long("and")
                .value_name("REGEX2")
                .takes_value(true)
                .multiple(true)
                .number_of_values(1)
                .allow_hyphen_values(true)
                .conflicts_with("print_tokens")
                .help(
                    "Language operation: only strings that REGEX2 also accepts (can be repeated)",
                ),
        )
        .arg(
            Arg::with_name("minus")
                .short("m")
                .long("minus")
                .value_name("REGEX2")
                .takes_value(true)
                .multiple(true)
                .number_of_values(1)
                .allow_hyphen_values(true)
                .conflicts_with("print_tokens")
                .help(
                    "Language operation: leave out strings that REGEX2 accepts (can be repeated)",
                ),
        )
        .arg(
            Arg::with_name("not")
                .long("not")
                .takes_value(false)
                .conflicts_with("print_tokens")
                .help(
                    "Language operation: every string that REGEX does not accept (over ASCII, \
                     or Unicode with -U)",
                ),
        )
        .arg(
            Arg::with_name("empty")
                .long("empty")
                .takes_value(false)
                .conflicts_with_all(&["print_tokens", "equiv", "examples", "graph", "stats"])
                .help("Checks whether the language is empty; if not, prints its shortest string"),
        )
        .arg(
            Arg::with_name("count")
                .short("c")
                .long("count")
                .value_name("N|all")
                .takes_value(true)
                .conflicts_with_all(&[
                    "print_tokens",
                    "equiv",
                    "examples",
                    "graph",
                    "stats",
                    "empty",
                ])
                .help("Counts the strings of length N in the language, or all of them"),
        )
        .arg(
            Arg::with_name("to_regex")
                .short("r")
                .long("to-regex")
                .takes_value(false)
                .conflicts_with_all(&[
                    "print_tokens",
                    "equiv",
                    "examples",
                    "graph",
                    "stats",
                    "empty",
                    "count",
                ])
                .help("Prints a regex for the language (useful with --and, --minus, --not)"),
        )
        .arg(
            Arg::with_name("filter")
                .short("x")
                .long("filter")
                .takes_value(false)
                .conflicts_with_all(&[
                    "print_tokens",
                    "equiv",
                    "examples",
                    "graph",
                    "stats",
                    "empty",
                    "count",
                    "to_regex",
                ])
                .help(
                    "Prints the lines of stdin that are in the language, like grep -x \
                     (with --not: the lines that are not)",
                ),
        )
        .arg(
            Arg::with_name("extended")
                .short("E")
                .long("extended")
                .takes_value(false)
                .help(
                    "Reads every regex in the extended syntax, which adds . [a-z] [^a] + ? {n,m} \
                     (see EXTENDED SYNTAX)",
                ),
        )
        .arg(
            Arg::with_name("unicode")
                .short("U")
                .long("unicode")
                .takes_value(false)
                .help(
                    "Strings are made of Unicode characters, not only ASCII: regexes and input \
                     may use any character, and . [^a] --not --count cover all of Unicode",
                ),
        )
        .arg(
            Arg::with_name("search")
                .short("S")
                .long("search")
                .takes_value(false)
                .help(
                    "Lets every regex match anywhere inside the string, not only the whole \
                     string: r means .*r.* (like grep without -x)",
                ),
        )
        .arg(
            Arg::with_name("cache_limit")
                .long("cache-limit")
                .value_name("STATES")
                .takes_value(true)
                .help(
                    "The most DFA states kept cached while matching (default 100000); when the \
                     cache is full it is emptied, which bounds memory but costs speed",
                ),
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
             EXTENDED SYNTAX (-E):\n    \
             .      any character            a+      one or more a\n    \
             [a-z]  one of a..z              a?      a or nothing\n    \
             [^ab]  any character but a, b   a{2,5}  2 to 5 a's (also {2} {2,} {,5})\n    \
             \\. \\[ \\] \\+ \\? \\{ \\}  the characters themselves\n\n\
             Characters are ASCII; with -U, any Unicode characters.\n\
             The whole string must match; with -S, any part of it. In a terminal, two empty lines in a row\n\
             or Ctrl-D end the program; piped input is read to the end.\n\n\
             LANGUAGE OPERATIONS:\n    \
             The language is REGEX (complemented first with --not), intersected\n    \
             with every --and and minus every --minus. Every mode works on it.\n\n\
             EXIT STATUS:\n    \
             0  success; with --equiv: equivalent; with --empty: empty;\n       \
             with --filter: some line was printed\n    \
             1  with --equiv: not equivalent; with --empty: not empty;\n       \
             with --filter: no line was printed\n    \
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
        and: values(&matches, "and"),
        minus: values(&matches, "minus"),
        not: matches.is_present("not"),
        empty: matches.is_present("empty"),
        count: match matches.value_of("count") {
            None => None,
            Some("all") => Some(Count::All),
            Some(n) => {
                Some(Count::Length(n.parse().map_err(|_| {
                    format!("--count needs a length or 'all', not '{}'", n)
                })?))
            }
        },
        to_regex: matches.is_present("to_regex"),
        filter: matches.is_present("filter"),
        extended: matches.is_present("extended"),
        unicode: matches.is_present("unicode"),
        search: matches.is_present("search"),
        cache_limit: match matches.value_of("cache_limit") {
            None => Options::default().cache_limit,
            Some(n) => n
                .parse()
                .map_err(|_| format!("--cache-limit needs a number of states, not '{}'", n))?,
        },
    })
}

/// All values given to a repeatable option, in order
fn values(matches: &clap::ArgMatches, name: &str) -> Vec<String> {
    matches.values_of_lossy(name).unwrap_or_default()
}

/// Returns the exit status. Errors are returned, so main() prints them to
/// stderr and exits with 2. Output goes through writeln!, which returns
/// write errors (such as a closed pipe) instead of panicking like println!
fn run(config: Config) -> MyResult<i32> {
    let mut out = stdout();

    // Checked before every mode, the token dump included
    if !config.options().alphabet.allows(&config.regex) {
        return Err(NOT_ASCII.into());
    };
    if config.print_tokens {
        for token in kleene_re::tokens(&config.regex, config.options()) {
            writeln!(out, "{}", token)?;
        }
        return Ok(EXIT_OK);
    }

    let regex = config.compile(&config.regex)?;
    if let Some(other) = &config.equiv {
        let language = language_of(&config, &regex)?;
        let other = Automaton::new(&compile(&config, other, "REGEX2")?);
        return compare(&language, &other, &mut out);
    }
    if let Some(limit) = config.examples {
        return list_examples(&language_of(&config, &regex)?, limit, &mut out);
    }
    if config.stats {
        return print_stats(&config, &language_of(&config, &regex)?, &mut out);
    }
    if config.empty {
        return check_empty(&language_of(&config, &regex)?, &mut out);
    }
    if config.to_regex {
        let language = language_of(&config, &regex)?;
        return match to_regex::to_regex(&language, config.options().syntax) {
            Ok(text) => {
                writeln!(out, "{}", text)?;
                Ok(EXIT_OK)
            }
            Err(ToRegexError::EmptyLanguage) => Err("The language is empty, and the regex \
                 syntax has no expression for the empty language."
                .into()),
            Err(ToRegexError::OtherCharacters) => Err("The language contains characters that \
                 none of the regexes mention (e.g. from --not). Writing them out would need \
                 a union of up to 128 characters, control characters included, so \
                 --to-regex does not do it. With -E it can: [^...] writes them."
                .into()),
            Err(ToRegexError::TooLong) => Err(format!(
                "The regex would be longer than {} characters: state elimination can \
                 make regexes exponentially longer than the automaton. \
                 --graph min-dfa shows the automaton instead.",
                to_regex::MAX_LENGTH
            )
            .into()),
            Err(ToRegexError::TooDeep) => Err(format!(
                "The regex would nest parentheses more than {} levels deep, which this \
                 program cannot read back. --graph min-dfa shows the automaton instead.",
                MAX_DEPTH
            )
            .into()),
        };
    }
    if let Some(count) = &config.count {
        let language = language_of(&config, &regex)?;
        match count {
            Count::Length(length) => {
                writeln!(out, "{}", language::count_strings(&language, *length))?
            }
            Count::All => match language::count_all_strings(&language) {
                Some(total) => writeln!(out, "{}", total)?,
                None => writeln!(out, "infinite")?,
            },
        }
        return Ok(EXIT_OK);
    }
    if let Some(automaton) = &config.graph {
        let (graph, name) = match automaton.as_str() {
            "nfa" if config.combined() => {
                return Err(
                    "--graph nfa is not available with --and, --minus or --not: \
                            the combined language is built as a DFA. Use --graph dfa"
                        .into(),
                )
            }
            "nfa" => (graph::nfa_graph(&config.regex, config.options())?, "NFA"),
            "dfa" => (graph::dfa_graph(&language_of(&config, &regex)?), "DFA"),
            _ => (
                graph::dfa_graph(&language_of(&config, &regex)?.minimized()),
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
    // A plain regex is matched with its lazy DFA; a combined language needs
    // the complete automaton
    let combined;
    let matcher: &dyn Matcher = if config.combined() {
        combined = language_of(&config, &regex)?;
        &combined
    } else {
        &regex
    };
    if config.filter {
        // Buffered: a filter may write a large share of a large file
        let mut out = io::BufWriter::new(out.lock());
        let printed = filter_lines(matcher, &mut stdin().lock(), &mut out)?;
        out.flush()?;
        return Ok(if printed { EXIT_OK } else { EXIT_NO });
    }
    let interactive = stdin().is_terminal();
    if interactive {
        writeln!(out, "Regex read successfully")?;
    }
    test_strings(
        matcher,
        &config.description(),
        &mut stdin().lock(),
        &mut out,
        interactive,
    )?;
    Ok(EXIT_OK)
}

/// Compiles a regex given to an option; errors name the option
fn compile(config: &Config, text: &str, option: &str) -> MyResult<Regex> {
    if !config.options().alphabet.allows(text) {
        return Err(format!("{}: {}", option, NOT_ASCII).into());
    }
    Ok(config
        .compile(text)
        .map_err(|err| format!("{}: {}", option, err))?)
}

/// The language the options describe, as a complete DFA: REGEX
/// (complemented if --not), intersected with each --and, minus each --minus
fn language_of(config: &Config, regex: &Regex) -> MyResult<Automaton> {
    let mut language = Automaton::new(regex);
    if config.not {
        language = language.complement();
    }
    for other in &config.and {
        let other = Automaton::new(&compile(config, other, "--and")?);
        language = language.product(&other, Combine::And);
    }
    for other in &config.minus {
        let other = Automaton::new(&compile(config, other, "--minus")?);
        language = language.product(&other, Combine::Minus);
    }
    Ok(language)
}

/// --empty: prints EMPTY (exit status 0), or NOT EMPTY and the shortest
/// string of the language (exit status 1)
fn check_empty(language: &Automaton, out: &mut impl Write) -> MyResult<i32> {
    match language::shortest_strings(language, 1).first() {
        None => {
            writeln!(out, "EMPTY")?;
            Ok(EXIT_OK)
        }
        Some(string) => {
            writeln!(out, "NOT EMPTY")?;
            writeln!(out, "{:?} is in the language", string)?;
            Ok(EXIT_NO)
        }
    }
}

/// --stats: the number of states of each automaton built from the regex.
/// The DFAs are complete, so their counts include the dead state, if any.
/// A combined language (--and, --minus, --not) has no NFA
fn print_stats(config: &Config, dfa: &Automaton, out: &mut impl Write) -> MyResult<i32> {
    let minimal = dfa.minimized();
    if !config.combined() {
        let nfa_states = graph::nfa_graph(&config.regex, config.options())?.states;
        writeln!(out, "NFA:          {}", nfa_states)?;
    }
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
fn list_examples(language: &Automaton, limit: usize, out: &mut impl Write) -> MyResult<i32> {
    let strings = language::shortest_strings(language, limit);
    for string in &strings {
        writeln!(out, "{:?}", string)?;
    }
    if strings.is_empty() && limit > 0 {
        Ok(EXIT_NO)
    } else {
        Ok(EXIT_OK)
    }
}

/// --equiv: compares `language` with `other`, the language of REGEX2.
/// Prints EQUIVALENT (exit status 0), or NOT EQUIVALENT and the shortest
/// string that only one of them accepts (exit status 1)
fn compare(language: &Automaton, other: &Automaton, out: &mut impl Write) -> MyResult<i32> {
    match language::shortest_difference(language, other) {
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

/// How `read_line` went
#[derive(PartialEq)]
enum Line {
    /// The end of the input: there is no line
    End,
    /// A line, in `line`
    Read,
    /// A line that is not valid UTF-8, so it is no string at all
    Invalid,
}

/// Reads one line from `input` into `line`, without its line ending (\n or
/// \r\n); `raw` gets its bytes as they were read
fn read_line(input: &mut impl BufRead, raw: &mut Vec<u8>, line: &mut String) -> io::Result<Line> {
    raw.clear();
    // Read raw bytes: read_line() fails on invalid UTF-8
    if input.read_until(b'\n', raw)? == 0 {
        return Ok(Line::End);
    }
    let mut end = raw.len();
    if raw[..end].ends_with(b"\n") {
        end -= 1;
    }
    if raw[..end].ends_with(b"\r") {
        end -= 1;
    }
    line.clear();
    match std::str::from_utf8(&raw[..end]) {
        Ok(text) => {
            line.push_str(text);
            Ok(Line::Read)
        }
        Err(_) => Ok(Line::Invalid),
    }
}

/// The warning for a line that is not a string over the alphabet
fn not_a_string(alphabet: Alphabet) -> &'static str {
    match alphabet {
        Alphabet::Ascii => "The string must contain valid ASCII characters only. Try again",
        Alphabet::Unicode => "The string must be valid UTF-8. Try again",
    }
}

/// --filter: writes each line of `input` that is in the language to `out`,
/// unchanged, like `grep -x`. Lines with characters outside the alphabet
/// (or that are not valid UTF-8) are not in any language, so they are left
/// out without a warning. Returns whether any line was written
fn filter_lines(
    matcher: &dyn Matcher,
    input: &mut impl BufRead,
    out: &mut impl Write,
) -> MyResult<bool> {
    let mut raw = Vec::new();
    let mut line = String::new();
    let mut printed = false;
    loop {
        match read_line(input, &mut raw, &mut line)? {
            Line::End => break,
            Line::Invalid => continue,
            Line::Read => {}
        }
        if let Ok(true) = matcher.matches(&line) {
            out.write_all(&raw)?;
            // The last line may have no line ending
            if !raw.ends_with(b"\n") {
                out.write_all(b"\n")?;
            }
            printed = true;
        }
    }
    Ok(printed)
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
    matcher: &dyn Matcher,
    description: &str,
    input: &mut impl BufRead,
    out: &mut impl Write,
    interactive: bool,
) -> MyResult<()> {
    let mut empty_strings = 0;
    let mut raw = Vec::new();
    let mut string = String::new();
    loop {
        if interactive {
            writeln!(
                out,
                "\nGive a string (two consecutive empty strings will exit the program)"
            )?;
            writeln!(out, "{}", description)?;
            out.flush()?;
        }
        // End of input (Ctrl-D, or the end of piped input): there is no
        // string to test. An empty line is still read as "\n", so it is
        // tested as "". A line with invalid UTF-8 gets a warning instead
        let read = read_line(input, &mut raw, &mut string)?;
        if read == Line::End {
            break;
        }
        if read == Line::Read && string.is_empty() {
            empty_strings += 1;
        } else {
            empty_strings = 0;
        }
        if interactive && empty_strings >= 2 {
            break;
        }

        let answer = match read {
            Line::Invalid => Err(()),
            _ => matcher.matches(&string).map_err(|_| ()),
        };
        match answer {
            Ok(true) => writeln!(out, "ACCEPT")?,
            Ok(false) => writeln!(out, "REJECT")?,
            // A warning, not an answer: stdout only gets answers
            Err(()) => eprintln!("{}", not_a_string(matcher.alphabet())),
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
            &format!("Regular expression is: {}", regex),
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
            "Regular expression is: a",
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

    fn config(regex: &str, and: &[&str], minus: &[&str], not: bool) -> Config {
        Config {
            regex: regex.to_string(),
            print_tokens: false,
            equiv: None,
            examples: None,
            graph: None,
            format: "dot".to_string(),
            stats: false,
            and: and.iter().map(|s| s.to_string()).collect(),
            minus: minus.iter().map(|s| s.to_string()).collect(),
            not,
            empty: false,
            count: None,
            to_regex: false,
            filter: false,
            extended: false,
            unicode: false,
            search: false,
            cache_limit: Options::default().cache_limit,
        }
    }

    #[test]
    fn description_mentions_search() {
        let mut c = config("ab", &[], &[], false);
        c.search = true;
        assert_eq!(
            c.description(),
            "Regular expression is: ab (anywhere in the string)"
        );
        c.minus = vec!["c".to_string()];
        assert_eq!(
            c.description(),
            "Language is: 'ab' MINUS 'c' (anywhere in the string)"
        );
    }

    #[test]
    fn description_of_the_language() {
        assert_eq!(
            config("a*", &[], &[], false).description(),
            "Regular expression is: a*"
        );
        assert_eq!(
            config("a*", &["b", "c"], &["d"], true).description(),
            "Language is: NOT 'a*' AND 'b' AND 'c' MINUS 'd'"
        );
    }

    #[test]
    fn language_of_combines_in_order() {
        let c = config(
            "(a|b|c)*",
            &["(a|b|c)*a(a|b|c)*"],
            &["(a|b|c)*c(a|b|c)*"],
            false,
        );
        let language = language_of(&c, &Regex::new(&c.regex).unwrap()).unwrap();
        assert!(language.accepts("ab"));
        assert!(!language.accepts("ac")); // has c
        assert!(!language.accepts("bb")); // no a
                                          // --not applies to REGEX only, before the other operations
        let c = config("a", &["(a|b)*"], &[], true);
        let language = language_of(&c, &Regex::new(&c.regex).unwrap()).unwrap();
        assert!(language.accepts("b") && language.accepts("aa") && language.accepts(""));
        assert!(!language.accepts("a") && !language.accepts("c"));
    }

    #[test]
    fn crlf_line_endings() {
        assert_eq!(answers("a", "a\r\nb\r\n", false), ["ACCEPT", "REJECT"]);
    }

    /// What `filter_lines` writes for `input`, and whether it wrote anything
    fn filtered(regex: &str, input: &[u8]) -> (String, bool) {
        let compiled = Regex::new(regex).unwrap();
        let mut out = Vec::new();
        let printed = filter_lines(&compiled, &mut Cursor::new(input), &mut out).unwrap();
        (String::from_utf8_lossy(&out).into_owned(), printed)
    }

    #[test]
    fn filter_prints_matching_lines_unchanged() {
        assert_eq!(
            filtered("a*b", b"ab\nba\naab\r\n\nb"),
            ("ab\naab\r\nb\n".to_string(), true)
        );
        // The empty line is a string too
        assert_eq!(filtered("a*", b"\nb\n"), ("\n".to_string(), true));
        assert_eq!(filtered("a", b"b\nc\n"), (String::new(), false));
        assert_eq!(filtered("a", b""), (String::new(), false));
    }

    #[test]
    fn filter_leaves_out_non_ascii_lines() {
        // Not even the complement contains them
        let c = config("a", &[], &[], true);
        let language = language_of(&c, &Regex::new("a").unwrap()).unwrap();
        let mut out = Vec::new();
        let input: &[u8] = b"b\n\xc3\xa4\n\xff\na\n";
        filter_lines(&language, &mut Cursor::new(input), &mut out).unwrap();
        assert_eq!(out, b"b\n");
    }
}

//grcov-excl-stop
