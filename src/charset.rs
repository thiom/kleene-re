//! Alphabets and sets of characters: the classes of the extended syntax
//! (`[a-z]`, `.`), and the groups of characters an automaton cannot tell
//! apart

/// The characters strings are made of: the universe that `.`, `[^...]` and
/// `--not` are taken over
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Alphabet {
    /// The 128 ASCII characters
    #[default]
    Ascii,
    /// Every Unicode character (scalar value): 1,112,064 of them
    Unicode,
}

impl Alphabet {
    /// Is `c` a character of this alphabet?
    pub fn contains(self, c: char) -> bool {
        self == Alphabet::Unicode || c.is_ascii()
    }

    /// Are all characters of `text` in this alphabet?
    pub fn allows(self, text: &str) -> bool {
        self == Alphabet::Unicode || text.is_ascii()
    }
}

/// A set of characters, as sorted ranges.
///
/// Characters are stored by their index among all Unicode scalar values:
/// the surrogates U+D800..U+DFFF, which are not characters, are left out of
/// the numbering, so every range is a run of real characters and the size
/// of a set is the sum of its range lengths
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CharSet {
    /// Disjoint, sorted, not touching: (first, last) indices, inclusive
    ranges: Vec<(u32, u32)>,
}

/// The index of a character (see `CharSet`)
fn index(c: char) -> u32 {
    let c = c as u32;
    if c < 0xD800 {
        c
    } else {
        c - 0x800
    }
}

/// The character with an index
fn character(i: u32) -> char {
    let c = if i < 0xD800 { i } else { i + 0x800 };
    char::from_u32(c).expect("an index is a character")
}

impl CharSet {
    /// No characters
    pub fn empty() -> Self {
        CharSet::default()
    }

    /// The single character `c`
    pub fn single(c: char) -> Self {
        CharSet::range(c, c)
    }

    /// The characters from `first` to `last` (none if `last < first`)
    pub fn range(first: char, last: char) -> Self {
        if last < first {
            return CharSet::empty();
        }
        CharSet {
            ranges: vec![(index(first), index(last))],
        }
    }

    /// Every character of `alphabet`
    pub fn all(alphabet: Alphabet) -> Self {
        match alphabet {
            Alphabet::Ascii => CharSet::range('\0', '\x7f'),
            Alphabet::Unicode => CharSet::range('\0', char::MAX),
        }
    }

    /// Builds a set from ranges that may overlap or come in any order
    fn from_ranges(mut ranges: Vec<(u32, u32)>) -> Self {
        ranges.sort_unstable();
        let mut merged: Vec<(u32, u32)> = Vec::with_capacity(ranges.len());
        for (first, last) in ranges {
            match merged.last_mut() {
                Some(previous) if first <= previous.1.saturating_add(1) => {
                    previous.1 = previous.1.max(last)
                }
                _ => merged.push((first, last)),
            }
        }
        CharSet { ranges: merged }
    }

    /// The characters in either set
    pub fn union(&self, other: &CharSet) -> CharSet {
        CharSet::from_ranges(self.ranges.iter().chain(&other.ranges).copied().collect())
    }

    /// The characters in both sets
    pub fn intersection(&self, other: &CharSet) -> CharSet {
        let (mut i, mut j) = (0, 0);
        let mut ranges = Vec::new();
        while i < self.ranges.len() && j < other.ranges.len() {
            let (a, b) = (self.ranges[i], other.ranges[j]);
            let (first, last) = (a.0.max(b.0), a.1.min(b.1));
            if first <= last {
                ranges.push((first, last));
            }
            if a.1 < b.1 {
                i += 1;
            } else {
                j += 1;
            }
        }
        CharSet { ranges }
    }

