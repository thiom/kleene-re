# User guide

`kleene-re` reads one regular expression from the command line and then
tests strings against it, one line at a time. This guide covers running the
program, the regex syntax, examples and the error messages. How the program
works inside is described in [architecture.md](./architecture.md).

## 1. Running the program

Install [Rust and Cargo](https://www.rust-lang.org/tools/install), then, in
the repository root (the directory with `Cargo.toml`):

```sh
cargo run -- 'a(b|c)*'
```

Everything after `--` goes to the program instead of to Cargo. To build an
optimised binary once and run it directly:

```sh
cargo build --release
./target/release/kleene-re 'a(b|c)*'
```

**Quoting.** Put the regex in single quotes. Without quotes the shell would
treat `|` as a pipe, `*` as a file pattern and `(` `)` as syntax. Double
quotes also work in most cases, but the shell still processes `\`, `$` and
`!` inside them.

**A regex that starts with `-`** would be read as an option. Put `--` before
it: `./target/release/kleene-re -- '-1'`, or with Cargo
`cargo run -- -- '-1'`.

| Option | Meaning |
| --- | --- |
| `-t`, `--print_tokens` | Print the regex's tokens and exit (section 5) |
| `-e`, `--equiv REGEX2` | Compare the languages of REGEX and REGEX2 and exit (section 6) |
| `-n`, `--examples N` | List the N shortest strings that REGEX accepts and exit (section 7) |
| `-g`, `--graph nfa\|dfa\|min-dfa` | Print REGEX's NFA, DFA or minimal DFA as a graph and exit (section 8) |
| `-s`, `--stats` | Print the number of states of REGEX's NFA, DFA and minimal DFA and exit (section 9) |
| `-f`, `--format dot\|mermaid` | Graph format for `--graph`; `dot` (Graphviz) is the default |
| `-a`, `--and REGEX2` | Language operation: keep only strings REGEX2 also accepts; can be repeated (section 10) |
| `-m`, `--minus REGEX2` | Language operation: leave out strings REGEX2 accepts; can be repeated (section 10) |
| `--not` | Language operation: take every string REGEX does *not* accept (section 10) |
| `-U`, `--unicode` | Strings are made of any Unicode characters, not only ASCII (section 2) |
| `--cache-limit N` | Keep at most N DFA states cached while matching (default 100000); see below |
| `--empty` | Check whether the language is empty and exit (section 10) |
| `-c`, `--count N\|all` | Count the strings of length N in the language, or all of them, and exit (section 11) |
| `-r`, `--to-regex` | Print a regex for the language and exit (section 12) |
| `-x`, `--filter` | Print the lines of stdin that are in the language, instead of `ACCEPT`/`REJECT` (section 3) |
| `-S`, `--search` | Let every regex match anywhere inside the string: `r` means "contains a match of `r`" (section 3) |
| `-E`, `--extended` | Read every regex in the extended syntax: `.`, `[a-z]`, `[^ab]`, `+`, `?`, `{n,m}` (section 2) |
| `-h`, `--help` | Show usage |
| `-V`, `--version` | Show the version |

## 2. Syntax

### Operators

| Operator | Syntax | Matches |
| --- | --- | --- |
| Concatenation | `ab` | `a` followed by `b` |
| Union | `a\|b` | `a` or `b` |
| Kleene star | `a*` | zero or more `a`s: `""`, `a`, `aa`, … |
| Group | `(ab)*` | zero or more repetitions of `ab`: `""`, `ab`, `abab`, … |

### Precedence

The star binds tightest, then concatenation, then union. Use parentheses to
group differently.

| Regex | Means | Accepts | Rejects |
| --- | --- | --- | --- |
| `ab*` | `a(b*)` | `a`, `abbb` | `abab` |
| `(ab)*` | | `""`, `abab` | `aba` |
| `ab\|c` | `(ab)\|c` | `ab`, `c` | `ac` |
| `a\|bc*` | `a\|(b(c*))` | `a`, `bccc` | `abc` |

Repeated stars are allowed and mean the same as one: `a**` = `a*`.

### The empty string

Empty parentheses `()` match the empty string, and so does an empty side of
a union: `colo(u|)r` accepts `color` and `colour`. Together with the star
this gives the other common operators:

| Usual notation | Write it as | Example |
| --- | --- | --- |
| `x?` (optional) | `(x\|)` | `colo(u\|)r` |
| `x+` (one or more) | `xx*` | `aa*` |
| `[abc]` (character class) | `(a\|b\|c)` | `(a\|b\|c)*` |

With `-E` the program also accepts these shorthands directly (next
section).

An empty regex (`''`) accepts only the empty string.

### Special characters and escaping

Only five characters are special: `|`, `*`, `(`, `)` and `\`. To match one of
them literally, put a backslash in front of it: `\*\*\*` accepts `***`, and
`a\\` accepts `a\`. A backslash in front of any other character just means
that character. A backslash at the very end of the regex is a syntax error.

### Spaces

A space is an ordinary character, wherever it is: `x y` accepts `x y` but
not `xy`, `x( |)y` accepts both `xy` and `x y`, `' a'` accepts ` a`, and
`'b *'` accepts `b`, `b ` and `b   `. Quote the regex so the shell keeps the
spaces.

### Extended syntax (`-E`)

The classic syntax above is all that formal language theory needs, but
some languages take a lot of typing in it: "any character" is a union of
128 characters. With `-E` (`--extended`) every regex on the command line,
including those given to `--equiv`, `--and` and `--minus`, may also use
these shorthands:

| Shorthand | Matches | In the classic syntax |
| --- | --- | --- |
| `.` | any character (ASCII, or Unicode with `-U`) | a union of all 128 |
| `[abc]`, `[a-z]`, `[a-z0-9_]` | one of the listed characters; `a-z` is a range | `(a\|b\|c)` |
| `[^ab]` | any character except those listed | a union of the other 126 |
| `x+` | one or more `x` | `xx*` |
| `x?` | `x` or nothing | `(x\|)` |
| `x{3}` | exactly 3 `x` | `xxx` |
| `x{2,4}` | 2 to 4 `x` | `xx(x\|)(x\|)` |
| `x{2,}` | 2 or more `x` | `xxx*` |
| `x{,2}` | at most 2 `x` | `(x\|)(x\|)` |

```
$ kleene-re -E '[a-z]+(\.[a-z]+)*@[a-z]+\.(com|org)' -n 2
"a@a.com"
"a@a.org"
```

* **They are only shorthands.** The program writes them out with the basic
  operators while it reads the regex, so the language is exactly the one
  the classic form describes: `-E 'a{2,4}' --equiv 'aa(a|)(a|)'` prints
  `EQUIVALENT`.
* **`.` and `[^…]` mean every character of the alphabet,** control
  characters included (every ASCII character, or with `-U` every Unicode
  character): the same alphabet `--not` uses, so `-E '.*'` is the
  complement of the empty language.
* **Postfix operators bind like `*`** and can follow each other:
  `ab+` is `a(b+)`, and `a{2}{3}` is six `a`s.
* **Escaping.** With `-E`, `.`, `[`, `]`, `+`, `?`, `{` and `}` are special
  too; write `\.`, `\[`, `\+` and so on for the characters themselves.
  Inside a class only `]`, `\`, `^` and `-` are special: `]` is a character
  when it comes first (`[]a]`), `^` when it does not come first, and `-` at
  the start or end (`[a-]`); `\` escapes any of them.
* **Without `-E` nothing changes:** `a.b+` matches the four characters
  `a.b+`, as before.
* `-t` shows the tokens of an extended regex, with a class as one token:
  `Token(Class, [^a-c])`, `Token(Repeat, {2,5})`.

### Unicode (`-U`)

By default the alphabet is ASCII: regexes and strings may only contain the
128 ASCII characters. With `-U` (`--unicode`) they may contain any Unicode
character, and everything that ranges over "all characters" ranges over
all 1,112,064 of them:

```
$ printf 'äiti\naiti\n' | kleene-re -U 'äiti'
ACCEPT
REJECT

