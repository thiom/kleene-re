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
use std::io::{self, stdin, stdout, BufRead, Write};

type MyResult<T> = Result<T, Box<dyn Error>>;

#[derive(Debug)]
pub struct Config {
    regex: String,
    print_tokens: bool,
}

fn main() {
    pub fn get_args() -> MyResult<Config> {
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
                 The whole string must match. Two empty lines in a row, or Ctrl-D, end the program.\n\
                 More: docs/user_guide.md",
            )
            .get_matches();

        Ok(Config {
            regex: matches.value_of_lossy("regex").unwrap().trim().to_string(),
            print_tokens: matches.is_present("print_tokens"),
        })
    }

    pub fn run(config: Config) -> MyResult<()> {
        // Errors are returned, so main() prints them to stderr and exits with 1.
        // Output goes through writeln!, which returns write errors (such as a
        // closed pipe) instead of panicking like println!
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
        } else {
            match Regex::new(config.regex.to_string()) {
                Err(err) => return Err(err.into()),
                Ok(regex) => {
                    writeln!(out, "Regex read successfully")?;
                    let mut empty_strings = 0;
                    loop {
                        writeln!(
                            out,
                            "\nGive a string (two consecutive empty strings will exit the program)"
                        )?;
                        writeln!(out, "Regular expression is: {}", &config.regex)?;
                        out.flush()?;
                        // Read raw bytes: read_line() fails on invalid UTF-8.
                        // Invalid bytes become U+FFFD, which is not ASCII, so
                        // the line gets the usual non-ASCII warning below
                        let mut line = Vec::new();
                        let bytes_read = stdin().lock().read_until(b'\n', &mut line)?;
                        // End of input (Ctrl-D, or the end of piped input):
                        // there is no string to test. An empty line is
                        // still read as "\n", so it is tested as ""
                        if bytes_read == 0 {
                            break;
                        }
                        let mut input = String::from_utf8_lossy(&line).into_owned();
                        if let Some('\n') = input.chars().next_back() {
                            input.pop();
                        }
                        if let Some('\r') = input.chars().next_back() {
                            input.pop();
                        }
                        if input.is_empty() {
                            empty_strings += 1;
                        } else {
                            empty_strings = 0;
                        }
                        if empty_strings >= 2 {
                            break;
                        }

                        match regex.matches(input.to_string()) {
                            Ok(true) => writeln!(out, "ACCEPT")?,
                            Ok(false) => writeln!(out, "REJECT")?,
                            // A warning, not an answer: stdout only gets answers
                            Err(_) => eprintln!(
                                "The string must contain valid ASCII characters only. Try again"
                            ),
                        }
                    }
                }
            };
        };
        Ok(())
    }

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