    /// The characters of `alphabet` that are not in this set
    pub fn complement(&self, alphabet: Alphabet) -> CharSet {
        let mut ranges = Vec::new();
        let mut next = 0;
        for &(first, last) in &self.ranges {
            if first > next {
                ranges.push((next, first - 1));
            }
            next = last + 1;
        }
        let end = index(match alphabet {
            Alphabet::Ascii => '\x7f',
            Alphabet::Unicode => char::MAX,
        });
        if next <= end {
            ranges.push((next, end));
        }
        CharSet { ranges }.intersection(&CharSet::all(alphabet))
    }

    /// The characters in this set but not in `other`
    pub fn difference(&self, other: &CharSet) -> CharSet {
        self.intersection(&other.complement(Alphabet::Unicode))
    }

    /// Is `c` in the set?
    pub fn contains(&self, c: char) -> bool {
        let i = index(c);
        // the first range that ends at or after i
        let at = self.ranges.partition_point(|&(_, last)| last < i);
        at < self.ranges.len() && self.ranges[at].0 <= i
    }

    /// How many characters the set has
    pub fn len(&self) -> u64 {
        self.ranges
            .iter()
            .map(|&(first, last)| (last - first) as u64 + 1)
            .sum()
    }

    /// Has the set no characters?
    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    /// The smallest character
    pub fn first(&self) -> Option<char> {
        self.ranges.first().map(|&(first, _)| character(first))
    }