$ kleene-re -U -E '[α-ω]+' -n 3
"α"
"β"
"γ"

$ kleene-re -U -E '.' --count 1
1112064

$ kleene-re -U -E 'ä' --not --to-regex
(([^ä]|ä.).*)?
```

* **A character is one symbol**, whatever its size in UTF-8: `.` matches
  `ä` and `日`, and `--count` counts characters, not bytes.
* **`.`, `[^…]` and `--not` take all of Unicode,** so `-U 'a' --not
  --count 1` is 1,112,063 instead of 127. That is why ASCII stays the
  default: over Unicode almost every complement has astronomically many
  strings.
* **Listing** (`-n`) shows printable ASCII first, then the other characters
  that are not control characters, then control characters.
* **Lines that are not valid UTF-8** are not strings: they get the message
  `The string must be valid UTF-8. Try again`, and `--filter` leaves them
  out.
* Characters are compared exactly as they are: there is no case folding
  and no Unicode normalisation, so `é` written as one character and as `e`
  plus a combining accent are different strings.
* `-U` combines with every other option, `-E` and `-S` included.

### Limits

* Only ASCII characters are allowed, in the regex and in the test strings,
  unless `-U` is given.
* Parentheses can be nested at most 200 levels deep. The length of the regex
  is not limited.
* The program builds the DFA it matches with as the input needs it, and
  keeps what it has built. It keeps at most 100,000 states
  (`--cache-limit`); when that is full it starts over. Answers are never
  affected, only speed: only regexes like "the 18th character from the end
  is `a`", whose DFA has hundreds of thousands of states, ever reach the
  limit. A smaller limit uses less memory and runs slower on such regexes.
* With `-E`, a count in `{n,m}` is at most 1000, and the regex written out
  may have at most 10,000 characters and classes: `(a{1000}){10}` is
  allowed, `(a{1000}){11}` is not.

## 3. Testing strings

After the regex is compiled, the program asks for strings. Type one and
press Enter; the answer is `ACCEPT` or `REJECT`. In a terminal it looks like
this:

```
$ cargo run -q -- 'a(b|c)*'
Regex read successfully

