# kleene-re

A small regular expression engine written in Rust. You give it a regular
expression, it compiles the expression into a finite automaton, and then it
tells you, string by string, whether each string belongs to the language the
expression describes.

The syntax is the one from
[formal language theory](https://en.wikipedia.org/wiki/Regular_expression#Formal_language_theory):
union, concatenation and the Kleene star, which the project is named after.

```
$ cargo run -q -- 'a(b|c)*'
Regex read successfully

Give a string (two consecutive empty strings will exit the program)
Regular expression is: a(b|c)*
abcb
ACCEPT
```

## Syntax

| Operator | Example | Matches |
| --- | --- | --- |
| Concatenation | `ab` | `a` followed by `b` |
| Union | `a\|b` | `a` or `b` |
| Kleene star | `a*` | zero or more `a`s |
| Group | `(a\|b)*` | zero or more characters, each `a` or `b` |
| Empty string | `()` or `colo(u\|)r` | the empty string; here `color` and `colour` |
| Escape | `\*` | a literal `*` (also `\|`, `\(`, `\)`, `\\`) |

The star binds tightest and union loosest, so `ab*` means `a(b*)` and `ab|c`
means `(ab)|c`. A string is accepted only if the **whole** string matches;
with `-S` (search), if some part of it does.
Regexes and test strings must be ASCII, unless `-U` is given.

With `-E` (extended syntax) the usual shorthands work too: `.`, `[a-z]`,
`[^ab]`, `x+`, `x?` and `x{2,5}`. They are written out with the three
operators above as the regex is read, so the theory stays the same. With
`-U` the alphabet is all of Unicode instead of ASCII: `ä` and `日` are
characters like any other, and `.` and `--not` cover all 1,112,064.

It can also list the shortest strings of a regex's language
(`--examples N`), draw its NFA, DFA or minimal DFA (`--graph`, as Graphviz or
Mermaid), count their states (`--stats`), combine it with other regexes
(`--and`, `--minus`, `--not`), check whether the result is empty
(`--empty`), count its strings (`--count`), turn it back into a regex
(`--to-regex`), print the lines of a file that are in the language
(`--filter`, like `grep -x`), and compare two regexes as languages, showing
the shortest string that tells them apart:

```
$ kleene-re 'ab|c' --equiv 'a(b|c)'
NOT EQUIVALENT
"c" is accepted by REGEX but not by REGEX2
```

The [user guide](./docs/user_guide.md) covers the syntax in detail, with
examples and error messages.

## How it works

The program is built like a small interpreter: a regular expression is
treated as a tiny programming language and compiled into an automaton that
"runs" the input strings.

![Overview: scanner, parser, AST, NFA, DFA](./docs/img/kleene-re-overview.png)

1. The **scanner** splits the regex into tokens.
2. The recursive-descent **parser** checks the syntax and builds an
   **abstract syntax tree**.
3. The tree is turned into a **nondeterministic finite automaton** (NFA)
   with Thompson's construction.
4. The NFA is turned into a **deterministic finite automaton** (DFA) with the
   subset construction. The DFA is built lazily, one state at a time as the
   input reaches it, and every state is cached, so matching runs in time
   linear in the length of the input.
5. The **recognizer** feeds each input string through the DFA and answers
   `ACCEPT` or `REJECT`.

The constructions follow Sipser, *Introduction to the Theory of Computation*,
and Cooper & Torczon, *Engineering a Compiler*. The engine uses only Rust's
standard library; `clap` handles the command line.

## Building and running

You need [Rust and Cargo](https://www.rust-lang.org/tools/install).

```sh
cargo run -- 'a(b|c)*'          # compile and run
cargo run -- 'a*' --equiv 'a**'  # compare two regexes
cargo run -- '(0|1)*1' -n 5     # list the 5 shortest strings
cargo run -- 'a(b|c)*' -g dfa   # draw the DFA (Graphviz; -f mermaid for Mermaid)
cargo run -- '(a|b)*abb' -s     # number of states of the NFA, DFA and minimal DFA
cargo run -- '(a|b)*' --minus '(a|b)*aa(a|b)*' -n 5   # strings without "aa"
cargo run -- '(a|b)*' -c 100    # count the strings of length 100 (exactly)
cargo run -- '(a|b)*' --minus '(a|b)*aa(a|b)*' -r     # a regex for the result
cargo run -- '(0|1)*0' -x < lines.txt                 # print the lines that match
cargo run -- -E '[a-z]+[0-9]{2}' -n 3                 # extended syntax
cargo run -- -S foo --minus bar -x < lines.txt        # lines with foo but not bar
cargo run -- -U -E '[α-ω]+' -n 3                     # Unicode
cargo run -- --help             # options
cargo build --release           # optimised binary: target/release/kleene-re
```

Put the regex in single quotes so the shell doesn't interpret `|`, `*`, `(`,
`)` or `\`. Type a string and press Enter to test it; two empty lines in a
row, or Ctrl-D, end the program. Strings can also be piped in, one per line;
with `-x` (`--filter`) the program prints the matching lines instead of
`ACCEPT` or `REJECT`.

## Using it as a library

The engine is also a Rust library, `kleene_re`. Add it as a dependency
(e.g. `kleene-re = { git = "https://github.com/thiom/kleene-re" }`), then:

```rust
use kleene_re::{language, Automaton, Combine, Regex, Syntax};

let regex = Regex::with_syntax("[a-z]+@[a-z]+\\.com", Syntax::Extended)?;
assert_eq!(regex.matches("someone@example.com"), Ok(true));

// languages: strings of a's and b's without "aa"
let all = Automaton::new(&Regex::new("(a|b)*")?);
let with_aa = Automaton::new(&Regex::new("(a|b)*aa(a|b)*")?);
let no_aa = all.product(&with_aa, Combine::Minus);
assert_eq!(language::count_strings(&no_aa, 10).to_string(), "144");
```

`cargo doc --open` shows the documentation of the API.

## Testing

```sh
cargo test             # unit, end-to-end, library and documentation tests
./gen_coverage.sh      # HTML coverage report in coverage/ (needs grcov and llvm-tools)
```

## Documentation

* [User guide](./docs/user_guide.md): syntax, examples, options and error
  messages
* [Architecture](./docs/architecture.md): how the program is built, with
  diagrams of every part
