# Architecture

This document describes how the program works, how it is implemented and why.
Build and usage instructions are in the repository root `README.md` and in
[`user_guide.md`](./user_guide.md).

All diagrams are [Mermaid](https://mermaid.js.org/) and follow the
[C4 model](https://c4model.com/): section 4 zooms in from the system context
(level 1) down to the code (level 4); sections 5–8 then show the runtime
behaviour.

## 1. Overview

`kleene-re` is a command-line interpreter for regular expressions in the sense
of formal language theory. The user gives one regular expression as a
command-line argument; the program compiles it into a finite automaton and
then reads strings from standard input one by one, answering `ACCEPT` or
`REJECT` depending on whether the string belongs to the language the
expression defines. The program ends at the end of input; in a terminal,
two consecutive empty lines also end it.

With `--equiv REGEX2`, the program instead compares the languages of two
regular expressions and, if they differ, prints the shortest string that
only one of them accepts. With `--examples N`, it lists the N shortest
strings of the language; `--graph nfa|dfa|min-dfa` prints one of its
automata as a Graphviz or Mermaid graph, and `--stats` counts their states.
`--and`, `--minus` and `--not` combine REGEX with other regexes into a new
language (intersection, difference, complement), which every mode then
works on, `--empty` checks whether a language is empty, `--count` counts
its strings of a given length, and `--to-regex` turns the automaton back
into a regex (section 9). With `--filter` (`-x`) the program works like
`grep -x` instead: it prints the input lines that are in the language and
leaves out the rest (section 5.1).

Only the three fundamental operators (union, concatenation and Kleene star)
plus grouping are supported, and strings are made of ASCII characters
unless `-U` makes the alphabet all of Unicode (section 6.7). With `-E`
the parser also accepts the shorthands `.`, `[a-z]`, `[^ab]`, `+`, `?` and
`{n,m}`, which it writes out with the three operators as it reads them
(section 6.5). A string is accepted only if the **whole** string matches;
with `-S` every regex r is read as `.*r.*` instead, so it matches strings
that contain a match (section 6.6).

The design follows the classic interpreter / compiler pipeline:

```
regex text ─► Scanner ─► tokens ─► Parser ─► AST ─► Thompson construction ─► NFA ─► subset construction ─► DFA ─► Recognizer ─► ACCEPT / REJECT
```

The NFA and DFA constructions follow Sipser, *Introduction to the Theory of
Computation* and Cooper & Torczon, *Engineering a Compiler*.

## 2. Technology

| Part | Choice | Reason |
| --- | --- | --- |
| Language | Rust, edition 2021 | Course choice; enums and pattern matching suit ASTs well |
| Build / packaging | Cargo (`Cargo.toml`, `Cargo.lock`) | Standard Rust tooling |
| Argument parsing | `clap` 2 | `--help`, `--version` and flag parsing for free |
| Random test data | `rand` 0.8 (dev-dependency) | Generates random strings in unit tests; not linked into the program |
| Tests | Built-in `cargo test`: unit tests inside each module, end-to-end tests with `assert_cmd` + `predicates` (dev-dependencies) | Unit tests need no framework; `assert_cmd` runs the real binary |
| Coverage | `grcov` + LLVM source-based coverage (`gen_coverage.sh`) | HTML report of all source files, end-to-end tests included |

The engine itself uses only the standard library (`HashMap`, `HashSet`,
`BTreeSet`, `RefCell`).

## 3. Directory structure

```
Cargo.toml, Cargo.lock    crate metadata (crate name kleene-re) and dependencies
gen_coverage.sh           builds with coverage instrumentation, runs tests,
                          writes an HTML report to coverage/
docs/
  architecture.md         this document
  user_guide.md           usage instructions
  img/                    figures used in the README and the report
src/
  lib.rs                  library root (crate kleene_re): the public API, re-exports
  main.rs                 CLI: argument parsing (clap), the read–match loop;
                          uses only the library's public API
  regex.rs                Regex: public facade, compiles a regex and matches strings
  tokens.rs               TokenType and Token
  options.rs              Options: syntax (-E), searching (-S) and alphabet (-U)
  charset.rs              Alphabet and CharSet: sets of characters as sorted ranges,
                          written as a class; the groups an automaton's columns use
  scanner.rs              Scanner: regex text → tokens (handles \ escapes;
                          classes and counts in the extended syntax)
  parser.rs               Parser: recursive-descent parser, tokens → AST → NFA
  ast.rs                  Node (AST) and Counter; Thompson construction (to_fragment)
  nfa_fragment.rs         NFAFragment: partial automaton used while building the NFA
  nfa.rs                  NFA: ε-closure and conversion to DFA
  automaton.rs            Automaton: a complete DFA over the alphabet, explicitly;
                          minimisation (Hopcroft), complement, product
  language.rs             language operations: equivalence (--equiv),
                          shortest strings (--examples)
  graph.rs                drawing the NFA or DFA as Graphviz DOT or Mermaid (--graph)
  natural.rs              Natural: arbitrary-size natural numbers for --count
  to_regex.rs             automaton → regex by state elimination (--to-regex)
  dfa.rs                  DFA and Recognizer: runs the input string through the automaton
tests/
  cli.rs                  end-to-end tests that run the compiled binary (assert_cmd)
  library.rs              tests that use the library through its public API only
```

Dependencies between modules only point "down the pipeline": the scanner
knows nothing about the parser, the AST knows nothing about tokens, and the
automata know nothing about syntax. `regex.rs` is the only module that wires
the whole pipeline together. The crate is a library (`lib.rs`) plus a
binary (`main.rs`) that uses it like any other crate would, through the
public API (section 4.2), so the CLI cannot reach into the pipeline.

## 4. Architecture (C4)

### 4.1 Level 1: System context

```mermaid
%%{init: {'theme':'base','themeVariables':{'background':'#1e1e1e','primaryColor':'#2b2b2b','primaryTextColor':'#e6e6e6','primaryBorderColor':'#6e6e6e','lineColor':'#bdbdbd','secondaryColor':'#2b2b2b','tertiaryColor':'#232323','clusterBkg':'#232323','clusterBorder':'#5a5a5a','edgeLabelBackground':'#1e1e1e','fontFamily':'ui-sans-serif, system-ui, -apple-system, sans-serif','fontSize':'14px'}}}%%
flowchart TB
    user["<b>User</b><br/><i>[Person]</i><br/><br/>Writes a regular expression and<br/>tests strings against it in a terminal"]
    dev["<b>Developer</b><br/><i>[Person]</i><br/><br/>Builds, tests and measures<br/>coverage of the program"]

    sys["<b>kleene-re</b><br/><i>[Software System]</i><br/><br/>Decides whether strings belong to the<br/>language defined by a regular expression"]

    cargo["<b>Rust toolchain</b><br/><i>[External System]</i><br/><br/>cargo, rustc, crates.io"]
    grcov["<b>grcov</b><br/><i>[External System]</i><br/><br/>Turns LLVM profiling data<br/>into an HTML coverage report"]

    user -- "Runs with a regex argument,<br/>types test strings" --> sys
    sys -- "Prints ACCEPT / REJECT<br/>or an error message" --> user
    dev -- "cargo build / run / test" --> cargo
    cargo -- "Compiles, fetches clap and rand,<br/>runs unit tests" --> sys
    dev -- "./gen_coverage.sh" --> grcov
    grcov -- "Reads .profraw files<br/>from test runs" --> sys

    classDef person fill:#3a3a3a,stroke:#9a9a9a,color:#f0f0f0
    classDef system fill:#2b2b2b,stroke:#d0d0d0,stroke-width:2px,color:#f0f0f0
    classDef external fill:#242424,stroke:#6e6e6e,stroke-dasharray:4 3,color:#bdbdbd
    class user,dev person
    class sys system
    class cargo,grcov external
```

The program has no network access, no files and no persistent state: its
only interfaces are command-line arguments, standard input and standard
output/error.

### 4.2 Level 2: Containers

```mermaid
%%{init: {'theme':'base','themeVariables':{'background':'#1e1e1e','primaryColor':'#2b2b2b','primaryTextColor':'#e6e6e6','primaryBorderColor':'#6e6e6e','lineColor':'#bdbdbd','secondaryColor':'#2b2b2b','tertiaryColor':'#232323','clusterBkg':'#232323','clusterBorder':'#5a5a5a','edgeLabelBackground':'#1e1e1e','fontFamily':'ui-sans-serif, system-ui, -apple-system, sans-serif','fontSize':'14px'}}}%%
flowchart TB
    user["<b>User</b><br/><i>[Person]</i>"]
    term["<b>Terminal</b><br/><i>[External: shell, stdin/stdout]</i>"]

    subgraph boundary["kleene-re [Software System]"]
        direction TB
        bin["<b>kleene-re binary</b><br/><i>[Container: Rust executable, main.rs]</i><br/><br/>CLI front end: arguments,<br/>input and output, exit status"]
        lib["<b>kleene_re library</b><br/><i>[Container: Rust library crate, lib.rs]</i><br/><br/>Regex engine and language<br/>operations, public API"]
        other["<b>Other Rust programs</b><br/><i>[External: crates that depend on kleene-re]</i>"]
        tests["<b>Unit test harness</b><br/><i>[Container: cargo test binary]</i><br/><br/>cfg(test) modules compiled<br/>together with the engine"]
        cov["<b>Coverage report</b><br/><i>[Container: static HTML, coverage/]</i><br/><br/>Generated, not version-controlled"]
    end

    user -- "Types" --> term
    term -- "argv: REGEX [-t]<br/>stdin: one string per line" --> bin
    bin -- "stdout: ACCEPT / REJECT, tokens,<br/>prompts (terminal only)<br/>stderr: error messages, warnings" --> term
    bin -- "Regex, Automaton, language,<br/>graph, to_regex, tokens" --> lib
    other -. "the same public API" .-> lib
    tests -- "Calls the engine modules directly<br/>(same source, test build)" --> lib
    tests -- "Writes .profraw → grcov" --> cov

    classDef person fill:#3a3a3a,stroke:#9a9a9a,color:#f0f0f0
    classDef container fill:#2b2b2b,stroke:#d0d0d0,stroke-width:2px,color:#f0f0f0
    classDef external fill:#242424,stroke:#6e6e6e,stroke-dasharray:4 3,color:#bdbdbd
    class user person
    class bin,lib,tests,cov container
    class term,other external
```

The package builds two crates from the same sources: the library
`kleene_re` (`src/lib.rs`) and the executable `kleene-re` (`src/main.rs`),
which depends on the library. The library's public API is small:

| Item | What it is |
| --- | --- |
| `Regex` | `new`, `with_syntax`, `with_options` compile; `matches` answers for one string; `alphabet`; `cache_stats` (cached DFA states, times the cache was emptied) |
| `Options`, `Syntax`, `Alphabet` | How a regex is read and run: `Classic` or `Extended` syntax, searching, `Ascii` or `Unicode`, and the cache limit (`cache_limit`, default 100,000 DFA states) |
| `Automaton`, `Combine` | The complete DFA of a regex: `new`, `accepts`, `complement`, `product`, `minimized`, `len`, `dead_states`, `is_infinite` |
| `language` | `shortest_strings`, `shortest_difference` (`Difference`), `count_strings`, `count_all_strings` (`Natural`) |
| `graph` | `nfa_graph`, `dfa_graph` (`Graph`), `to_dot`, `to_mermaid` |
| `to_regex` | `to_regex`, `ToRegexError`, `MAX_LENGTH` |
| `tokens`, `Token`, `TokenType`, `CharSet`, `MAX_DEPTH` | The token dump of `-t`, the character sets of classes, and the nesting limit |

The pipeline itself (scanner, parser, AST, NFA, DFA) stays private, and so
do the fields of `Automaton` and helpers such as `with_symbols`: they can
change without breaking users of the crate. `lib.rs` has
`#![warn(missing_docs)]`, and its documentation has examples that `cargo
test` runs (doc tests).

### 4.3 Level 3: Components

```mermaid
%%{init: {'theme':'base','themeVariables':{'background':'#1e1e1e','primaryColor':'#2b2b2b','primaryTextColor':'#e6e6e6','primaryBorderColor':'#6e6e6e','lineColor':'#bdbdbd','secondaryColor':'#2b2b2b','tertiaryColor':'#232323','clusterBkg':'#232323','clusterBorder':'#5a5a5a','edgeLabelBackground':'#1e1e1e','fontFamily':'ui-sans-serif, system-ui, -apple-system, sans-serif','fontSize':'14px'}}}%%
flowchart TB
    term["<b>Terminal</b><br/><i>[External]</i>"]

    subgraph bin["kleene-re package [Containers: kleene_re library + kleene-re binary]"]
        direction TB
        cli["<b>CLI</b><br/><i>[Component: main.rs, the binary]</i><br/><br/>uses only the public API (lib.rs):<br/>clap arguments, alphabet check,<br/>read–match loop, filter, exit rule"]
        facade["<b>Regex</b><br/><i>[Component: regex.rs]</i><br/><br/>Facade: new() compiles,<br/>matches() runs a string"]

        subgraph front["Front end: syntax"]
            direction LR
            tok["<b>Tokens</b><br/><i>[tokens.rs]</i><br/><br/>TokenType, Token"]
            scan["<b>Scanner</b><br/><i>[scanner.rs]</i><br/><br/>Text → tokens,<br/>\ escapes, -E classes"]
            parse["<b>Parser</b><br/><i>[parser.rs]</i><br/><br/>Recursive descent,<br/>tokens → AST"]
        end

        subgraph back["Back end: automata"]
            direction LR
            ast["<b>AST</b><br/><i>[ast.rs]</i><br/><br/>Node, Counter,<br/>Thompson construction"]
            frag["<b>NFAFragment</b><br/><i>[nfa_fragment.rs]</i><br/><br/>Partial automaton,<br/>transition table"]
            nfa["<b>NFA</b><br/><i>[nfa.rs]</i><br/><br/>ε-closure,<br/>to_dfa()"]
            dfa["<b>DFA + Recognizer</b><br/><i>[dfa.rs]</i><br/><br/>Lazy, cached subset states,<br/>runs input characters"]
        end

        lang["<b>Language operations</b><br/><i>[Component: language.rs]</i><br/><br/>shortest_difference(),<br/>shortest_strings()"]
        nat["<b>Natural</b><br/><i>[Component: natural.rs]</i><br/><br/>Arbitrary-size counts"]
        tore["<b>To regex</b><br/><i>[Component: to_regex.rs]</i><br/><br/>State elimination,<br/>simplifying Expr, printing"]
        auto["<b>Automaton</b><br/><i>[Component: automaton.rs]</i><br/><br/>Complete explicit DFA,<br/>live states, finiteness,<br/>minimisation"]
        graph["<b>Graph</b><br/><i>[Component: graph.rs]</i><br/><br/>NFA / DFA as a graph,<br/>DOT and Mermaid output"]
    end

    term -- "argv, stdin" --> cli
    cli -- "stdout" --> term
    cli -- "Regex::new(regex)<br/>regex.matches(line)" --> facade
    cli -. "-t: Parser::tokens()" .-> parse
    facade -- "Scanner::new()" --> scan
    facade -- "parser.expr()" --> parse
    scan -- "produces" --> tok
    parse -- "get_next_token()" --> scan
    parse -- "builds Node tree,<br/>calls to_fragment()" --> ast
    ast -- "creates / combines" --> frag
    frag -- "to_nfa()" --> nfa
    facade -- "nfa.to_dfa()" --> nfa
    nfa -- "creates (closure over NFA)" --> dfa
    facade -- "dfa.recognizer().accepts()" --> dfa
    cli -- "--equiv: shortest_difference(&a, &b)<br/>--examples: shortest_strings(&a, n)" --> lang
    lang -- "Automaton::new(&a)" --> auto
    lang -- "count_strings()" --> nat
    cli -- "--to-regex: to_regex(&language)" --> tore
    tore -- "minimized(), live()" --> auto
    cli -- "--graph: nfa_graph / dfa_graph,<br/>to_dot / to_mermaid" --> graph
    cli -- "language_of(): Automaton::new,<br/>complement(), product(),<br/>minimized()" --> auto
    graph -- "dfa, min-dfa" --> auto
    graph -. "nfa: Parser::fragment()" .-> parse
    auto -- "next_state(), is_accepting()" --> dfa

    classDef comp fill:#2b2b2b,stroke:#d0d0d0,stroke-width:1.5px,color:#f0f0f0
    classDef external fill:#242424,stroke:#6e6e6e,stroke-dasharray:4 3,color:#bdbdbd
    class cli,facade,tok,scan,parse,ast,frag,nfa,dfa,lang,auto,graph,nat,tore comp
    class term external
```

| Component | Responsibility | Knows about |
| --- | --- | --- |
| CLI (`main.rs`) | Parse arguments, build the combined language for `--and`/`--minus`/`--not` (`language_of`), reject regexes outside the alphabet (non-ASCII without `-U`), prompt and read lines, print the verdict (or, with `--filter`, the matching lines), stop at end of input (or, in a terminal, after two empty lines); for `--equiv`, print the comparison; set the exit status | `Regex`, `language`, and `Scanner` + `Parser` for `-t` |
| `Regex` | The only entry point for compiling and matching; hides the pipeline | `Scanner`, `Parser`, `DFA` |
| `Scanner` | Turn characters into tokens; a backslash makes the next character a literal. In the extended syntax, read a whole class or count as one token | `Token`, `CharSet` |
| `charset`, `options` | `Alphabet` (ASCII or Unicode); `CharSet`, a set of characters as sorted ranges, with the set operations, display order and how to write it as a class; `groups`, the partition into characters that behave the same; `Options` (syntax, searching, alphabet) | — |
| `Parser` | Check the syntax against the grammar (section 6), build the AST, start the NFA construction | `Scanner`, `Node`, `Counter`, `NFA` |
| AST (`Node`, `Counter`) | Represent the expression as a tree; write out `+`, `?` and `{n,m}` (`repeat`); turn each node into an NFA fragment (Thompson construction) | `NFAFragment`, `CharSet` |
| `NFAFragment` | Mutable automaton under construction: start state, accept states, transition table | `NFA` |
| `NFA` | Immutable ε-NFA; ε-closure; build the DFA | `DFA` |
| `DFA`, `Recognizer` | Deterministic automaton whose states are *sets* of NFA states, built on demand and cached; feed the input through it | — |
| `language` | Questions about languages, answered on their complete DFAs: `shortest_difference` (equivalence), `shortest_strings` (examples, emptiness), `count_strings` / `count_all_strings` (counting); the display order of characters | `Automaton`, `Natural` |
| `to_regex` | A regex for a language: state elimination on the minimal DFA with simplifying expression constructors, printing with minimal parentheses and escapes, in the classic or the extended syntax; refuses empty languages, "other" characters (classic syntax only), and results over a million characters or nested too deeply | `Automaton`, `Parser` (nesting limit), `CharSet` |
| `Natural` | Natural numbers of any size (base-10⁹ limbs) with the two operations counting needs: `add_scaled` and printing | — |
| `graph` | Turn the NFA (from the parser's fragment) or the DFA (from `Automaton`) into a drawable `Graph`, and print it as Graphviz DOT or Mermaid | `Parser`, `NFAFragment`, `Automaton` |
| `Automaton` | A complete DFA over the whole alphabet as an explicit table (a column per group of characters that behave the same: for a classic regex, per character plus one for all other characters), numbered 0..; live states, finiteness, "accepts in exactly k steps"; the minimal DFA (Hopcroft); complement and product (intersection, difference) | `Regex`, `DFA` |

### 4.4 Level 4: Code

```mermaid
%%{init: {'theme':'base','themeVariables':{'background':'#1e1e1e','primaryColor':'#2b2b2b','primaryTextColor':'#e6e6e6','primaryBorderColor':'#9a9a9a','lineColor':'#bdbdbd','secondaryColor':'#2b2b2b','tertiaryColor':'#232323','fontFamily':'ui-sans-serif, system-ui, -apple-system, sans-serif','fontSize':'13px'}}}%%
classDiagram
    direction LR

    class Config {
        -regex: String
        -print_tokens: bool
    }

    class Regex {
        -dfa: DFA
        +new(regex: &str) Result~Regex~
        +matches(string: &str) Result~bool~
    }

    class TokenType {
        <<enumeration>>
        Star
        RightParen
        LeftParen
        Char
        Union
        NoOp
        Invalid
        EOF
        Dot
        Class(CharSet)
        Plus
        Question
        Repeat(min, max)
    }

    class Token {
        +type_: TokenType
        +value: char
    }

    class Scanner {
        -regex: String
        -text: String
        -position: usize
        -token_position: usize
        -syntax: Syntax
        -error: Option~(usize, String)~
        +with_syntax(regex, syntax) Scanner
        +get_next_token() Token
        +token_position() usize
        +text() str
        +error() Option
    }

    class Parser {
        -scanner: Scanner
        -current_token: Token
        -current_position: usize
        -open_parens: Vec~usize~
        +MAX_DEPTH: usize = 200
        +new(scanner: Scanner) Parser
        +expr() Result~NFA~
        +fragment() Result~NFAFragment~
        -subexpr() Result~Node~
        -seq() Result~Node~
        -subseq() Result~Node~
        -star() Result~Node~
        -factor() Result~Node~
        +eat(t: TokenType) Result
        +advance()
        +tokens() Vec~Token~
    }

    class Node {
        <<enumeration>>
        Empty
        Character(character: char)
        Class(CharSet)
        Union(Vec~Node~)
        Concat(Vec~Node~)
        Star(operand)
        +repeat(min, max) Result~Node~
        +size() usize
        +to_fragment(counter) NFAFragment
    }

    class Counter {
        -state_count: i32
        +new_state() i32
    }

    class NFAFragment {
        +start_state: i32
        +accept_states: HashSet~i32~
        -transitions: HashMap
        +create_transition(from, character, to)
        +union_all(alternatives, start) NFAFragment
        +concat(other) NFAFragment
        +star(start) NFAFragment
        +edges() Vec
        -absorb(other) HashSet~i32~
        -connect_accepts_to(target)
        +to_nfa() NFA
    }

    class NFA {
        -start_state: i32
        -accept_states: HashSet~i32~
        -transitions: Box~dyn Fn~
        -find_transitions(state, character) Result
        -transform_transitions(set) HashSet~i32~
        +to_dfa() DFA
    }

    class DFA {
        +accept_states: HashSet~i32~
        +transitions: Box~dyn Fn~
        -cache: RefCell~Cache~
        +recognizer() Recognizer
        +get_transition(state, character) HashSet~i32~
        -state_id(set) StateId
        -next_state(state, character) StateId
        -is_accepting(state) bool
        -is_dead(state) bool
    }

    class Cache {
        -ids: HashMap
        -states: Vec~HashSet~
        -accepting: Vec~bool~
        -dead: Vec~bool~
        -next: HashMap
    }

    class Difference {
        +string: String
        +accepted_by_first: bool
    }

    class language {
        <<module>>
        +display_key(character) u16
        +shortest_difference(first, second) Option~Difference~
        +shortest_strings(automaton, limit) Vec~String~
        -path_to(pair, reached_from) String
        -list_strings_of_length(automaton, characters, accepts_in, length, limit, found)
        +count_strings(automaton, length) Natural
        +count_all_strings(automaton) Option~Natural~
        -column_weights(automaton) Vec~u32~
        -count_one_more(automaton, weights, counts) Vec~Natural~
    }

    class to_regex {
        <<module>>
        +to_regex(automaton) Result~String~
        +MAX_LENGTH: usize
        -union(r, s) Expr
        -concat(r, s) Expr
        -star(r) Expr
        -print(expr, level) String
        -nesting(text) usize
    }

    class Expr {
        <<enumeration>>
        Nothing
        Empty
        Char(u8)
        Union(Rc~Vec~Expr~~)
        Concat(Rc~Vec~Expr~~)
        Star(Rc~Expr~)
    }

    class Natural {
        -limbs: Vec~u32~
        +zero() Natural
        +is_zero() bool
        +add_scaled(other, factor)
        +from(u64) Natural
        +fmt() String
    }

    class Combine {
        <<enumeration>>
        And
        Minus
    }

    class Matcher {
        <<trait>>
        +matches(string) Result~bool~
    }

    class Graph {
        +states: usize
        +accepting: Vec~bool~
        +edges: Vec
    }

    class graph {
        <<module>>
        +nfa_graph(regex) Result~Graph~
        +dfa_graph(automaton) Graph
        +to_dot(graph, name) String
        +to_mermaid(graph) String
        -grouped(edges) Vec
        -label(symbols) String
    }

    class Automaton {
        -alphabet: Alphabet
        -columns: Vec~CharSet~
        -other: bool
        -transitions: Vec~Vec~usize~~
        -accepting: Vec~bool~
        +new(regex) Automaton
        +len() usize
        +live() Vec~bool~
        +is_infinite() bool
        +accept_in_one_more_step(previous) Vec~bool~
        +minimized() Automaton
        +dead_states() usize
        -column_of(character) Option~usize~
        +accepts(input: &str) bool
        -with_columns(columns, other) Automaton
        -common_columns(other) Vec~CharSet~
        +complement() Automaton
        +product(other, combine) Automaton
    }

    class Recognizer {
        -dfa: &DFA
        -current_state: StateId
        -make_transition(character: char)
        -is_accept_state() bool
        +accepts(input: &str) bool
    }

    Config ..> Regex : main() uses
    Regex *-- DFA : owns
    Regex ..> Scanner : creates
    Regex ..> Parser : creates
    Parser *-- Scanner : owns
    Parser *-- Token : current
    Token --> TokenType
    Scanner ..> Token : produces
    Parser ..> Node : builds
    Parser ..> Counter : creates
    Node ..> NFAFragment : to_fragment()
    Node ..> Counter : new_state()
    NFAFragment ..> NFA : to_nfa()
    NFA ..> DFA : to_dfa()
    DFA *-- Cache : owns
    DFA ..> Recognizer : recognizer()
    Recognizer o-- DFA : borrows
    Automaton ..> Combine : product()
    Regex ..|> Matcher
    Automaton ..|> Matcher
    language ..> Difference : returns
    language ..> Automaton : explores
    language ..> Natural : counts
    to_regex ..> Automaton : minimized()
    to_regex ..> Expr : builds
    graph ..> Graph : builds
    graph ..> Automaton : dfa_graph
    graph ..> Parser : nfa_graph
    Automaton ..> DFA : explores
```

The function-typed fields have these exact signatures:

| Field | Type | Meaning |
| --- | --- | --- |
| `NFAFragment.transitions`, `NFA.transitions` | `HashMap<i32, Vec<(Label, i32)>>` | state → its transitions; a `Label` is `Epsilon`, one `Char` or a `Set` (`CharSet`), so a `.` over Unicode is one edge, not a million. The NFA takes over the fragment's table as it is |
| `DFA.transitions` | `Box<dyn Fn(HashSet<i32>, char) -> HashSet<i32> + Send>` | Closure that owns the `NFA`; computes the next DFA state on demand |
| `DFA.cache` | `RefCell<Cache>` | DFA states numbered as they are discovered (`StateId = usize`), each kept once as a sorted `Arc<[i32]>` shared by the index and the list, and the transitions computed so far; emptied when full (section 8.2) |

Ownership moves along the pipeline: `to_nfa(self)` moves the fragment's table
into the NFA closure, and `to_dfa(self)` moves the whole NFA into the DFA
closure. After compilation `Regex` owns one `DFA`, which (through its
closure) owns the `NFA`, which owns the transition table. Nothing is
reference-counted or shared.

## 5. Runtime flow

### 5.1 Program run

```mermaid
%%{init: {'theme':'base','themeVariables':{'background':'#1e1e1e','primaryColor':'#2b2b2b','primaryTextColor':'#e6e6e6','primaryBorderColor':'#6e6e6e','lineColor':'#bdbdbd','actorBkg':'#2b2b2b','actorBorder':'#6e6e6e','actorTextColor':'#e6e6e6','actorLineColor':'#8a8a8a','signalColor':'#d0d0d0','signalTextColor':'#e6e6e6','labelBoxBkgColor':'#2b2b2b','labelBoxBorderColor':'#8a8a8a','labelTextColor':'#e6e6e6','loopTextColor':'#e6e6e6','noteBkgColor':'#333333','noteTextColor':'#e6e6e6','noteBorderColor':'#6e6e6e','activationBkgColor':'#3a3a3a','activationBorderColor':'#9a9a9a','sequenceNumberColor':'#1e1e1e','fontFamily':'ui-sans-serif, system-ui, -apple-system, sans-serif'}}}%%
sequenceDiagram
    actor User
    participant CLI as main.rs
    participant Regex
    participant Recognizer

    User->>CLI: kleene-re "a(b|c)*" [-t]
    CLI->>CLI: get_args() (clap)

    alt regex is not ASCII
        CLI-->>User: stderr: "Regular expression must contain valid ASCII characters only.", exit 2
    else -t / --print_tokens
        CLI->>CLI: Scanner + Parser::tokens()
        CLI-->>User: Token(Char, a) ... (one per line), exit
    else normal run
        CLI->>Regex: Regex::new(regex)
        alt syntax error
            Regex-->>CLI: Err("Parsing error at position ...")
            CLI-->>User: stderr: error, exit 2
        else compiled
            Regex-->>CLI: Ok(regex)
            CLI->>CLI: interactive = stdin is a terminal
            opt interactive
                CLI-->>User: "Regex read successfully"
            end
            loop test_strings(): until end of input (or two empty lines if interactive)
                opt interactive
                    CLI-->>User: prompt + current regex
                end
                User->>CLI: line (\n, \r\n stripped)
                opt end of input (0 bytes read), or interactive and second empty line in a row
                    CLI-->>User: exit
                end
                CLI->>Regex: matches(line)
                Regex->>Recognizer: dfa.recognizer()
                Regex->>Recognizer: accepts(bytes)
                Recognizer-->>Regex: bool
                Regex-->>CLI: Ok(bool)
                CLI-->>User: ACCEPT / REJECT
            end
        end
    end
```

The loop is the function `test_strings`, which takes the input, the output
and the `interactive` flag as parameters, so unit tests can run it on a
string in either mode. The start-up line and the prompts are written only
when `interactive`, so piped output is exactly one `ACCEPT` or `REJECT` per
input line.

Only when stdin is a terminal (`IsTerminal`) do two consecutive empty lines
end the program. The first empty line *is* matched (an empty string is a
valid test input, e.g. for `a*`); only the second consecutive one exits.
Piped input is always read to the end, so blank lines in a file of test
strings are tested as empty strings instead of silently cutting the file
short. End of input
(Ctrl-D in a terminal, or the end of piped input) is told apart from an empty
line by `read_line` returning 0 bytes instead of 1 (`"\n"`), and exits at
once without testing anything, so piped input gets exactly one answer per
line.

The diagram leaves out the other modes, which each print their answer and
exit before the loop. `--filter` replaces the loop with `filter_lines`,
which reads lines the same way (the shared helper `read_line` strips
`\n` or `\r\n` and turns invalid UTF-8 into U+FFFD) but writes each line
that is in the language exactly as it was read, through a `BufWriter`,
since a filter may print most of a large file. There are no prompts and no
two-empty-lines rule, even in a terminal; non-ASCII lines are left out
without a warning, as they are in no language. The exit status is 0 if
some line was printed and 1 if none was, as in `grep`. On 2 million random
lines over {a, b}, `(a|b)*abb -x` takes 0.36 s in a release build and
prints exactly what `/usr/bin/grep -xE` prints.

### 5.2 Compilation (`Regex::new`)

```mermaid
%%{init: {'theme':'base','themeVariables':{'background':'#1e1e1e','primaryColor':'#2b2b2b','primaryTextColor':'#e6e6e6','primaryBorderColor':'#6e6e6e','lineColor':'#bdbdbd','actorBkg':'#2b2b2b','actorBorder':'#6e6e6e','actorTextColor':'#e6e6e6','actorLineColor':'#8a8a8a','signalColor':'#d0d0d0','signalTextColor':'#e6e6e6','labelBoxBkgColor':'#2b2b2b','labelBoxBorderColor':'#8a8a8a','labelTextColor':'#e6e6e6','loopTextColor':'#e6e6e6','noteBkgColor':'#333333','noteTextColor':'#e6e6e6','noteBorderColor':'#6e6e6e','activationBkgColor':'#3a3a3a','activationBorderColor':'#9a9a9a','fontFamily':'ui-sans-serif, system-ui, -apple-system, sans-serif'}}}%%
sequenceDiagram
    participant Regex
    participant Scanner
    participant Parser
    participant AST as Node (AST)
    participant Frag as NFAFragment
    participant NFA
    participant DFA

    Regex->>Scanner: new(regex) — stores the text reversed
    Regex->>Parser: new(scanner)
    Parser->>Scanner: get_next_token() (look-ahead)
    Regex->>Parser: expr()
    loop recursive descent
        Parser->>Scanner: get_next_token()
        Scanner-->>Parser: Token
        Parser->>AST: Node::character / concat / union / star
    end
    Parser->>Parser: eat(EOF)
    Parser->>AST: to_fragment(&mut Counter)
    loop post-order over the tree
        AST->>Frag: new / union / concat / star (consume operands)
    end
    AST-->>Parser: NFAFragment
    Parser->>Frag: to_nfa()
    Frag-->>Parser: NFA (owns transition table)
    Parser-->>Regex: Ok(NFA)
    Regex->>NFA: to_dfa()
    NFA->>NFA: ε-closure of start state
    NFA-->>Regex: DFA (owns NFA in a closure)
    Note over Regex,DFA: Only the start state is in the DFA cache:<br/>everything else is built lazily during matching
```

### 5.3 Matching (`Regex::matches`)

```mermaid
%%{init: {'theme':'base','themeVariables':{'background':'#1e1e1e','primaryColor':'#2b2b2b','primaryTextColor':'#e6e6e6','primaryBorderColor':'#6e6e6e','lineColor':'#bdbdbd','actorBkg':'#2b2b2b','actorBorder':'#6e6e6e','actorTextColor':'#e6e6e6','actorLineColor':'#8a8a8a','signalColor':'#d0d0d0','signalTextColor':'#e6e6e6','labelBoxBkgColor':'#2b2b2b','labelBoxBorderColor':'#8a8a8a','labelTextColor':'#e6e6e6','loopTextColor':'#e6e6e6','noteBkgColor':'#333333','noteTextColor':'#e6e6e6','noteBorderColor':'#6e6e6e','activationBkgColor':'#3a3a3a','activationBorderColor':'#9a9a9a','fontFamily':'ui-sans-serif, system-ui, -apple-system, sans-serif'}}}%%
sequenceDiagram
    participant Regex
    participant Rec as Recognizer
    participant DFA
    participant NFA

    alt input has characters outside the alphabet (non-ASCII without -U)
        Regex-->>Regex: Err("Input string was not ascii")
    else in the alphabet
        Regex->>Rec: dfa.recognizer() — current = start state id
        Regex->>Rec: accepts(input)
        loop for each character c
            Rec->>DFA: next_state(current, c)
            alt (current, c) in cache
                DFA-->>Rec: cached next state id
            else first time
                DFA->>NFA: find_transitions(s, Some(c)) for every s in current
                NFA-->>DFA: union of target sets
                DFA->>NFA: transform_transitions(union) — ε-closure
                NFA-->>DFA: next set
                DFA->>DFA: state_id(set): reuse or number a new state, store (current, c)
                DFA-->>Rec: next state id
            end
            opt next state is dead (empty set)
                Rec-->>Regex: false, rest of the input is skipped
            end
        end
        Rec->>DFA: is_accepting(current)
        Rec-->>Regex: true / false
    end
```

## 6. Syntax: scanner and parser

### 6.1 Tokens (`tokens.rs`, `scanner.rs`)

| Character | Token | Note |
| --- | --- | --- |
| `\|` | `Union` | |
| `*` | `Star` | |
| `(` | `LeftParen` | |
| `)` | `RightParen` | |
| `\x` | `Char(x)` | Backslash makes the next character literal (`\*`, `\(`, `\\` …) |
| `\` at the very end | `Invalid` | No character left to escape; no grammar rule accepts this token, so the regex fails with the normal parse error |
| `.` `+` `?` | `Dot`, `Plus`, `Question` | Only with `-E` (section 6.5); otherwise `Char` |
| `[` … `]` | `Class(set)` | Only with `-E`: the whole class is one token, holding its characters as a `CharSet` |
| `{n,m}` | `Repeat { min, max }` | Only with `-E`: the whole count is one token |
| anything else | `Char` | Including spaces; the value is a `char`, so with `-U` any Unicode character |
| end of input | `EOF` | Value `0xff`; not printed by `-t` |
| — | `NoOp` | Only the parser's initial placeholder before the first `advance()` |

* The scanner stores the regex **reversed** and pops characters from the end
  of the `String`, which is O(1) and avoids keeping an index.
* There is no separate concatenation token: concatenation is implicit and is
  recognised by the parser from the look-ahead token.
* The argument is used exactly as given, so spaces at the start or end of
  the regex are ordinary characters (`' a'` accepts ` a`).

### 6.2 Grammar (`parser.rs`)

The parser is a hand-written recursive-descent (LL(1)) parser with one token
of look-ahead (`current_token`). Each non-terminal is one method; repetition
in the grammar (`*`, `+`) is a `while` loop, so only parentheses make the
parser recurse:

```
<expr>    ->  <subexpr> EOF
<subexpr> ->  <seq> ( '|' <seq> )*
<seq>     ->  <subseq> | ''
<subseq>  ->  <star>+
<star>    ->  <factor> '*'*
<factor>  ->  '(' <subexpr> ')' | CHAR
```

* Precedence, from loosest to tightest: union `|`, concatenation, star `*`,
  grouping `( )`. This falls out of the nesting of the productions.
* Union and concatenation collect all their operands into one **flat
  node**: `a|b|c` → `Union([a, b, c])`, `abc` → `Concat([a, b, c])`. A
  single operand is returned as it is, so `a` is just `Character(a)`.
  The tree is therefore only as deep as the nesting of parentheses, however
  long the regex is.
* Parentheses may nest at most **200 levels** (`Parser::MAX_DEPTH`); one more
  gives `Regular expression is nested too deeply (maximum 200 levels of
  parentheses).` Parsing, building the NFA and dropping the AST all recurse
  once per level. At 200 levels the worst shapes (`((…(a)*…)*)*`, nested
  unions and concatenations) still fit a 1 MB stack in a debug build, which
  is the smallest main-thread stack among common platforms (Windows); the
  limit of 300 levels did not. macOS and Linux give the main thread 8 MB.
* `<star>` accepts any number of `*` after a factor. Since `(x*)* = x*`, a run
  of stars becomes a single `Star` node, so `a***` builds the same NFA as `a*`.
  A `*` with nothing before it (`*a`, `(*)`, `a|*`) is still a syntax error.
* `eat(expected)` consumes the current token or fails with an error that
  names the cause and the position (1-based, from `Scanner::token_position`),
  followed by an excerpt of the regex with a `^` under that position (at
  most about 60 characters, cut with `...`):

  ```
  Parsing error at position 3: '*' has nothing to repeat
    a|*b
      ^
  ```

  The parser can only get stuck at a token that ends a sequence, so there
  are four causes: `'*' has nothing to repeat`, `')' has no matching '('`,
  `'(' is never closed` (pointing at the innermost unclosed `(`, whose
  positions the parser keeps in `open_parens`), and a `\` at the end with
  nothing to escape.
  Unbalanced parentheses, a lone `*`, a stray `)` and trailing garbage all
  end up here.

```mermaid
%%{init: {'theme':'base','themeVariables':{'background':'#1e1e1e','primaryColor':'#2b2b2b','primaryTextColor':'#e6e6e6','primaryBorderColor':'#6e6e6e','lineColor':'#bdbdbd','secondaryColor':'#2b2b2b','tertiaryColor':'#232323','edgeLabelBackground':'#1e1e1e','fontFamily':'ui-sans-serif, system-ui, -apple-system, sans-serif','fontSize':'14px'}}}%%
flowchart TB
    expr["expr()"] --> subexpr["subexpr()"]
    subexpr -- "loop while '|'" --> seq["seq()"]
    seq -- "look-ahead '(' or CHAR" --> subseq["subseq()"]
    seq -- "otherwise" --> eps["ε<br/>Node::Empty"]
    subseq -- "loop while '(' or CHAR" --> star["star()"]
    star --> factor["factor()"]
    factor -- "'(' (depth + 1, at most 200)" --> subexpr

    classDef fn fill:#2b2b2b,stroke:#d0d0d0,color:#f0f0f0
    classDef leaf fill:#242424,stroke:#6e6e6e,stroke-dasharray:4 3,color:#bdbdbd
    class expr,subexpr,seq,subseq,star,factor fn
    class eps leaf
```

### 6.3 AST (`ast.rs`)

```rust
pub enum Node {
    Empty,                         // ε, the empty string
    Character { character: u8 },
    Union(Vec<Node>),              // two or more alternatives
    Concat(Vec<Node>),             // two or more items
    Star   { operand: Box<Node> },
}
```

AST of `a(b|c)*`:

```mermaid
%%{init: {'theme':'base','themeVariables':{'background':'#1e1e1e','primaryColor':'#2b2b2b','primaryTextColor':'#e6e6e6','primaryBorderColor':'#6e6e6e','lineColor':'#bdbdbd','edgeLabelBackground':'#1e1e1e','fontFamily':'ui-sans-serif, system-ui, -apple-system, sans-serif','fontSize':'14px'}}}%%
flowchart TB
    c1["Concat"] --> a["Character 'a'"]
    c1 --> s["Star"]
    s --> u["Union"]
    u --> b["Character 'b'"]
    u --> c["Character 'c'"]

    classDef op fill:#2b2b2b,stroke:#d0d0d0,color:#f0f0f0
    classDef lit fill:#3a3a3a,stroke:#9a9a9a,color:#f0f0f0
    class c1,s,u op
    class a,b,c lit
```

### 6.4 The empty string (ε)

The grammar allows an empty `<seq>`, and `seq()` then returns
`Node::Empty`. Its NFA fragment is a single state that is both the start and
an accept state, with no transitions (section 7), so it accepts exactly the
empty string. ε can be written in several ways:

| Regex | Language |
| --- | --- |
| `()` | `{""}` |
| `()*` | `{""}` (star of ε is ε) |
| `a\|` or `\|a` | `{"a", ""}` |
| `(Hello)( world\|)!` | `{"Hello!", "Hello world!"}` |
| `""` (empty regex) | `{""}` |

No character is reserved for ε, so every character, NUL included, is an
ordinary one.

### 6.5 Extended syntax (`-E`)

With `-E` the scanner is created with `Syntax::Extended` and recognises
seven more characters. Everything after the scanner works on the same
three operators as before, so the extended syntax adds no new kind of
automaton:

* **Classes are one token.** `.`, `[abc]`, `[a-z]` and `[^ab]` become a
  `Class` token holding a `CharSet`, the characters as sorted ranges
  (`charset.rs`); `.` and `[^…]` are taken over the whole alphabet (128
  characters, or all of Unicode with `-U`), like `--not`. The AST gets a
  `Node::Class(set)`, whose NFA fragment is the same two states as a single
  character, with one transition labelled with the whole set.
* **Repetition is written out** (`Node::repeat`) as the parser meets it,
  one operator after another, left to right:

  | Written | Becomes |
  | --- | --- |
  | `x+` | `x x*` |
  | `x?` | `x \| ε` |
  | `x{n}` | n copies of `x` |
  | `x{n,m}` | n copies of `x`, then m − n copies of `(x \| ε)` |
  | `x{n,}` | n copies of `x`, then `x*` |

  The copies are items of one flat `Concat`, so the tree gets no deeper
  however large the count (nesting `(x(x(x)?)?)?` instead would have run
  into the 200-level limit). `x` is cloned (`Node` derives `Clone`).
* **Size limit.** Before cloning, `repeat` multiplies `x.size()` (its
  characters, classes and ε) by the number of copies and refuses results
  over `MAX_SIZE` = 10,000 positions; the scanner limits each count to
  1000. Without these, `(a{1000}){1000}` would build a million-position
  NFA; at the original limit of 100,000 positions, `(.{100}){1000}` took
  44 s and 2.5 GB for `--stats`.
* **Errors** found by the scanner (an unclosed class, a reversed range, a
  malformed count) return an `Invalid` token and keep the cause and its
  position in `Scanner::error`, so `syntax_error` reports them like any
  other parse error. A postfix operator with nothing before it gives
  `'+' has nothing to repeat` (or `'{2,5}'`, from `Scanner::token_text`).

```mermaid
%%{init: {'theme':'base','themeVariables':{'background':'#1e1e1e','primaryColor':'#2b2b2b','primaryTextColor':'#e6e6e6','primaryBorderColor':'#6e6e6e','lineColor':'#bdbdbd','edgeLabelBackground':'#1e1e1e','fontFamily':'ui-sans-serif, system-ui, -apple-system, sans-serif','fontSize':'14px'}}}%%
flowchart LR
    src["[a-c]+x{2,3}"] -- "Scanner<br/>(Syntax::Extended)" --> toks["Class{a,b,c} Plus<br/>Char x Repeat{2,3}"]
    toks -- "Parser,<br/>Node::repeat" --> ast["Concat[ Class{a,b,c},<br/>Star(Class{a,b,c}),<br/>x, x, Union[x, ε] ]"]
    ast -- "to_fragment" --> nfa["Thompson NFA<br/>(as for (a|b|c)(a|b|c)*xx(x|))"]

    classDef step fill:#2b2b2b,stroke:#d0d0d0,color:#f0f0f0
    class src,toks,ast,nfa step
```

Characters that a class covers but the regex never names on their own
would each get a column of the complete `Automaton` (section 9); instead,
characters that no set of the regex tells apart share the "other" column.
Without that, `(a|b)*a.{12}` took 4 s for `--stats`; with it, 0.13 s.

### 6.6 Searching (`-S`)

`-S` makes every regex on the command line (REGEX, REGEX2, `--and`,
`--minus`) match anywhere inside a string. The parser does it: with
`Parser::searching(true)`, `fragment()` wraps the finished tree as
`Concat[ Star(Class(ALL)), node, Star(Class(ALL)) ]`, i.e. `.*r.*`, before
the Thompson construction. Nothing after the parser knows about searching:

* Matching still uses the lazy DFA, so searching a line costs one table
  lookup per character once the cache is warm. On 2 million random lines,
  `-S abba -x` and `/usr/bin/grep -E abba` print the same lines in about
  the same time (0.36 s and 0.35 s); for `a(b|a)*bbb`, kleene-re took
  0.36 s against grep's 0.57 s.
* The language operations work on the searched language, which is just
  another regular language: `--and`, `--minus` and `--not` combine
  "contains" conditions, `--count`, `--examples`, `--equiv`, `--graph` and
  `--to-regex` answer questions about it.
* `.*` is a class of all characters, which tells no characters apart, so
  the automaton's columns stay those of the regex itself (section 6.5).

There are no match positions: the answer is only whether the string
contains a match.

### 6.7 The alphabet (`-U`)

Every regex, string and language is over an **alphabet** Σ (`Alphabet`):
ASCII, 128 characters, by default, or with `-U` all 1,112,064 Unicode
characters (scalar values: every code point except the surrogates). The
alphabet is part of `Options`, next to the syntax and searching, and the
whole engine works on `char`; only these things depend on it:

| What | ASCII (default) | Unicode (`-U`) |
| --- | --- | --- |
| Regexes and strings | Non-ASCII is an error | Any character; a line that is not valid UTF-8 is refused |
| `.` and `[^…]` | Any of the 128 | Any of the 1,112,064 |
| `--not` | Strings over ASCII | Strings over Unicode |
| `--count` | Weights up to 128 | Weights up to 1,112,064 |
| Listing order | Printable, then control characters | Printable ASCII, other non-control characters, control characters |

Three things make a million-character alphabet affordable:

* **Character sets as ranges.** `CharSet` keeps sorted, disjoint ranges of
  characters, numbered without the surrogate gap so that the size of a set
  is the sum of its range lengths. `.` over Unicode is the single range
  U+0000..U+10FFFF.
* **One NFA edge per set.** A transition is labelled `Char(c)` for a single
  character (no allocation, the common case) or `Set(set)` for a class,
  checked with a binary search; the lazy DFA steps on one character at a
  time and caches `(state, char)`, so it only ever sees the characters the
  input has.
* **Columns per group.** The complete `Automaton` has one column per group
  of characters that behave the same (section 9), so "every character
  except `a`" is one column, not 1,112,063. Listing strings (section 9.2)
  takes the characters of a step one at a time in display order, so `-U
  -E .. -n 100000` lists 100,000 strings without ever walking through all
  of Unicode.

Positions in error messages count characters, not bytes, so the pointer
stands under the right character in `ää|*`.

The change to `char` was measured against the previous version on the same
inputs (release build): filtering 2 million lines 0.36 s before and 0.35 s
after, `--stats` for "the 16th character from the end" 1.31 s and 1.03 s,
and compiling a million-character regex 0.73 s before and 0.57 s after,
once single characters got their own edge label; the first version, with
a character set allocated for every character, took 1.46 s.

While rewriting `is_infinite` for the new columns, a bug showed up: it
followed only the columns of characters the regex mentions, never "other".
A language whose only cycle reads "any other character" was taken to be
finite, so `'()' --not -c all` (every non-empty string) printed 16512
instead of `infinite`. It now follows every column.

## 7. NFA construction (Thompson)

`Parser::expr()` calls `node.to_fragment(&mut Counter)` on the root, which
works post-order over the tree: it recurses into `Star` operands and
parenthesised groups, and loops over the operands of a `Union` or `Concat`. Each call returns an `NFAFragment` with a
start state, a **set** of accept states and the transition table built so far.
States are plain `i32` labels handed out by `Counter::new_state()`, starting
from 2 (the counter starts at 1 and increments before returning).

The three operators are methods on `NFAFragment` (`union_all`, `concat`,
`star`) that **consume** their operands. Nothing is cloned: combining two
fragments moves the smaller transition table into the larger one
(`absorb`), and the new ε-edges are added in place (`connect_accepts_to`).
Because a transition only ever moves into a table at least twice the size
of its own, each transition is moved at most O(log m) times. Accept-state
sets are merged the same way. State labels are globally unique, so table
keys never collide.

| Node | New states | Transitions added | Start | Accept states |
| --- | --- | --- | --- | --- |
| `Empty` | `s` | — | `s` | `{s}` |
| `Character(c)` | `l`, `r` | `l –c→ r` | `l` | `{r}` |
| `Union([A₁ … Aₖ])` | `s` | `s –ε→ Aᵢ.start` for each alternative | `s` | `A₁.accept ∪ … ∪ Aₖ.accept` |
| `Concat([A₁ … Aₖ])` | — | `f –ε→ Aᵢ₊₁.start` for each `f ∈ Aᵢ.accept`, folded left to right | `A₁.start` | `Aₖ.accept` |
| `Star(X)` | `s` | `s –ε→ X.start`, `f –ε→ X.start` for each `f ∈ X.accept` | `s` | `X.accept ∪ {s}` |

```mermaid
%%{init: {'theme':'base','themeVariables':{'background':'#1e1e1e','primaryColor':'#2b2b2b','primaryTextColor':'#e6e6e6','primaryBorderColor':'#9a9a9a','lineColor':'#bdbdbd','clusterBkg':'#232323','clusterBorder':'#5a5a5a','edgeLabelBackground':'#1e1e1e','fontFamily':'ui-sans-serif, system-ui, -apple-system, sans-serif','fontSize':'14px'}}}%%
flowchart LR
    subgraph EM["Empty ε"]
        direction LR
        es(((s)))
    end
    subgraph CH["Character c"]
        direction LR
        cl((l)) -- "c" --> cr(((r)))
    end
    subgraph UN["Union L | R"]
        direction LR
        us((s)) -- "ε" --> ul["L"]
        us -- "ε" --> ur["R"]
    end
    subgraph CO["Concat L R"]
        direction LR
        cL["L"] -- "ε from each<br/>accept of L" --> cR["R"]
    end
    subgraph ST["Star X*"]
        direction LR
        ss(((s))) -- "ε" --> sx["X"]
        sx -- "ε from each accept<br/>back to X.start" --> sx
    end

    classDef state fill:#2b2b2b,stroke:#d0d0d0,color:#f0f0f0
    classDef frag fill:#3a3a3a,stroke:#9a9a9a,color:#f0f0f0
    class es,cl,cr,us,ss state
    class ul,ur,cL,cR,sx frag
```

Double circles are accept states. Compared to textbook Thompson
construction, fragments may have **several** accept states and Union/Star
add only one new state instead of two; no extra ε-edges to a fresh final
state are needed. The new start state of `Star` is itself accepting (zero
repetitions) and is never re-entered by the loop, so `(ab)*` cannot accept
partial repetitions.

### Worked example: `a(b|c)*`

Post-order construction gives `a` = 2→3, `b` = 4→5, `c` = 6→7, union start 8,
star start 9:

```mermaid
%%{init: {'theme':'base','themeVariables':{'background':'#1e1e1e','primaryColor':'#2b2b2b','primaryTextColor':'#e6e6e6','primaryBorderColor':'#9a9a9a','lineColor':'#bdbdbd','edgeLabelBackground':'#1e1e1e','fontFamily':'ui-sans-serif, system-ui, -apple-system, sans-serif','fontSize':'14px'}}}%%
flowchart LR
    start[" "] --> s2((2))
    s2 -- "a" --> s3((3))
    s3 -- "ε" --> s9(((9)))
    s9 -- "ε" --> s8((8))
    s8 -- "ε" --> s4((4))
    s8 -- "ε" --> s6((6))
    s4 -- "b" --> s5(((5)))
    s6 -- "c" --> s7(((7)))
    s5 -- "ε" --> s8
    s7 -- "ε" --> s8

    classDef state fill:#2b2b2b,stroke:#d0d0d0,color:#f0f0f0
    classDef hidden fill:none,stroke:none
    class s2,s3,s4,s5,s6,s7,s8,s9 state
    class start hidden
```

Start state 2, accept states {5, 7, 9}. (The unit tests in `nfa.rs` and
`dfa.rs` assert on these concrete labels for `ab`: start 2, accept 5.)

## 8. DFA and matching

### 8.1 ε-closure (`NFA::transform_transitions`)

A depth-first search over ε-edges (`find_transitions(state, None)`) from a
set of states, with a `Vec` as the work stack. The `visited` set is a
`HashSet<i32>` that starts as the input set and is returned as the result;
`insert` both checks and records a state in O(1), so each state is pushed at
most once. A missing table entry is an `Err`, which is treated as
"no transitions" and skipped.

### 8.2 Subset construction, lazily and cached (`NFA::to_dfa`)

A DFA state is a set of NFA states. `to_dfa` computes only the
start state (`ε-closure({start})`) and returns a `DFA` whose transition
function is a closure:

```
δ_DFA(S, c) = ε-closure( ⋃_{s ∈ S} δ_NFA(s, c) )
```

The DFA is never built in full up front. Instead it is built **on demand
and cached** (the approach RE2 and Rust's `regex` crate use for their lazy
DFAs). `DFA` keeps a `Cache` behind a `RefCell`, so matching can fill it
through `&self`:

* Each distinct set of NFA states gets a number (`StateId`) the first time
  it is reached. The set is stored once, as a sorted slice (`Arc<[i32]>`)
  that serves both as the key of the index and as the entry in the list of
  states. The start state is always number 0.
* For each state the cache also stores whether it accepts (contains an NFA
  accept state, `accept_states ∩ set ≠ ∅`) and whether it is dead (the
  empty set), so neither needs a set operation during matching.
* `next_state(id, c)` looks up `(id, c)`. On a miss it runs the closure
  above once, numbers the resulting set and stores the transition. After
  that the same step is a single hash lookup, for this and every later
  input string.
* There is still no up-front cost and no exponential blow-up: only states
  the input actually reaches are ever built.
* **The cache has a limit** (`Options::cache_limit`, `--cache-limit`,
  default 100,000 states, and 64 times as many transitions). While
  matching, `Recognizer` steps with `DFA::step`: when the next state is new
  and the cache is full, the cache is **emptied** and filled again,
  starting with the start state (number 0 again) and the state just
  reached. Answers never change, since every state can be computed again,
  but memory stays bounded in a long-running program however much input
  goes through one `Regex`. The ids from before the clear are no longer
  valid, which only matters to whoever holds one: a recognizer holds just
  its current state, which it gets back from `step`. `Automaton::new`
  explores the whole DFA and keeps the ids it gets, so it uses
  `next_state`, which never empties the cache (the complete automaton has
  its own table anyway).

  Emptying is the approach RE2 takes. Its cost shows when the input keeps
  reaching more states than the limit: then most steps are cache misses,
  about 3 µs each in a release build. Matching a 2-million-character string
  of a's and b's against "the n-th character from the end is `a`":

  | n (DFA states) | Limit | Time | Memory |
  | --- | --- | --- | --- |
  | 16 (65,536) | none (before the limit) | 0.74 s | 82 MB |
  | 16 (65,536) | 100,000 (default) | 0.54 s | 38 MB |
  | 16 (65,536) | 10,000 | 6.9 s | 24 MB |
  | 18 (262,144) | none (before the limit) | 3.18 s | 311 MB |
  | 18 (262,144) | 1,000,000 | 2.34 s | 142 MB |
  | 18 (262,144) | 100,000 (default) | 7.1 s | 93 MB |

  The default is large enough that every automaton that fitted in memory
  comfortably before is not affected; storing each set once (instead of a
  `HashSet` plus a `BTreeSet` key, as before) halved the memory per state
  at the same time, which is why n = 16 is faster and smaller than before
  the limit existed. A first default of 10,000 states made n = 16 thirteen
  times slower, so it was raised.
* The empty set is the dead state: once reached it stays empty, so
  `Recognizer::accepts` returns `false` right away without reading the rest
  of the input.

Reachable DFA states for the example `a(b|c)*`:

```mermaid
%%{init: {'theme':'base','themeVariables':{'background':'#1e1e1e','primaryColor':'#2b2b2b','primaryTextColor':'#e6e6e6','primaryBorderColor':'#9a9a9a','lineColor':'#bdbdbd','edgeLabelBackground':'#1e1e1e','fontFamily':'ui-sans-serif, system-ui, -apple-system, sans-serif','fontSize':'14px'}}}%%
stateDiagram-v2
    direction LR
    S0: {2}
    S1: {3,9,8,4,6} accept
    S2: {5,8,4,6} accept
    S3: {7,8,4,6} accept
    D: ∅ dead

    [*] --> S0
    S0 --> S1: a
    S0 --> D: other
    S1 --> S2: b
    S1 --> S3: c
    S2 --> S2: b
    S2 --> S3: c
    S3 --> S2: b
    S3 --> S3: c
    S1 --> D: other
    S2 --> D: other
    S3 --> D: other
    D --> D: any
```

### 8.3 Recognizer (`dfa.rs`)

`DFA::recognizer()` creates a fresh `Recognizer` borrowing the DFA, with
`current_state` set to the start state id. `accepts(&str)` makes one cached
transition per character (the cache is keyed by `(state, char)`), stops early in the dead state and checks whether the
final state accepts. A new recognizer is created for every input string, so
matches are independent. `matches` takes `&self`: the only thing that
changes between strings is the DFA cache, and it only ever grows with
states and transitions that are correct for every input.

## 9. Language operations (`language.rs`, `automaton.rs`)

The automata are not only used for matching: a DFA describes a language
exactly, so languages can be compared, listed, drawn, minimised and
combined. All of these work on an **`Automaton`** (`automaton.rs`): a
complete DFA, explored completely and stored as a table, states numbered
0.. breadth-first with 0 the start.

* **Columns.** A regex mentions only a few characters; every other
  character behaves the same, leading to the dead state. So the table has
  one column per **group of characters that behave the same**, not one per
  character. The groups (`charset::groups`, computed in `Regex::with_options`)
  split the alphabet by every character set of the regex (single
  characters, classes, dots): two characters are in the same group if
  every set contains both or neither. For a classic regex that is one group
  per character it mentions, sorted, plus one **"other"** group for all
  remaining characters, which comes last. With `-E`, a class such as
  `[a-z]` is one group, and `.` splits nothing: `a.*` has 2 columns, `a`
  and everything else. The "other" group is the one containing NUL, or a
  larger one; in the classic syntax that is exactly the characters the
  regex does not mention (NUL cannot be typed in an argument).
  That keeps the table small (σ + 1 columns, whether the alphabet has 128
  characters or 1,112,064) while the automaton is still complete over **the
  whole alphabet**, which the complement needs (section 9.5).
  `Automaton::new` fills each column by asking the lazy DFA about its first
  character; `column_of` finds a character's column by binary search over
  the groups' ranges. Operations on two automata (product, equivalence)
  first refine both to their common groups (`common_columns`: every
  non-empty intersection of a group of one with a group of the other).
* **Dead states.** Because the automaton is complete over the alphabet, almost
  every regex's DFA has a dead state, reached with a character the regex
  never uses. State counts include it (`--stats` marks it); drawings leave
  it out.
* **Display order.** When strings are tried or listed, characters go in
  *display order* (`display_key`): printable ASCII (space to `~`), then the
  other characters that are not control characters (with `-U`), then the
  control characters. In plain code point order, every list of a complement
  would start with a NUL character.

### 9.1 Equivalence (`--equiv`)

`shortest_difference(first, second)` returns `None` if the two regexes
describe the same language, and otherwise a `Difference`: the shortest
string that only one of them accepts, and which one.

It explores the **product automaton** breadth-first. A product state is a
pair (state of the first DFA, state of the second); reading a character moves
both. The languages differ exactly when some reachable pair has one accepting
and one non-accepting state, and the string that leads there is a
counterexample. Breadth-first order makes the first one found the shortest;
trying the characters in display order makes it the first in that order
among strings of that length, so the answer is always the same.

```mermaid
%%{init: {'theme':'base','themeVariables':{'background':'#1e1e1e','primaryColor':'#2b2b2b','primaryTextColor':'#e6e6e6','primaryBorderColor':'#6e6e6e','lineColor':'#bdbdbd','secondaryColor':'#2b2b2b','tertiaryColor':'#232323','clusterBkg':'#232323','clusterBorder':'#5a5a5a','edgeLabelBackground':'#1e1e1e','fontFamily':'ui-sans-serif, system-ui, -apple-system, sans-serif','fontSize':'14px'}}}%%
flowchart TB
    start["queue = [(start₁, start₂)]"] --> pop{"queue empty?"}
    pop -- "yes" --> eq["EQUIVALENT<br/>(None)"]
    pop -- "no" --> take["take the next pair (p, q)"]
    take --> diff{"accepting(p) ≠ accepting(q)?"}
    diff -- "yes" --> found["NOT EQUIVALENT<br/>string = path to (p, q)"]
    diff -- "no" --> step["for each symbol c:<br/>(p', q') = (next(p, c), next(q, c))"]
    step --> seen{"(p', q') seen before?"}
    seen -- "no" --> push["remember how it was reached,<br/>add to queue"]
    seen -- "yes" --> pop
    push --> pop

    classDef box fill:#2b2b2b,stroke:#d0d0d0,color:#f0f0f0
    classDef result fill:#3a3a3a,stroke:#9a9a9a,color:#f0f0f0
    class start,pop,take,diff,step,seen,push box
    class eq,found result
```

* **Columns.** The two automata are first given the same columns
  (`with_symbols`: the characters of both, plus "other"). One character per
  column is enough to find a difference, since all characters of a column
  behave alike; the search uses the first one in display order, so among
  the shortest differences it finds the first in display order.
* **Complete DFAs.** Both automata are built in full (`Automaton::new`)
  before the search, unlike matching, which builds DFA states only when the
  input reaches them. This keeps one code path for plain regexes and for
  combined languages (section 9.5), at about the same speed.
* **Rebuilding the string.** Each new pair remembers the pair and symbol it
  was first reached from (`reached_from`), and `path_to` follows those links
  back to the start.

Example: `a*b*` and `(a|b)*` are not equivalent. Every string of length 0
and 1 gets the same answer from both, so the search moves on to length 2,
and `ba` (accepted only by `(a|b)*`) is the first such string in display
order after `aa` and `ab`:

```
$ kleene-re 'a*b*' --equiv '(a|b)*'
NOT EQUIVALENT
"ba" is accepted by REGEX2 but not by REGEX
```

### 9.2 Shortest strings (`--examples`)

`shortest_strings(automaton, n)` lists the first n strings of the language
in **shortlex** order: shortest first, and in display order within a length.

A plain breadth-first search over strings would be far too slow: for
`(a|b)*aaa…a` (30 `a`s) it would go through about 2³⁰ prefixes before the
first accepted string. Instead, for each length L it uses the set of states
that reach acceptance in **exactly** L steps:

* `accepts_in[0]` is the accepting states, and `accepts_in[k+1]` is every
  state with a transition into `accepts_in[k]`
  (`accept_in_one_more_step`).
* The language has a string of length L exactly when the start is in
  `accepts_in[L]`.
* Those strings are listed by a depth-first walk that, with r characters
  left, only takes a step to a state in `accepts_in[r-1]`. Every step it
  takes therefore leads to at least one string, so the work is proportional
  to what is printed. Trying the characters in display order gives display
  order; the "other" column is tried once for each character it stands for,
  since each makes a different string.

```mermaid
%%{init: {'theme':'base','themeVariables':{'background':'#1e1e1e','primaryColor':'#2b2b2b','primaryTextColor':'#e6e6e6','primaryBorderColor':'#6e6e6e','lineColor':'#bdbdbd','secondaryColor':'#2b2b2b','tertiaryColor':'#232323','clusterBkg':'#232323','clusterBorder':'#5a5a5a','edgeLabelBackground':'#1e1e1e','fontFamily':'ui-sans-serif, system-ui, -apple-system, sans-serif','fontSize':'14px'}}}%%
flowchart TB
    build["the language as an Automaton"] --> len0["L = 0, accepts_in[0] = accepting states"]
    len0 --> has{"start ∈ accepts_in[L]?"}
    has -- "yes" --> list["list the strings of length L<br/>(walk guided by accepts_in)"]
    list --> enough{"n strings found?"}
    enough -- "yes" --> done["done"]
    enough -- "no" --> more
    has -- "no" --> more{"L ≥ number of states<br/>and the language is finite?"}
    more -- "yes" --> done
    more -- "no" --> next["accepts_in[L+1] = accept_in_one_more_step(accepts_in[L])<br/>L = L + 1"]
    next --> has

    classDef box fill:#2b2b2b,stroke:#d0d0d0,color:#f0f0f0
    classDef result fill:#3a3a3a,stroke:#9a9a9a,color:#f0f0f0
    class build,len0,has,list,enough,more,next box
    class done result
```

* **Finite languages** stop once L passes the number of states, since no
  string can be longer without repeating a state, i.e. without a cycle. The
  language is infinite exactly when there is a cycle through **live** states
  (states that can still reach acceptance; `live` finds them by searching
  backwards from the accepting states, `is_infinite` looks for a cycle among
  them). The dead state's loop does not count.
* **Gaps** between lengths, as in `(aaaaa)*`, cost one `accept_in_one_more_step`
  per empty length.
* The strings are printed quoted (`{:?}`), so the empty string shows as `""`
  and spaces at the ends are visible.

### 9.3 Drawing the automata (`--graph`)

`graph.rs` turns one of the regex's automata into a `Graph` (states
0..n, 0 the start, accepting flags, one labelled edge per pair of states)
and prints it as Graphviz DOT (`to_dot`, the default) or as a Mermaid
flowchart (`to_mermaid`, `--format mermaid`).

```mermaid
%%{init: {'theme':'base','themeVariables':{'background':'#1e1e1e','primaryColor':'#2b2b2b','primaryTextColor':'#e6e6e6','primaryBorderColor':'#6e6e6e','lineColor':'#bdbdbd','secondaryColor':'#2b2b2b','tertiaryColor':'#232323','clusterBkg':'#232323','clusterBorder':'#5a5a5a','edgeLabelBackground':'#1e1e1e','fontFamily':'ui-sans-serif, system-ui, -apple-system, sans-serif','fontSize':'14px'}}}%%
flowchart LR
    regex["REGEX"] --> which{"--graph"}
    which -- "nfa" --> frag["Parser::fragment()<br/>edges(), renumbered<br/>breadth-first"]
    which -- "dfa" --> auto["Automaton::new()<br/>dead states left out"]
    which -- "min-dfa" --> min["Automaton::new()<br/>.minimized()"]
    min --> g
    frag --> g["Graph<br/>edges grouped and labelled"]
    auto --> g
    g --> fmt{"--format"}
    fmt -- "dot (default)" --> dot["digraph … { … }"]
    fmt -- "mermaid" --> mer["flowchart LR …"]

    classDef box fill:#2b2b2b,stroke:#d0d0d0,color:#f0f0f0
    classDef result fill:#3a3a3a,stroke:#9a9a9a,color:#f0f0f0
    class regex,which,frag,auto,min,g,fmt box
    class dot,mer result
```

* **NFA.** The finished `NFA` keeps its transition table inside a closure
  (section 4.4), so it cannot be listed. `Parser::fragment()` stops one step
  earlier and returns the `NFAFragment`, whose `edges()` lists every
  transition; `expr()` is now `fragment()` followed by `to_nfa()`. The
  labels from `Counter` (starting at 2) are renumbered 0.. breadth-first
  from the start, so the drawing reads left to right.
* **DFA and minimal DFA.** `dfa_graph` takes an `Automaton`: the one from
  `Automaton::new` for `--graph dfa`, or its `minimized()` version for
  `--graph min-dfa` (section 9.4). Either way it keeps only
  live states (and the start): the dead state and its transitions would add
  an arrow for every character to every state without telling anything, and
  textbooks leave it out too. The DFA is the unminimised one from the subset
  construction, the same one that matching uses.
* **Labels.** All characters that move between the same two states share one
  edge. `label` sorts them, puts `ε` first, shortens runs of three or more
  consecutive characters to `a-z`, shows a space as `␣` and control
  characters as escapes (`\t`, `\x01`), and puts `other` last for the
  "other" column (every character without a column of its own; only visible
  in combined languages such as complements, since for a plain regex it
  leads to the dead state). The format writers then escape what
  their syntax needs: `"` and `\` for DOT, `"`, `#`, `<` and `>` as entity
  codes (`#quot;` …) for Mermaid.
* **Mermaid** output declares every node before the first edge and hides
  the start marker with a `classDef`, the same technique as the diagrams in
  this document.

### 9.4 Minimisation (`--graph min-dfa`, `--stats`)

`Automaton::minimized()` returns the minimal DFA: the one with the fewest
states for the language. It uses **Hopcroft's algorithm** (partition
refinement):

```mermaid
%%{init: {'theme':'base','themeVariables':{'background':'#1e1e1e','primaryColor':'#2b2b2b','primaryTextColor':'#e6e6e6','primaryBorderColor':'#6e6e6e','lineColor':'#bdbdbd','secondaryColor':'#2b2b2b','tertiaryColor':'#232323','clusterBkg':'#232323','clusterBorder':'#5a5a5a','edgeLabelBackground':'#1e1e1e','fontFamily':'ui-sans-serif, system-ui, -apple-system, sans-serif','fontSize':'14px'}}}%%
flowchart TB
    init["blocks = { accepting states, other states }<br/>worklist = { the smaller block }"] --> empty{"worklist empty?"}
    empty -- "yes" --> build["one state per block,<br/>numbered breadth-first from the start"]
    empty -- "no" --> take["take a splitter block A"]
    take --> sym["for each symbol c:<br/>X = states that go into A with c"]
    sym --> split["for each block Y that X cuts in two:<br/>Y → Y ∩ X and Y ∖ X"]
    split --> work["Y in worklist? add the other half<br/>otherwise add the smaller half"]
    work --> empty

    classDef box fill:#2b2b2b,stroke:#d0d0d0,color:#f0f0f0
    classDef result fill:#3a3a3a,stroke:#9a9a9a,color:#f0f0f0
    class init,empty,take,sym,split,work box
    class build result
```

* Two states belong in the same block as long as no string separates them
  (leads one to acceptance and the other not). A block is split when some
  character takes part of it into the splitter block and the rest
  elsewhere.
* Using only the **smaller half** of each split as a new splitter is what
  makes the algorithm O(n log n · σ) instead of O(n² · σ): a state is in a
  splitter at most log n times. Predecessor lists (`predecessors[c][t]`) give
  the states that go into a block in time proportional to their number.
* The result is numbered **breadth-first from the start**, with the columns
  in order. That makes the minimal DFA canonical: equivalent regexes over
  the same characters give *identical* automata, which the tests check
  (`(a|b)*` and `(a*b*)*`, `(ab)*a` and `a(ba)*`, …).
* The input `Automaton` is complete (every state has a transition on every
  column), as Hopcroft's algorithm needs. All its dead states, of which a
  product automaton (section 9.5) can have several, become one, so
  `dead_states()` is 0 or 1 for a minimal DFA.

`--stats` prints the number of states of the three automata. The NFA count
comes from `nfa_graph`; the DFA counts include the dead state, shown as
`(1 dead)`:

```
$ kleene-re 'a(b|c)*' --stats
NFA:          8
DFA:          5 (1 dead)
minimal DFA:  3 (1 dead)
```

The subset construction often leaves states that behave alike: `(a|b)*` gets
3 live DFA states (start, after `a`, after `b`) where 1 is enough (plus the
dead state in both). For `(a|b)*abb` the minimal DFA is the classic
four-state example from Aho et al., *Compilers* ("the dragon book"), plus
the dead state that completeness over the alphabet adds; `--graph min-dfa`, which leaves
the dead state out, reproduces the textbook drawing exactly.

### 9.5 Combining languages (`--and`, `--minus`, `--not`, `--empty`)

Regular languages are closed under intersection, difference and
complement, and on complete DFAs all three are simple:

* **Complement** (`Automaton::complement`): swap accepting and rejecting
  states. This is only correct because the automaton is complete over the
  whole alphabet (section 9): a missing transition would otherwise be a
  string that neither the automaton nor its complement accepts. The
  complement is therefore taken relative to all strings over the alphabet,
  ASCII or (with `-U`) Unicode, which is what the program reads.
* **Product** (`Automaton::product(other, combine)`): the states are pairs
  (state of one automaton, state of the other), both moved by the same
  character, built breadth-first from the start pair so only reachable pairs
  exist. Both automata are first aligned to the same columns
  (`with_symbols`). A pair accepts if `Combine::And` (both accept:
  intersection) or `Combine::Minus` (the first accepts and the second does
  not: difference) says so.

```mermaid
%%{init: {'theme':'base','themeVariables':{'background':'#1e1e1e','primaryColor':'#2b2b2b','primaryTextColor':'#e6e6e6','primaryBorderColor':'#6e6e6e','lineColor':'#bdbdbd','secondaryColor':'#2b2b2b','tertiaryColor':'#232323','clusterBkg':'#232323','clusterBorder':'#5a5a5a','edgeLabelBackground':'#1e1e1e','fontFamily':'ui-sans-serif, system-ui, -apple-system, sans-serif','fontSize':'14px'}}}%%
flowchart LR
    r["REGEX"] --> a0["Automaton::new"]
    a0 --> not{"--not?"}
    not -- "yes" --> c["complement()"]
    not -- "no" --> and
    c --> and["product(·, And)<br/>for each --and"]
    and --> minus["product(·, Minus)<br/>for each --minus"]
    minus --> lang["the language"]
    lang --> modes["testing strings, --examples,<br/>--equiv, --stats, --graph dfa|min-dfa,<br/>--empty"]

    classDef box fill:#2b2b2b,stroke:#d0d0d0,color:#f0f0f0
    classDef result fill:#3a3a3a,stroke:#9a9a9a,color:#f0f0f0
    class r,a0,not,c,and,minus box
    class lang,modes result
```

`language_of` in `main.rs` builds the language exactly in that order:
L = REGEX (complemented if `--not`) ∩ every `--and` ∖ every `--minus`.
Intersections and differences commute, so the order of the options does not
matter; `--not` applies to REGEX only. Every mode then gets the
`Automaton`:

* **Testing strings** uses the `Matcher` trait, implemented by `Regex` (the
  lazy DFA, as before) and by `Automaton` (`accepts`), so a plain regex is
  still matched without building its whole DFA.
* `--examples`, `--equiv`, `--stats` and `--graph dfa|min-dfa` work
  unchanged on the combined automaton. `--stats` leaves out the NFA line and
  `--graph nfa` is an error: a combined language has no Thompson NFA. An
  unminimised product can have several dead states (pairs that can no
  longer accept), which `--stats` shows, e.g. `DFA: 8 (5 dead)`.
* `--empty` asks `shortest_strings` for one string: none means `EMPTY`
  (exit status 0), otherwise `NOT EMPTY` and that string (exit status 1).
* In a terminal the prompt describes the language, e.g.
  `Language is: '(a|b)*' MINUS '(a|b)*aa(a|b)*'` (`Config::description`).

Example: strings of `a`s and `b`s without `aa`, checked against a regex for
the same language:

```
$ kleene-re '(a|b)*' --minus '(a|b)*aa(a|b)*' --equiv '(b|ab)*(a|)'
EQUIVALENT
```

### 9.6 Counting strings (`--count`)

`count_strings(automaton, n)` returns the number of strings of exactly n
characters in the language, by dynamic programming over the complete DFA:

* count₀[s] is 1 if s is accepting, else 0: the empty string from s.
* countₖ₊₁[s] = Σ over the columns c of weight(c) · countₖ[δ(s, c)]: a
  string of length k + 1 is a first character followed by a string of
  length k. The weight of a column is how many characters it stands for
  (the size of its group: 1 for a character's own column, up to 1,112,063
  for "other" with `-U`), so every character of the alphabet is counted
  (`column_weights`).
* The answer is countₙ[start].

```mermaid
%%{init: {'theme':'base','themeVariables':{'background':'#1e1e1e','primaryColor':'#2b2b2b','primaryTextColor':'#e6e6e6','primaryBorderColor':'#6e6e6e','lineColor':'#bdbdbd','secondaryColor':'#2b2b2b','tertiaryColor':'#232323','clusterBkg':'#232323','clusterBorder':'#5a5a5a','edgeLabelBackground':'#1e1e1e','fontFamily':'ui-sans-serif, system-ui, -apple-system, sans-serif','fontSize':'14px'}}}%%
flowchart LR
    c0["count₀[s] = 1 if s accepts"] --> step["countₖ₊₁[s] =<br/>Σ weight(c) · countₖ[δ(s, c)]"]
    step -- "k < n" --> step
    step -- "k = n" --> answer["countₙ[start]"]

    classDef box fill:#2b2b2b,stroke:#d0d0d0,color:#f0f0f0
    classDef result fill:#3a3a3a,stroke:#9a9a9a,color:#f0f0f0
    class c0,step box
    class answer result
```

`count_all_strings` adds up count₀[start], count₁[start], … up to the number
of states for a finite language (no string is longer, as in section 9.2),
and returns `None` for an infinite one (`is_infinite`), which `--count all`
prints as `infinite`.

**The numbers get large fast**: `(a|b)*` has 2ⁿ strings of length n, and a
complement over ASCII up to 128ⁿ, which overflows even a `u128` at n = 19
(over Unicode, 1,112,064ⁿ).
`natural.rs` therefore has a small arbitrary-size `Natural`: little-endian
limbs in base 10⁹, so printing in decimal needs no division, and one
operation, `add_scaled` (self += other × factor), which is all the
recurrence needs. A step does O(states · columns) such additions on numbers
of O(n) digits, so counting length n costs O(n² · states · columns) in
total: instant up to a few thousand characters, about 15 s for length
100,000 of a complement (a 210,000-digit number).

Counting also shows structure: for strings of `a`s and `b`s without `aa`
(`(a|b)*` minus `(a|b)*aa(a|b)*`) the counts are the Fibonacci numbers.

```
$ kleene-re '(a|b)*' --minus '(a|b)*aa(a|b)*' --count 20
17711
```

### 9.7 Back to a regex (`--to-regex`)

`to_regex(automaton)` (`to_regex.rs`) turns a language back into a regex by
**state elimination**, on the *minimal* DFA (fewer states, shorter regex)
without its dead states:

1. The live states become the nodes of a graph whose edges are labelled
   with expressions (`Expr`): one character per transition, alternatives
   joined by `|`. A new start node has an ε-edge to the old start, and every
   accepting state an ε-edge to a new end node.
2. The original states are removed one by one. Removing k replaces every
   path p → k → q by an edge labelled R(p,k) R(k,k)* R(k,q), joined with
   any edge p → q already there.
3. When only the new start and end are left, the label between them is a
   regex for the language.

```mermaid
%%{init: {'theme':'base','themeVariables':{'background':'#1e1e1e','primaryColor':'#2b2b2b','primaryTextColor':'#e6e6e6','primaryBorderColor':'#6e6e6e','lineColor':'#bdbdbd','secondaryColor':'#2b2b2b','tertiaryColor':'#232323','clusterBkg':'#232323','clusterBorder':'#5a5a5a','edgeLabelBackground':'#1e1e1e','fontFamily':'ui-sans-serif, system-ui, -apple-system, sans-serif','fontSize':'14px'}}}%%
flowchart LR
    p((p)) -- "R(p,k)" --> k((k))
    k -- "R(k,k)" --> k
    k -- "R(k,q)" --> q((q))
    p -. "R(p,q) | R(p,k) R(k,k)* R(k,q)" .-> q

    classDef state fill:#2b2b2b,stroke:#d0d0d0,color:#f0f0f0
    class p,k,q state
```

* **Order.** The state with the fewest paths through it (incoming × outgoing
  edges, not counting its loop) is removed first, which keeps the labels
  short. The graph keeps incoming and outgoing edges per state, so that
  number is quick to compute, and a priority queue holds the candidates;
  an entry whose number has changed since it was queued is put back with
  the new one. A long chain such as a 2,000-character word is removed in
  near-linear time and comes back unchanged.
* **Simplification.** `Expr` is only built through `union`, `concat` and
  `star`, which simplify as they go: ∅ | r = r, ∅ r = ∅, ε r = r, ∅* = ε* = ε,
  (r*)* = r*, (ε | r)* = r*, ε | r* = r*; unions are flattened, sorted and
  without duplicates, concatenations flattened. Children are shared (`Rc`),
  because state elimination copies labels a lot.
* **Printing** adds only the parentheses the precedence needs (a union
  inside a concatenation, anything but a single character or group under a
  star), writes ε as an empty alternative (`(u|)`) or as `()` on its own,
  and escapes `| * ( ) \`.
* **Character sets.** `union` merges the single characters of a union into
  one `Expr::Set`. The classic syntax prints it as `a|b|c` (the output is
  the same as before sets existed). The extended syntax (`-E`) prints it as
  a class with ranges, `[a-c]`, or negated, `[^ab]`, whichever is shorter
  and does not need the NUL character, and `.` for all 128. There, r | ε is
  printed as `r?`, and r r* as `r+` (also when r is a concatenation:
  `ab(ab)*` becomes `(ab)+`), and the "other" column becomes the set of
  characters it stands for, so complements get a regex too:
  `-E 'a*' --not -r` gives `a*[^a].*`.

The result describes exactly the same language, which the tests check by
reading every generated regex back and comparing it with `--equiv`'s
`shortest_difference`, but it is not always the shortest: `colo(u|)r` comes
back as `colo(r|ur)`, since state elimination does not factor out common
endings.

**Three cases have no answer** (`ToRegexError`):

* **The empty language**: the syntax has no regex for ∅.
* **"Other" characters on a live path**, as in most complements, in the
  classic syntax: they would have to be written as a union of up to 128
  characters, control characters included. With `-E` they are written as a
  class.
* **Too long or too deep.** State elimination can produce regexes
  exponentially longer than the automaton, and some languages have no short
  regex at all ("the n-th character from the end is `a`": 35, 329, 4,661,
  142,677 characters for n = 2…5). Every label carries an upper bound on its
  printed length, kept up to date by addition alone, and elimination stops
  as soon as a label would pass `MAX_LENGTH` (a million characters), before
  building it. Without the limit, n = 6 ran out of memory. A result nested
  more than 200 parentheses deep could not be read back by the parser, so
  it is refused too.

## 10. Error handling

| Situation | Where | What the user sees |
| --- | --- | --- |
| No regex argument, unknown flag, `-t` with `--equiv` | clap, `get_matches_safe` in `main.rs` | Usage message on stderr, exit code 2 |
| Non-ASCII regex without `-U` (also with `-t`) | `main.rs`, before any mode runs | `Regular expression must contain valid ASCII characters only (-U allows Unicode).` on stderr, exit code 2 |
| Syntax error | `Parser::eat` → `Regex::new` → `main.rs` | `Parsing error at position N: <cause>` and a pointer into the regex (section 6.2) on stderr, exit code 2 |
| More than 200 nested parentheses | `Parser::factor` | `Regular expression is nested too deeply (maximum 200 levels of parentheses).` on stderr, exit code 2 |
| Regex ends in a single `\` | `Scanner` returns an `Invalid` token, `Parser::eat` rejects it | Same parse error as above, exit code 2 |
| With `-E`: an unclosed class, a lone `]` or `}`, a malformed or too large count, a reversed range | `Scanner` returns an `Invalid` token and keeps the cause and position in `Scanner::error`; `Parser::syntax_error` reports them | `Parsing error at position N: <cause>` and the pointer, exit code 2 |
| With `-E`: counts that would make the written-out regex larger than 10,000 positions | `Node::repeat`, reported by `Parser::star` | `Parsing error at position N: written out, the regex would have over 10000 positions (here …)`, exit code 2 |
| Non-ASCII test string | `Regex::matches` returns `Err`, `main.rs` handles it | `The string must contain valid ASCII characters only. Try again` on stderr; the loop continues with the next string. With `--filter` the line is just not printed |
| Test string that is not valid UTF-8 (e.g. Latin-1 `ä`) | `main.rs` reads raw bytes and checks them (`read_line` returns `Line::Invalid`) | Without `-U` the same message as a non-ASCII test string, with `-U` `The string must be valid UTF-8. Try again`; the loop continues. With `--filter` the line is left out |
| Read error on stdin | `main.rs` | The error on stderr, exit code 2 |
| Any of the regex errors above in REGEX2 (`--equiv`) | `compare` in `main.rs` | The same message prefixed with `REGEX2: `, exit code 2 |
| Any of the regex errors above in the regex of `--and` or `--minus` | `compile` in `main.rs` | The same message prefixed with `--and: ` or `--minus: `, exit code 2 |
| `--graph nfa` with `--and`, `--minus` or `--not` | `run` in `main.rs` | `--graph nfa is not available with --and, --minus or --not: …`, exit code 2 |
| `--to-regex` on an empty language, a language with "other" characters, or one whose regex would be too long or too deep | `to_regex` returns a `ToRegexError`, `main.rs` explains it | A message saying why and, for long ones, suggesting `--graph min-dfa`; exit code 2 |
| `--count` with something other than a non-negative whole number or `all` | `get_args` in `main.rs` | `--count needs a length or 'all', not '…'`, exit code 2 |
| `--examples` with something other than a non-negative whole number | `get_args` in `main.rs` | `--examples needs a number of strings, not '…'`, exit code 2 |
| `--cache-limit` with something other than a non-negative whole number | `get_args` in `main.rs` | `--cache-limit needs a number of states, not '…'`, exit code 2 |
| stdout closed by the reader (e.g. `\| head -1`) | `writeln!` returns `BrokenPipe`, `main()` checks for it | Nothing; the program stops with exit code 0, like other command-line tools |

Errors inside the engine are `Result<_, String>`. In `main.rs`, `run()`
returns them as `Result<_, Box<dyn Error>>` (`MyResult`), and `main()` prints
any error to stderr and exits with code 2. `run()` itself returns the exit
status, following `grep` and `diff`: 0 for success (and for equivalent
regexes), 1 for a negative answer (regexes that are not equivalent, a
language that is not empty, no line printed by `--filter`), 2 for
errors. Argument errors from clap use 2 as well (clap's own default is 1), so
scripts can tell "not equivalent" from "something went wrong". stdout only
gets answers, prompts and tokens.

## 11. Complexity

Let *m* be the length of the regex and *n* the length of an input string.

| Phase | Cost | Note |
| --- | --- | --- |
| Scanning, parsing | O(m) | One pass, one token of look-ahead; recursion depth is the nesting of parentheses (at most 200), not the length |
| NFA construction | O(m) states, O(m log m) time | At most 2 states per character and 1 per `\|`/`*`; combining fragments moves the smaller table into the larger one (section 7) |
| DFA construction | O(m) | Only the start closure |
| Matching one string | O(n) once the cache is warm; O(n · m log m) worst case | A cached step is one hash lookup. A cache miss looks up each NFA state in the set (at most m), takes the ε-closure in O(m) and builds the O(m log m) `BTreeSet` key. Each `(state, byte)` pair misses only once for the lifetime of the `Regex`, so there are at most n misses per string |
| Shortest strings (`--examples n`) | O(S · σ · L) + output | S = number of DFA states (built completely first), σ = characters in the regex, L = length of the longest string listed; then O(σ · L) per listed string. Like equivalence, S can be exponential in m: "the 16th character from the end" takes about 0.9 s, the 12th is instant |
| Minimisation (`--stats`, `--graph min-dfa`) | O(S log S · σ) | Hopcroft's algorithm on the complete DFA of S states (section 9.4). "The 16th from the end" (65,538 DFA states → 65,537 minimal, each with the dead state) takes about 1.4 s in a release build, most of it building the DFA |
| Back to a regex (`--to-regex`) | minimisation + O(S · d² · L) | S live states, d = edges per state while eliminating, L = label length (at most `MAX_LENGTH`). Chains and small automata are instant; "the n-th from the end" is refused after 0.2 s for n = 6, 1.5 s for n = 12 (4,097 states) and about 20 s for n = 16 (65,537 states) |
| Counting (`--count n`) | O(n² · S · σ) | n steps of O(S · σ) big-number additions on numbers of O(n) digits; length 10,000 is instant, 100,000 of a complement takes about 15 s |
| Combining (`--and`, `--minus`, `--not`) | O(P · σ) per operation | P = reachable pairs, at most the product of the two automata's sizes; the complement is O(S) |
| Equivalence (`--equiv`) | O((S₁ + S₂ + P) · σ) | Both complete DFAs (S₁, S₂ states) are built first, then P = number of reachable pairs of their states is explored; σ = number of columns (characters in the regexes + 1). P is at most the product of the two DFAs' sizes, which can be exponential in m: for "the n-th character from the end is `a`", `(a\|b)*a(a\|b)…(a\|b)`, the DFA has 2ⁿ states. Measured (release build): instant up to n = 12; at n = 16 about 2 s when equivalent and 3.4 s when not |

Memory after compilation is O(m): the NFA table plus the start state. The
cache then grows with every new DFA state the input reaches: at most one
state per input character, each storing up to m NFA states, and at most
`cache_limit` states (default 100,000) before it is emptied (section 8.2).

Measured with a release build on two 200,000-character strings, the cache
took `(a|…|z)*(a|…|z)*` from 2.81 s to 0.21 s and an integer regex (the
user guide's, written with `(-|()*)`) from 0.46 s to under 0.01 s (the second input fails on its first
character, so the dead-state check stops matching there).

Compilation, measured the same way (median of 5 runs, process start-up of
about 3 ms included). The old construction cloned the whole transition table
at every inner node, so its time quadrupled whenever the regex doubled:

| Regex | Length | Cloning tables | Moving tables |
| --- | --- | --- | --- |
| `abab…ab` | 1,000 | 102 ms | 3.3 ms |
| `abab…ab` | 2,000 | 394 ms | 3.8 ms |
| `abab…ab` | 4,000 | 1,599 ms | 5.8 ms |
| `abab…ab` | 8,000 | 6,840 ms | 8.5 ms |
| `(a\|b\|…)` | 8,000 | 7,236 ms | 10.7 ms |
| `(a\|…\|j)*` × 400 | 8,800 | 279 ms | 8.9 ms |

Both versions gave identical answers for 300 random regexes × 60 random
strings (18,000 cases).

## 12. Known limitations

* `-S` tells whether a string contains a match, not where: there are no
  match positions. With `-S` every regex is searched, so a whole-string
  condition cannot be combined with a search except by writing `.*`
  by hand with `-E`.
* The DFA cache is limited by its number of states, not by bytes: a state
  of a long regex holds more NFA states, so the memory at the limit grows
  with the regex (about 1 KB per state for "the 18th character from the
  end"). When the input keeps needing more states than the limit, matching
  slows down to a cache miss per character instead of failing; there is no
  fallback to a different algorithm.
* `--to-regex` gives a correct regex, not a short one, and refuses
  languages whose regex would be over a million characters; for very large
  automata finding that out takes up to about 20 s. Without `-E` it cannot
  write "other" characters, so most complements have no `--to-regex`
  output.
* The extended syntax writes `{n,m}` out in full, so `x{1000}` is a
  thousand copies of `x` in the NFA. That keeps the theory simple, but
  counts are limited to 1000 and the written-out regex to 10,000 positions:
  at that size, `(.{100}){100}`, `--stats` takes about 2 s, since every
  position becomes a DFA state.
* The complement (`--not`) is taken over all strings of the alphabet (ASCII,
  or Unicode with `-U`), and only REGEX
  itself can be complemented: there is no way to complement the result of
  `--and` or `--minus`, or a part of a regex (that would need operators in
  the regex syntax, "extended regular expressions").
* `--equiv` explores every reachable pair of DFA states, so it takes
  exponential time for regexes whose DFAs are exponentially large (section
  11). This is inherent to the problem (equivalence of regular expressions
  is PSPACE-complete), but there is no time limit or progress output.
* Parentheses can nest at most 200 levels (section 6.2). The length of the
  regex is not limited: a 1,000,000-character concatenation compiles.

## 13. Testing

`cargo test` runs four kinds of tests: unit tests next to the code in
`#[cfg(test)] mod tests` blocks (152 in the library, 12 in `main.rs`),
end-to-end tests in `tests/cli.rs` (74 tests) that run the compiled
`kleene-re` binary with `assert_cmd`, feed it stdin and check
stdout/stderr, tests in `tests/library.rs` (6 tests) that use only the
library's public API, as another crate would, and the examples in the
library's documentation (7 doc tests).