Give a string (two consecutive empty strings will exit the program)
Regular expression is: a(b|c)*
a
ACCEPT

Give a string (two consecutive empty strings will exit the program)
Regular expression is: a(b|c)*
b
REJECT

Give a string (two consecutive empty strings will exit the program)
Regular expression is: a(b|c)*
abcb
ACCEPT
```

* **The whole string must match.** `a(b|c)*` rejects `xab` and `abd`, even
  though they contain a match. To search inside the string instead, use
  `-S` (below).
* **Everything on the line counts**, including spaces at the start and end.
* **The empty string can be tested:** press Enter on an empty line and the
  program answers for `""`.
* **Quitting:** two empty lines in a row end the program, and so does Ctrl-D
  (end of input) at the start of a line.
* A string with non-ASCII characters is not tested: the program prints a
  message and asks for the next string (with `-U` they are fine).

Strings can also be piped in, one per line:

```sh
printf 'a\nabc\nb\n' | ./target/release/kleene-re 'a(b|c)*'
```

This prints only the answers, one per line:

```
ACCEPT
ACCEPT
REJECT
```

The start-up line and the prompts are only shown in a terminal, so the
output can be used directly by other programs. The program ends with the
input. With piped input, empty lines don't end the
program: every line, including empty ones, is tested, so a file of test
strings is always read to the end. A last line without a newline is tested
too.

### Filtering lines

With `-x` (`--filter`) the program prints the input lines that are in the
language, unchanged, and leaves out the rest, like `grep -x` (`-x` because
the whole line must match there too):

```
$ printf 'a\nabc\nb\n\nabd\n' | kleene-re 'a(b|c)*' --filter
a
abc
```

* **The exit status** is 0 if at least one line was printed and 1 if none
  was, as with `grep`, so a script can ask whether a file has any matching
  line with `if kleene-re 'a(b|c)*' -x < file > /dev/null; then …`.
* **`--not` inverts the filter**, like `grep -v`: `kleene-re 'a(b|c)*' --not
  -x` prints `b`, the empty line and `abd`. `--and` and `--minus` work too,
  so several conditions can be checked in one pass.
* **Lines with non-ASCII characters** are not in any language (not even a
  complement, which is taken over ASCII strings), so they are left out
  without a warning.
* Lines are printed exactly as they were read, including a `\r\n` ending.
  There are no prompts, and empty lines never end the input, even in a
  terminal: the program reads until Ctrl-D.

### Searching inside lines (`-S`)

With `-S` (`--search`) a regex matches a string if **some part** of the
string matches it, like `grep` without `-x`. Formally, the regex r is read
as `.*r.*` (Σ*rΣ*), the language of strings that contain a match of r:

```
$ printf 'xxabyy\nab\nba\n' | kleene-re -S ab
ACCEPT
ACCEPT
REJECT
```

Together with `--filter` this is a small `grep`:

```
$ printf 'the cat\ndog\ncatalog\n' | kleene-re -S cat -x
the cat
catalog
```

* **`-S` applies to every regex** on the command line, like `-E`: with
  `--and` and `--minus` several conditions can be checked at once, and
  `--not` inverts the search like `grep -v`. `kleene-re -S foo --minus bar
  -x` prints the lines that contain `foo` but not `bar`.
* **A whole-string condition can then not be added** with `--and`, since
  it is searched too: `-S ab --and '(a|b)*'` is just "contains `ab`",
  because every string contains a match of `(a|b)*` (the empty string).
  For a mix, leave out `-S` and write `.*` yourself with `-E`:
  `kleene-re -E '.*ab.*' --and '[ab]*'`.
* **Every mode works on the searched language:** `-S ab -c 3` counts the
  strings of length 3 that contain `ab` (256), `-S ab --equiv …` compares
  "contains" languages, and `--graph dfa` draws the searching automaton.
* A regex that accepts the empty string, such as `a*`, matches every
  string with `-S`.
* The program answers whether there is a match, not where. There are no
  match positions.

## 4. Examples

| Regex | Language | Accepts | Rejects |
| --- | --- | --- | --- |
| `(a\|b)(a\|b)*` | non-empty strings of `a`s and `b`s | `b`, `abba` | `""`, `abc` |
| `(0\|1)*1` | binary strings that end in `1` | `1`, `0101` | `10`, `""` |
| `(a\|b)*abb` | strings of `a`s and `b`s that end in `abb` | `abb`, `babb` | `ab` |
| `Hello( world\|)!` | exactly two strings | `Hello!`, `Hello world!` | `Hello` |
| `\*\*\*` | exactly `***` | `***` | `*` |

Integers without leading zeros:

```
(0|(-|)(1|2|3|4|5|6|7|8|9)(0|1|2|3|4|5|6|7|8|9)*)
```

accepts `100`, `-9999991` and `0`, and rejects `-0`, `09`, `000001` and
`0.1`.

## 5. Printing tokens

`-t` prints the tokens the scanner produces and exits without testing any
strings. It is mainly useful for seeing how escapes are read:

```
$ cargo run -q -- 'a(b|c)*' -t
Token(Char, a)
Token(LeftParen, ()
Token(Char, b)
Token(Union, |)
Token(Char, c)
Token(RightParen, ))
Token(Star, *)
```

## 6. Comparing two regexes

`--equiv` checks whether two regexes describe the same language, without
reading any strings:

```
$ kleene-re 'a*' --equiv 'a**'
EQUIVALENT