    /// The runs of consecutive characters, as (first, last)
    pub fn ranges(&self) -> impl Iterator<Item = (char, char)> + '_ {
        self.ranges
            .iter()
            .map(|&(first, last)| (character(first), character(last)))
    }

    /// The characters, in order. A set may have a million characters, so
    /// only use this where the set is known to be small or where the
    /// caller stops early
    pub fn chars(&self) -> impl Iterator<Item = char> + '_ {
        self.ranges
            .iter()
            .flat_map(|&(first, last)| (first..=last).map(character))
    }

    /// The runs of the set in display order (see `DISPLAY_ORDER`)
    pub(crate) fn display_ranges(&self) -> Vec<(char, char)> {
        DISPLAY_ORDER
            .iter()
            .flat_map(|&(first, last)| {
                self.intersection(&CharSet::range(first, last))
                    .ranges()
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// The first character in display order
    pub(crate) fn first_in_display_order(&self) -> Option<char> {
        self.display_ranges().first().map(|&(first, _)| first)
    }

    /// The characters in display order, lazily
    #[cfg(test)]
    pub(crate) fn chars_in_display_order(&self) -> impl Iterator<Item = char> {
        self.display_ranges()
            .into_iter()
            .flat_map(|(first, last)| (index(first)..=index(last)).map(character))
    }
}

/// The character after `c`, skipping the surrogates
pub(crate) fn next_char(c: char) -> Option<char> {
    let i = index(c) + 1;
    (i <= index(char::MAX)).then(|| character(i))
}

/// The order in which characters are tried and listed: printable ASCII
/// (space to `~`) first, then the other characters that are not control
/// characters, then the control characters. Plain code point order would
/// start every list of a complement with a NUL character
const DISPLAY_ORDER: [(char, char); 6] = [
    (' ', '~'),
    ('\u{a0}', '\u{d7ff}'),
    ('\u{e000}', char::MAX),
    ('\0', '\x1f'),
    ('\x7f', '\x7f'),
    ('\u{80}', '\u{9f}'),
];

/// The position of `c` in display order: sorting by this key gives the
/// order of `DISPLAY_ORDER`
pub(crate) fn display_key(c: char) -> (usize, char) {
    let group = DISPLAY_ORDER
        .iter()
        .position(|&(first, last)| first <= c && c <= last)
        .expect("every character is in some group");
    (group, c)
}

/// `set` written in the extended syntax: `.` for every character of
/// `alphabet`, otherwise a class, `[...]` or `[^...]`, whichever is
/// shorter. A form that would have to contain the NUL character is never
/// used: NUL cannot be passed in a command-line argument. Exactly one of
/// the two forms contains it
pub fn class_text(set: &CharSet, alphabet: Alphabet) -> String {
    if *set == CharSet::all(alphabet) {
        return ".".to_string();
    }
    let complement = set.complement(alphabet);
    let positive = format!("[{}]", class_body(set));
    let negated = format!("[^{}]", class_body(&complement));
    let shorter = negated.chars().count() < positive.chars().count();
    if set.contains('\0') || shorter && !complement.contains('\0') {
        negated
    } else {
        positive
    }
}

/// The inside of a class: runs of three or more characters as ranges, and
/// the characters that are special inside a class escaped
fn class_body(set: &CharSet) -> String {
    let mut text = String::new();
    for (first, last) in set.ranges() {
        let length = index(last) - index(first) + 1;
        if length >= 3 {
            text += &format!("{}-{}", class_char(first), class_char(last));
        } else {
            for c in (index(first)..=index(last)).map(character) {
                text += &class_char(c);
            }
        }
    }
    text
}

/// A character inside a class: `]`, `\`, `^` and `-` need a backslash
fn class_char(c: char) -> String {
    match c {
        ']' | '\\' | '^' | '-' => format!("\\{}", c),
        _ => c.to_string(),
    }
}

/// Splits `alphabet` into groups of characters that every set in `sets`
/// contains together or not at all: characters in one group behave the same
/// in a regex whose characters and classes are `sets`, so an automaton
/// needs one column per group, not per character.
///
/// The groups come sorted by their first character, except that the
/// "other" group comes last: the group with NUL, unless another group is
/// larger. In the classic syntax that is every character the regex does
/// not mention (NUL cannot be typed in an argument); for `a.*` it is
/// everything but `a`
pub(crate) fn groups(sets: &[CharSet], alphabet: Alphabet) -> Vec<CharSet> {
    let mut sets: Vec<&CharSet> = sets.iter().collect();
    sets.sort();
    sets.dedup();
    // Single characters are the common case (a regex can have thousands of
    // different ones): they become groups of their own at the end, which
    // is the same as splitting by each of them in turn
    let (singles, classes): (Vec<&CharSet>, Vec<&CharSet>) =
        sets.into_iter().partition(|set| set.len() == 1);
    let mut groups = vec![CharSet::all(alphabet)];
    for set in classes {
        groups = groups
            .into_iter()
            .flat_map(|group| [group.intersection(set), group.difference(set)])
            .filter(|group| !group.is_empty())
            .collect();
    }
    let singles: Vec<CharSet> = singles
        .into_iter()
        .filter(|set| set.first().is_some_and(|c| alphabet.contains(c)))
        .cloned()
        .collect();
    let all_singles = singles
        .iter()
        .fold(CharSet::empty(), |union, set| union.union(set));
    let mut groups: Vec<CharSet> = groups
        .into_iter()
        .map(|group| group.difference(&all_singles))
        .filter(|group| !group.is_empty())
        .chain(singles)
        .collect();
    groups.sort_by_key(|group| group.first());
    let with_nul = groups.iter().position(|group| group.contains('\0'));
    let largest = (0..groups.len()).max_by_key(|&g| (groups[g].len(), std::cmp::Reverse(g)));
    let other = match (with_nul, largest) {
        (Some(nul), Some(large)) if groups[large].len() > groups[nul].len() => large,
        (Some(nul), _) => nul,
        (None, large) => large.expect("an alphabet is not empty"),
    };
    let other = groups.remove(other);
    groups.push(other);
    groups
}

//grcov-excl-start

#[cfg(test)]
mod tests {
    use super::*;

    fn set(chars: &str) -> CharSet {
        chars
            .chars()
            .fold(CharSet::empty(), |set, c| set.union(&CharSet::single(c)))
    }

    #[test]
    fn set_operations() {
        let ab = set("ab");
        assert!(ab.contains('a') && !ab.contains('c'));
        assert_eq!(ab.len(), 2);
        assert_eq!(set("abc"), CharSet::range('a', 'c'));
        assert_eq!(ab.union(&set("c")), CharSet::range('a', 'c'));
        assert_eq!(CharSet::range('a', 'z').intersection(&set("x9")), set("x"));
        assert_eq!(CharSet::range('a', 'c').difference(&set("b")), set("ac"));
        assert_eq!(CharSet::all(Alphabet::Ascii).len(), 128);
        assert_eq!(CharSet::all(Alphabet::Unicode).len(), 1_112_064);
        assert_eq!(set("a").complement(Alphabet::Ascii).len(), 127);
        assert_eq!(set("ä").complement(Alphabet::Ascii).len(), 128);
        assert!(CharSet::range('z', 'a').is_empty());
    }

    #[test]
    fn surrogates_are_not_characters() {
        // U+D7FF and U+E000 are neighbours: there are no characters between
        let around = CharSet::range('\u{d7ff}', '\u{e000}');
        assert_eq!(around.len(), 2);
        assert_eq!(around.chars().collect::<Vec<_>>(), ['\u{d7ff}', '\u{e000}']);
    }

    #[test]
    fn display_order() {
        let chars: Vec<char> = set("\0a~ä\u{85}").chars_in_display_order().collect();
        assert_eq!(chars, ['a', '~', 'ä', '\0', '\u{85}']);
        assert!(display_key(' ') < display_key('\0'));
    }

    #[test]
    fn classes_are_written_short() {
        let ascii = Alphabet::Ascii;
        assert_eq!(class_text(&CharSet::all(ascii), ascii), ".");
        assert_eq!(class_text(&set("ab"), ascii), "[ab]");
        assert_eq!(class_text(&CharSet::range('a', 'z'), ascii), "[a-z]");
        // everything but a and b: the negated form is shorter
        assert_eq!(class_text(&set("ab").complement(ascii), ascii), "[^ab]");
        // the printable characters: the negated form would need NUL
        assert_eq!(class_text(&CharSet::range(' ', '~'), ascii), "[ -~]");
        // \ ] ^ are consecutive, so they become a range
        assert_eq!(class_text(&set("]\\^-"), ascii), "[\\-\\\\-\\^]");
        // the same set is "everything" in one alphabet and not in the other
        let unicode = Alphabet::Unicode;
        assert_eq!(class_text(&CharSet::all(unicode), unicode), ".");
        assert_eq!(class_text(&set("ä").complement(unicode), unicode), "[^ä]");
        // all of ASCII, within Unicode: listing it would need NUL, so it is
        // written as "not the characters after ASCII"
        assert_eq!(
            class_text(&CharSet::all(ascii), unicode),
            "[^\u{80}-\u{10ffff}]"
        );
    }

    #[test]
    fn groups_of_characters_that_behave_the_same() {
        let ascii = Alphabet::Ascii;
        // classic: one group per character, and the rest last
        let g = groups(&[set("b"), set("a"), set("b")], ascii);
        assert_eq!(g[..2], [set("a"), set("b")]);
        assert_eq!(g[2], set("ab").complement(ascii));
        // . tells no characters apart
        let g = groups(&[set("a"), CharSet::all(ascii)], ascii);
        assert_eq!(g, [set("a"), set("a").complement(ascii)]);
        // the printable characters outnumber the control characters, so
        // the printable ones are the "other" group
        let g = groups(&[CharSet::range(' ', '~')], ascii);
        assert_eq!(g.last(), Some(&CharSet::range(' ', '~')));
        // classes overlap: [a-c] and [b-d] give a, b-c, d and the rest
        let g = groups(&[CharSet::range('a', 'c'), CharSet::range('b', 'd')], ascii);
        assert_eq!(g.len(), 4);
        // Unicode: the rest is a million characters, still one group
        let g = groups(&[set("ä")], Alphabet::Unicode);
        assert_eq!(g.len(), 2);
        assert_eq!(g[1].len(), 1_112_063);
    }
}

//grcov-excl-stop