| Module | Covers |
| --- | --- |
| `scanner.rs` | Token stream for concatenation, star, groups and union; escaped backslash; trailing backslash gives `Invalid`; token positions (escape at its backslash, EOF one past the end). Extended syntax: the operators, escaped operators as characters, none of them in the classic syntax; classes (ranges, negation, `]` first, `-` at either end, escapes, operators inside); every form of count; every scanner error with its cause and position |
| `tokens.rs`, `charset.rs` | Extended tokens are shown as written (`[a-c]`, `{2,5}`); a set is written as `.`, a class with ranges, or negated when that is shorter and has no NUL; escapes inside a class |
| `parser.rs` | Each grammar method returns the right `Node` variant: flat `Union`/`Concat`, `Empty` for an empty sequence and a single `Star` for repeated stars; `eat`/`advance`; `expr` produces an NFA; `tokens()` returns the token stream of `a(b\|c)*`, and nothing for an empty regex; every syntax error cause with its position; the exact message and pointer; long regexes are cut around the error |
| `nfa.rs` | Start and accept state labels for `ab`; a concrete transition for `a(b\|c)`; ε-closure of `a\|b`; DFA start state and accept states |
| `nfa_fragment.rs` | `union_all` (two and five alternatives), `concat` and `star` build the right start state, accept states and transitions; combining keeps every transition whichever side has the bigger table |
| `graph.rs` | The `other` label in the graph of a complement; the minimal DFA of `(a\|b)*` as one state with a loop; NFA of `ab` and `a*` exactly (states, accepting, ε-edges); NFA of a syntax error; DFA without the dead state; the unminimised DFA of `(a\|b)*`; labels (order, `ε`, ranges, `␣`, escapes); exact DOT and Mermaid output with escaping |
| `automaton.rs` | Minimal sizes now include the dead state for characters outside the regex (2ⁿ + 1 for "the n-th from the end"). States and transitions of `a(b\|c)*`, the dead state, live states, finite and infinite languages (the dead state's loop does not count), lengths accepted in exactly k steps. Minimisation: sizes and dead states of minimal DFAs (including `(a\|b)*abb` with 4 states), merging of equivalent states, 2ⁿ states for "the n-th from the end", identical minimal DFAs for equivalent regexes, the language is kept, minimising twice changes nothing, and Hopcroft agrees with Moore's simple algorithm on 500 random regexes (the result is truly minimal) |
| `to_regex.rs` | Simple regexes come back as they were (and `colo(u\|)r` as the equivalent `colo(r\|ur)`), ε, escapes, combined languages, the three refusals (empty, "other" characters, too long), the simplification rules, the nesting count, and a round trip on 300 random regexes: every result reads back as the same language. Extended output: classes, `.`, `?`, `+` (also of a concatenation), escaped operators, complements, and the classic syntax still spelling sets out as unions; a round trip on 300 random extended regexes and their complements |
| `natural.rs` | Zero and small numbers, `add_scaled` with carries, 2²⁰⁰ and 128²⁰ (checked against exact integer arithmetic), zero limbs inside a number |
| `language.rs` | Counting: simple languages (also 2¹⁰⁰), the Fibonacci numbers for "no `aa`", complements counting all 128 ASCII characters (128²⁰ − 1), whole finite and infinite languages, and agreement with brute force (every string over `a`, `b` up to length 6) on 200 random regexes. Display order (printable first); complement (listing, matching, double complement); intersection; difference, and that it equals a regex for the same language; empty languages (no strings, all equivalent); products of automata with different characters keep the "other" column; a difference that only an "other" character shows. Shortest strings in shortlex order; all strings of finite languages; the empty string; limit 0; a shortest string 30 characters long found directly; gaps between lengths; every listed string is accepted and the list is strictly increasing. Equivalent pairs in both orders (stars of stars, reordered unions, `(ab)*a` = `a(ba)*`, ε written in different ways); the exact shortest counterexample and which regex accepts it, also when it is `""` or when several strings of that length differ; the counterexample is really accepted by one regex and rejected by the other; the stand-in symbol; regexes without characters |
| `dfa.rs` | Step-by-step transitions, accept and reject for `ab`; only the start state is built up front; `a(b\|c)*` reaches exactly its 4 live states plus the dead state, even over a 20,000-character input; cached transitions give the same answers when run again; the dead state stops matching early |
| `regex.rs` | Whole pipeline: syntax error, trailing backslash, escaped backslash, ε (`()`, empty regex, `()*`, empty side of a union, ε inside concatenation and star, NUL is not ε), repeated stars and stray stars, large regexes (400-character concatenation, 520-way union, 100 starred groups), long flat regexes (20,000-character concatenation, 20,800-way union), nesting exactly at the 200-level limit in four shapes (groups, stars, unions, concatenations) and one level over it, non-ASCII regex and input, upper/lower case, escapes, an integer-literal regex with accept/reject lists; randomised strings (up to ~1000 chars) generated with `rand` against `[a-z]*`-style and `[a-z]*[A-Z]*[a-z]*`-style regexes and random integers. Extended syntax: classes and `.`, every repetition operator (also chained), the size limit, and which characters share a column. Searching: matches anywhere, ε matches everything, and no extra columns. The cache limit: a cache of 10 states gives the same answers as an unlimited one on 300 random strings and is emptied; on 20,000 random characters it never holds more than its limit; many different characters fill it too; the complete automaton is the same after the cache was emptied |
| `main.rs` | The language description shown in the prompt; `language_of` combines in the documented order (`--not` before the others). `test_strings` in both modes: in a terminal two empty lines stop reading but one empty line is tested; piped input is read to the end; end of input stops both; piped output is only the answers while a terminal also gets prompts; CRLF line endings. `filter_lines` prints matching lines unchanged (CRLF, empty lines, a last line without a newline) and reports whether it printed any; non-ASCII and invalid UTF-8 lines are left out even by a complement. The description mentions `-S` |
| `tests/cli.rs` | The binary: regex errors (trailing or lone backslash, unbalanced parentheses, non-ASCII, too deep nesting) go to stderr with exit code 2 and nothing on stdout, without a panic; an escaped backslash matches; `()` and the empty regex accept an empty line; a non-ASCII or invalid UTF-8 test string prints a message and the next string is still matched; `-t` rejects a non-ASCII regex, prints tokens for an ASCII one and nothing for an empty one; closing the output pipe early ends the program quietly with exit code 0; `--help` describes the program and its syntax; `--version` matches `Cargo.toml`; piped input gets exactly one answer per line, a last line without a newline is tested, empty input gets no answers, an empty line before end of input is still tested, and blank lines in piped input do not stop it; spaces at the ends of the regex, escaped or not, are kept; piped output is exactly one answer per line; unknown options exit with 2; `--equiv` prints `EQUIVALENT` (exit 0) or `NOT EQUIVALENT` and the shortest difference (exit 1), does not read stdin, accepts a REGEX2 that starts with `-`, names REGEX2 in its errors (exit 2) and cannot be combined with `-t`; `--examples` lists quoted strings, stops at the end of a finite language, rejects a bad N (exit 2), accepts 0 and cannot be combined with the other modes; `--graph` prints exact DOT by default and Mermaid with `--format mermaid`, shows ε in the NFA, does not read stdin, rejects unknown values, `--format` without `--graph` and other modes (exit 2), and reports regex errors; `--graph min-dfa` prints the minimal DFA; `--stats` prints exact counts with the dead state marked and cannot be combined with other modes; `--minus` changes the language for `--examples`, `--equiv` and testing strings; `--stats` of a combined language has no NFA line; `--and` (also repeated) and `--not` (printable characters first); `--empty` (exit 0 and 1); no `--graph nfa` for combined languages, but `other` in `--graph dfa`; `--and`/`--minus` errors name the option; no combination with `-t`; `--count` of a length (2¹⁰⁰, complements, Fibonacci) and `all` (finite, `infinite`, empty), and its argument checks; `--to-regex` output for combined languages, that it reads back as the same language with `--equiv`, and its three explained refusals; `--filter` prints the matching lines (also of a combined language), `--not` inverts it, no match exits with 1, and it cannot be combined with other modes; `-E` matches the shorthands, applies to `--equiv`, `--and` and `--minus` too, lets `--to-regex` write a complement (and the classic error points to it), shows extended tokens, and reports its errors with a pointer; without `-E` the shorthand characters are ordinary characters; `-S` matches anywhere in the line, with `--filter` prints the lines like `grep` (also with `--minus` and `--not`), and works with `--count`, `--equiv` and `--to-regex`; `--cache-limit` 2, 5 and 100000 give the same answers, and a bad value is an error |
| `tests/library.rs` | The public API: matching in both syntaxes and with searching, errors, moving a `Regex` to another thread, language operations, minimisation, `to_regex`, graphs and tokens, and Unicode options, and a limited cache |
| Unicode (`charset.rs`, `regex.rs`, `language.rs`, `to_regex.rs`, `graph.rs`, `tests/cli.rs`) | Set operations, the surrogate gap, display order, classes written short in either alphabet, the groups of characters; Unicode matching (`.` on any character, Greek ranges, escapes) and ASCII refusing it; error positions in characters; counts over Unicode (1,112,064, 1,112,063, 25), listing in display order and 100,000 strings of `..` without walking all of Unicode, differences only a non-ASCII character shows; `to_regex` over Unicode and a round trip on 200 random Unicode regexes and their complements; Unicode graph labels; `-U` in the CLI, invalid UTF-8 lines refused; a language without characters that is infinite |

`gen_coverage.sh` builds with `RUSTFLAGS=-Cinstrument-coverage` in its own
target directory (`target/coverage/`, so the normal build is kept), runs all
tests and calls `grcov` to write an HTML report to `coverage/`. The profiles
go to `target/coverage/profraw/` through an absolute `LLVM_PROFILE_FILE`, so
the binary runs of the end-to-end tests count too and `main.rs` is measured.
Every source file is included; test modules (from a top-level
`#[cfg(test)]` to the module's closing brace), regions marked
`grcov-excl-start` / `grcov-excl-stop` and `#[derive]` lines are left out.
The script stops if a test fails. At the time of writing, 99% of lines are
covered (`main.rs` 97%, `parser.rs` 98%, every other file 100%).

## 14. Decisions

**Language and scope**

* Only union, concatenation, star and grouping are supported. They are
  sufficient to express every regular language, and keeping the syntax
  minimal keeps the grammar LL(1) and the parser small. Character classes,
  `+` and `?` can be written with the basic operators (`(a|b|c)`, `aa*`,
  `(a|()*)`), and anchors are not needed because matching is always
  whole-string.
* The shorthands (`.`, classes, `+`, `?`, `{n,m}`) came later, behind `-E`,
  like `grep -E`: turned on for everyone, they would have changed the
  meaning of existing regexes such as `a.b` or `x+y`. They are written out
  into the basic operators in the parser rather than given automata of
  their own, so the theory, and every later stage, stays that of the three
  operators. The one exception is the class, a node of its own: writing
  `.` out as a union of 128 characters would be correct, but a 128-way
  union per dot is needlessly slow to build.
* Matching is whole-string (language membership) by default, because the
  program is an interpreter for a formal language, not a `grep`. Searching
  (`-S`) came later as a rewriting of the language (r → Σ*rΣ*), not as a
  different matching algorithm, so it stays a question of membership and
  every mode works with it. It applies to every regex, like `grep`, so that
  `--minus` and `--not` mean "does not contain".
* The program started out ASCII only, with every symbol one byte (`u8`).
  Unicode (`-U`) came later as a setting of the same engine rather than a
  second engine or project: in theory only the alphabet Σ differs (128 or
  1,112,064 characters), and the automata already had a column for "every
  other character". So the core now works on `char`, NFA edges carry a
  character set, the automaton's columns are groups of characters, and
  `Alphabet` decides what `.`, `[^…]`, `--not` and `--count` range over.
  ASCII stays the default: complements and counts stay readable, and with
  every old command's output compared against the previous version (9,000
  runs, classic and extended), the classic syntax prints exactly what it
  did. Characters (Unicode scalar values) are the symbols, not UTF-8 bytes,
  so `--count` counts characters and listed strings are always valid text.

**Structure**

* A classic interpreter pipeline (scanner → parser → AST → back end) with
  each stage in its own module, so each stage can be tested on its own.
* A hand-written recursive-descent parser instead of a parser generator or
  the shunting-yard algorithm: one method per grammar rule makes the code
  read like the grammar. Repetition is parsed with loops into flat
  `Union`/`Concat` nodes, so only nesting uses the stack, and nesting has a
  fixed limit with a clear error instead of a crash. A fully iterative
  parser would remove the limit too, but no realistic regex comes close to
  200 levels.
* `Regex` is a small facade, so users of the library do not need to know
  about the pipeline.
* The library came after the CLI. Its API exposes what the CLI needs and
  nothing more, and the CLI uses only that API, so the API is exercised by
  every CLI test. Errors are plain `String` messages, the ones the CLI
  prints, rather than an error enum per failure; `to_regex` is the
  exception, since its caller has to tell the cases apart.
* `Regex` is `Send` but not `Sync`: matching fills the DFA cache through a
  `RefCell`. Making it `Sync` would need a lock around the cache on every
  cache miss, so each thread gets its own `Regex` instead. The transition
  closures carry a `Send` bound so that a `Regex` can at least be moved to
  another thread; without it, the library test that does so did not
  compile.

**Automata**

* Thompson construction through an explicit AST (rather than building the
  NFA directly while parsing) keeps parsing and automaton construction
  separate.
* Fragments keep a *set* of accept states, which avoids extra ε-states for
  union and star.
* The DFA is built lazily, with the closure as the transition function, and
  each state and transition is cached the first time it is reached. Lazy
  construction avoids the potential exponential number of DFA states and
  keeps compilation instant; the cache makes repeated steps a single lookup,
  so warm matching runs in time linear in the input.
* Transition functions are stored as boxed closures (`Box<dyn Fn>`) that own
  the previous stage, so ownership flows one way and no lifetimes or
  reference counting are needed in the automaton types.

**Language operations**

* Equivalence is checked on the product of the two lazy DFAs instead of
  comparing minimised DFAs: the search stops at the first difference, it
  only builds the states it needs, and breadth-first order gives the
  shortest counterexample for free, which is what makes the answer useful
  (for example as feedback on an exercise).
* Listing strings builds the complete DFA once (`Automaton`) instead of
  searching strings directly: with the "accepts in exactly L steps" sets
  the search never enters a dead end, so a string 30 characters long is
  found as fast as a short one. The explicit automaton is also the basis for
  the planned export, minimisation and counting.
* Minimisation uses Hopcroft's algorithm rather than the simpler Moore's
  algorithm (O(n² · σ)), so it stays fast on the exponentially large DFAs
  some regexes need. Moore's algorithm is kept in the tests as an
  independent check. Numbering the result breadth-first makes it canonical,
  which gives a second, independent way to test equivalence.
* `--graph` prints a text format (DOT or Mermaid) instead of an image: it
  needs no graphics library, the output can be versioned and pasted into
  Markdown, and Graphviz or a Markdown viewer does the layout. The option is
  named after what it shows (`--graph nfa|dfa`), with the format as a
  separate `--format`, so more automata (such as a minimised DFA) and
  formats can be added without new flags.
* Language operations are command-line options (`--and`, `--minus`,
  `--not`) rather than new regex operators: the regex syntax stays the
  classic one, and the operations only need complete DFAs, which already
  exist. Operators inside the syntax would have to turn parts of a regex
  into DFAs and back into NFA fragments during Thompson's construction.
* The `Automaton` is complete over the whole alphabet through its groups of
  characters, so the complement is correct without a column for each of
  the 128 (or 1,112,064) characters. The price is a
  dead state in almost every regex's DFA, which `--stats` counts.
* Equivalence was first implemented on the lazy DFAs; it now runs on
  complete `Automaton`s so that the same code compares plain regexes and
  combined languages. Measured speed stayed about the same.
* `--to-regex` uses state elimination on the minimal DFA rather than, say,
  Brzozowski's algebraic method: it is the textbook construction and fits
  the explicit `Automaton`. Labels carry a length bound so that an
  exponentially long result is refused before it is built instead of
  exhausting memory.
* Counting uses a small big-number type of its own (`Natural`) instead of a
  crate such as `num-bigint`: counting needs only "add a multiple" and
  printing, about 60 lines, and the engine keeps using only the standard
  library.
* The exit status follows `grep` and `diff` (0 yes, 1 no, 2 error), so
  scripts can use `--equiv` directly, e.g. in an autograder.

**CLI**

* The regex is given once on the command line and test strings are read
  interactively, so one compiled automaton is reused for many inputs.
* In a terminal, two consecutive empty lines end the program, so a single
  empty line can still be tested as the empty string. Piped input ends only
  at end of input, so the program works in a pipeline and never skips part
  of a file.