$ kleene-re 'ab|c' --equiv 'a(b|c)'
NOT EQUIVALENT
"c" is accepted by REGEX but not by REGEX2
```

If they differ, the program shows the **shortest** string that only one of
them accepts (the first in ASCII order, if several strings of that length
differ). The empty string is shown as `""`. The exit status tells the result
to scripts: 0 equivalent, 1 not equivalent, 2 error.

This is handy for checking an answer to an exercise against a reference
solution: `kleene-re 'my answer' --equiv 'reference'` either confirms it or
gives a string that shows the mistake.

The check is exact. It can be slow for regexes whose automata are very
large, such as "the 16th character from the end is `a`"
(`(a|b)*a(a|b)(a|b)…`), which takes a couple of seconds.

## 7. Listing strings of the language

`--examples N` shows the N shortest strings that the regex accepts, which is
a quick way to see whether a regex means what you think:

```
$ kleene-re '(0|1)*1' --examples 5
"1"
"01"
"11"
"001"
"011"
```

The strings come shortest first, and in ASCII order among strings of the
same length. Each is quoted, so the empty string shows as `""` and spaces
are visible. If the language has fewer than N strings, all of them are
listed: `kleene-re 'colo(u|)r' -n 10` prints just `"color"` and `"colour"`.

Long strings are no problem: `(a|b)*` followed by 30 `a`s lists its first
string, 30 characters long, immediately. As with `--equiv`, regexes with
very large automata, such as "the 16th character from the end is `a`", take
a moment (about a second).

## 8. Drawing the automata

`--graph` prints one of the automata the program builds from the regex:

* `--graph nfa`: the NFA from Thompson's construction, with its
  ε-transitions (labelled `ε`), exactly as it is built from the syntax tree.
* `--graph dfa`: the DFA that matching uses. The dead state is left out, so
  a character with no arrow means the string is rejected. This DFA is not
  minimised: states that behave the same may still be separate.
* `--graph min-dfa`: the minimal DFA, with the fewest states possible for
  the language. It is unique: two regexes for the same language (using the
  same characters) give exactly the same drawing, state numbers included.

States are numbered from 0, which is the start (marked with an arrow from
nowhere); accepting states are double circles. Each arrow lists every
character that makes that move, with runs such as `a-z` shortened and a
space shown as `␣`.

The output is a graph description, in one of two formats (`--format`):

* `dot` (default): [Graphviz](https://graphviz.org). Turn it into a picture
  with `kleene-re 'a(b|c)*' --graph dfa | dot -Tsvg > dfa.svg` (or `-Tpng`).
* `mermaid`: [Mermaid](https://mermaid.js.org). Paste it into a
  ` ```mermaid ` block in Markdown; GitHub, GitLab and many editors draw it
  directly.

