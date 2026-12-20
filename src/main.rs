mod ast;
mod dfa;
mod nfa;
mod nfa_fragment;
mod parser;
mod regex;
mod scanner;
mod tokens;

use crate::parser::Parser;
use crate::regex::Regex;
use crate::scanner::Scanner;
use clap::{crate_version, App, Arg};
use std::error::Error;
use std::io::{self, stdin, stdout, BufRead, IsTerminal, Write};

type MyResult<T> = Result<T, Box<dyn Error>>;

#[derive(Debug)]
pub struct Config {
    regex: String,
    print_tokens: bool,
}

fn main() {
    if let Err(e) = get_args().and_then(run) {
        // The reader of our output has gone away (e.g. `| head -1`): there is
        // nobody left to tell, so stop quietly like other command-line tools
        if let Some(io_error) = e.downcast_ref::<io::Error>() {
            if io_error.kind() == io::ErrorKind::BrokenPipe {
                std::process::exit(0);
            }
        }
        eprintln!("{}", e);
        std::process::exit(1);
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
        .after_help(
            "SYNTAX:\n    \
             ab     concatenation      a|b    union\n    \
             a*     zero or more a     (ab)   group\n    \
             ()     empty string       \\*     literal * (also \\| \\( \\) \\\\)\n\n\
             The whole string must match. In a terminal, two empty lines in a row\n\
             or Ctrl-D end the program; piped input is read to the end.\n\
             More: docs/user_guide.md",
        )
        .get_matches();

    Ok(Config {
        // Used exactly as given: the shell has already removed the quotes, and
        // spaces at the ends are part of the regex (e.g. an escaped `a\ `)
        regex: matches.value_of_lossy("regex").unwrap().to_string(),
        print_tokens: matches.is_present("print_tokens"),
    })
}

/// Errors are returned, so main() prints them to stderr and exits with 1.
/// Output goes through writeln!, which returns write errors (such as a
/// closed pipe) instead of panicking like println!
fn run(config: Config) -> MyResult<()> {
    let mut out = stdout();

    // Checked before both modes: tokens hold one byte, so non-ASCII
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
        return Ok(());
    }

    let regex = Regex::new(config.regex.to_string())?;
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
    )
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

        match regex.matches(string) {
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
        let compiled = Regex::new(regex.to_string()).unwrap();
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
        let compiled = Regex::new("a".to_string()).unwrap();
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