For example, `kleene-re 'a(b|c)*' --graph dfa --format mermaid` prints the
following, shown here as Mermaid draws it:

```mermaid
flowchart LR
    start[" "]
    s0((0))
    s1(((1)))
    s2(((2)))
    s3(((3)))
    start --> s0
    s0 -->|"a"| s1
    s1 -->|"b"| s2
    s1 -->|"c"| s3
    s2 -->|"b"| s2
    s2 -->|"c"| s3
    s3 -->|"b"| s2
    s3 -->|"c"| s3
    classDef hidden fill:none,stroke:none
    class start hidden
```

## 9. Automaton sizes

`--stats` prints how many states each automaton has:

```
$ kleene-re '(a|b)*abb' --stats
NFA:          12
DFA:          6 (1 dead)
minimal DFA:  5 (1 dead)
```

The DFAs are complete over all ASCII characters, so a character that
cannot appear leads to a **dead state**, from which nothing is accepted;
the counts include it and mark it. Without the dead state, the minimal DFA
for `(a|b)*abb` is the classic four-state example from compiler textbooks;
`--graph min-dfa` draws it (drawings leave the dead state out).

Some languages need large automata whatever the regex: "the n-th character
from the end is `a`", `(a|b)*a(a|b)…(a|b)`, has a minimal DFA of 2ⁿ live
states. For n = 16 that is 65,536 (plus the dead state), which `--stats`
computes in about a second and a half.

## 10. Combining languages

Regular languages can be intersected, complemented and subtracted, and the
result is again a regular language. Three options build such a language out
of REGEX and other regexes:

| Option | Language |
| --- | --- |
| `--and R2` | strings that REGEX **and** R2 both accept (intersection) |
| `--minus R2` | strings that REGEX accepts but R2 does **not** (difference) |
| `--not` | every ASCII string that REGEX does **not** accept (complement) |

The language is REGEX (complemented first if `--not` is given), intersected
with every `--and`, minus every `--minus`; `--and` and `--minus` can be
repeated, in any order. **Every other mode then works on this language**:
testing strings, `--examples`, `--equiv`, `--stats`, `--count`,
`--to-regex` and `--graph dfa` or `min-dfa`. (`--graph nfa` is not available, since a combined language is
built directly as a DFA.)

Strings of `a`s and `b`s without `aa`, and a check that a regex for them is
right:

```
$ kleene-re '(a|b)*' --minus '(a|b)*aa(a|b)*' --examples 6
""
"a"
"b"
"ab"
"ba"
"bb"

$ kleene-re '(a|b)*' --minus '(a|b)*aa(a|b)*' --equiv '(b|ab)*(a|)'
EQUIVALENT
```

Strings that contain both an `a` and a `c`:

```
$ kleene-re '(a|b|c)*' --and '(a|b|c)*a(a|b|c)*' --and '(a|b|c)*c(a|b|c)*' -n 2
"ac"
"ca"
```

**The complement is taken over all ASCII strings** (all Unicode strings
with `-U`), since those are what the program reads. `--not` on `a*` therefore contains `b`, `%`, a space and
so on; the drawings label all characters that the regexes do not mention
with `other`. When strings are listed, printable characters come first (in
ASCII order) and control characters after them, so the list does not start
with invisible characters:

```
$ kleene-re 'a*' --not -n 3
" "
"!"
"\""
```

### Is the language empty?

`--empty` prints `EMPTY` (exit status 0), or `NOT EMPTY` and the shortest
string of the language (exit status 1). With an intersection it answers
"can these patterns ever match the same string?":

```
$ kleene-re 'a(b|c)*' --and '(b|c)*a' --empty
NOT EMPTY
"a" is in the language

$ kleene-re 'ab*' --and 'b*a' --minus 'a' --empty
EMPTY
```

## 11. Counting strings

`--count N` prints how many strings of exactly N characters the language
has, and `--count all` how many it has in total (or `infinite`):

```
$ kleene-re '(a|b)*' --count 10
1024

$ kleene-re 'colo(u|)r' --count all
2

$ kleene-re 'a*' --count all
infinite
```

The numbers are exact, however large: `kleene-re '(a|b)*' --count 100`
prints all 31 digits of 2¹⁰⁰. Counting works on combined languages too,
which gives some classic results. Strings of `a`s and `b`s without `aa`
are counted by the Fibonacci numbers:

```
$ kleene-re '(a|b)*' --minus '(a|b)*aa(a|b)*' --count 20
17711
```

Every ASCII character counts, as everywhere else: `kleene-re 'a*' --not
--count 2` is 16383, which is all 128² two-character strings except `aa`.

Counting up to a few thousand characters is instant. Very long lengths
take longer because the numbers themselves get long: length 100,000 for a
complement (a 210,000-digit number) takes about 15 seconds.

## 12. Writing a regex for the language

`--to-regex` goes the other way: from the automaton back to a regex. That
is most useful for a combined language, which then gets a single regex of
its own:

```
$ kleene-re '(a|b)*' --minus '(a|b)*aa(a|b)*' --to-regex
(b|ab)*(a|)

$ kleene-re '(aa)*b*' --and '(a|b)*b' --to-regex
(aa)*bb*
```

The result always describes exactly the same language (you can check it
with `--equiv`), but it is not always the shortest or the one a person would
write: `colo(u|)r` comes back as `colo(r|ur)`, and for some languages the
regex gets very long; `(a|b)*abb` comes back as
`b*a(a|ba)*bb((a|bb*a)(a|ba)*bb)*`.

With `-E` the regex is written in the extended syntax, with classes, `?`
and `+`, which is shorter and can say more:

```
$ kleene-re -E '[a-z]*' --minus '.*q.*' -r
[a-pr-z]*

$ kleene-re -E 'a*' --not -r
a*[^a].*
```

There are three cases where no regex is printed:

* **The language is empty.** The syntax has no regex for "no strings".
* **Without `-E`: the language uses characters that none of the regexes
  mention**, as most complements (`--not`) do: writing "any other
  character" out would take a union of up to 128 characters, control
  characters included. With `-E` this is no problem: `[^…]` and `.` write
  them.
* **The regex would be longer than a million characters.** Some languages
  have no short regex at all. For "the n-th character from the end is `a`"
  the regex grows about 30-fold with each step of n: n = 5 already gives
  142,677 characters, and from n = 6 on `--to-regex` refuses.
  `--graph min-dfa` shows the automaton instead. For very large automata
  (tens of thousands of states) it can take a while, up to about 20
  seconds, before the program finds this out.

## 13. Error messages

| Message | Cause |
| --- | --- |
| `Parsing error at position N: '(' is never closed` | A `(` without a matching `)`; N is the position of that `(` |
| `Parsing error at position N: ')' has no matching '('` | A `)` without a `(` before it |
| `Parsing error at position N: '*' has nothing to repeat` | A `*` at the start of the regex, of a group or of a union side: `*a`, `(*)`, `a\|*`; with `-E` also `+`, `?` and `{n,m}` |
| `Parsing error at position N: '[' is never closed` | With `-E`: a class without its `]` |
| `Parsing error at position N: ']' has no matching '['` (or `'}' … '{'`) | With `-E`: a `]` or `}` on its own; write `\]` or `\}` for the character |
| `Parsing error at position N: '{' must start a count: …` | With `-E`: a `{` that is not followed by `n}`, `n,}`, `n,m}` or `,m}` |
| `Parsing error at position N: a count can be at most 1000` | With `-E`: a larger number in `{n,m}` |
| `Parsing error at position N: in {n,m} n must not be larger than m` | With `-E`: e.g. `a{5,2}` |
| `Parsing error at position N: a range in a class must go from the smaller character to the larger` | With `-E`: e.g. `[z-a]` |
| `Parsing error at position N: written out, the regex would have over 10000 positions …` | With `-E`: counts that multiply to too large a regex, e.g. `(a{1000}){11}` |
| `Parsing error at position N: '\' at the end of the regex has nothing to escape` | A single `\` at the very end |
| `Regular expression is nested too deeply (maximum 200 levels of parentheses).` | More than 200 nested parentheses |
| `Regular expression must contain valid ASCII characters only (-U allows Unicode).` | The regex has a non-ASCII character such as `ä`; add `-U` |
| `The string must contain valid ASCII characters only. Try again` | A test string has a non-ASCII character, or bytes that are not valid UTF-8; the program goes on to the next string |
| `The string must be valid UTF-8. Try again` | With `-U`: a test string's bytes are not valid UTF-8 |
| `error: Found argument '-1' which wasn't expected, …` | The regex starts with `-`; put `--` before it (section 1) |
| `REGEX2: …`, `--and: …`, `--minus: …` | Any of the regex errors above, in the regex given to that option |
| `--graph nfa is not available with --and, --minus or --not: …` | A combined language has no NFA; use `--graph dfa` |
| `The language is empty, and the regex syntax has no expression …` | `--to-regex` on an empty language |
| `The language contains characters that none of the regexes mention …` | `--to-regex` without `-E` on a language that needs "any other character", e.g. from `--not`; add `-E` |
| `The regex would be longer than 1000000 characters: …` | `--to-regex` on a language whose regex would be too long (section 12) |
| `--count needs a length or 'all', not '…'` | `--count` was given something other than a whole number ≥ 0 or `all` |
| `--examples needs a number of strings, not '…'` | `--examples` was given something other than a whole number ≥ 0 |
| `--cache-limit needs a number of states, not '…'` | `--cache-limit` was given something other than a whole number ≥ 0 |

Positions count characters from 1. A parsing error also shows the regex
with a `^` under the position (for a long regex, the part around it):

```
$ kleene-re 'a|*b'
Parsing error at position 3: '*' has nothing to repeat
  a|*b
    ^
```

All messages are printed to stderr, so stdout only ever contains answers
(and, in a terminal, the prompts). After an error in a regex or in the
options, the program exits with exit code 2; a bad test string only skips
that string.
