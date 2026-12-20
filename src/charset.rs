//! Sets of ASCII characters, for classes (`[a-z]`, `.`) in the extended
//! syntax

/// A set of ASCII characters: bit c is set if character c is in the set
pub type CharSet = u128;

/// Every ASCII character, what `.` matches
pub const ALL: CharSet = u128::MAX;

/// Is character `c` in `set`?
pub fn contains(set: CharSet, c: u8) -> bool {
    c < 128 && set & (1 << c) != 0
}

/// The characters of `set`, in ASCII order
pub fn chars(set: CharSet) -> impl Iterator<Item = u8> {
    (0..128u8).filter(move |&c| contains(set, c))
}

/// `set` written in the extended syntax: `.` for every character, otherwise
/// a class, `[...]` or `[^...]`, whichever is shorter. A form that would
/// have to contain the NUL character is never used: NUL cannot be passed in
/// a command-line argument. Exactly one of the two forms contains it
pub fn class_text(set: CharSet) -> String {
    if set == ALL {
        return ".".to_string();
    }
    let positive = format!("[{}]", class_body(set));
    let negated = format!("[^{}]", class_body(!set));
    if contains(set, 0) || negated.len() < positive.len() && !contains(!set, 0) {
        negated
    } else {
        positive
    }
}

/// The inside of a class: runs of three or more characters as ranges, and
/// the characters that are special inside a class escaped
fn class_body(set: CharSet) -> String {
    let chars: Vec<u8> = chars(set).collect();
    let mut text = String::new();
    let mut i = 0;
    while i < chars.len() {
        let mut end = i;
        while end + 1 < chars.len() && chars[end + 1] == chars[end] + 1 {
            end += 1;
        }
        if end - i >= 2 {
            text += &format!("{}-{}", class_char(chars[i]), class_char(chars[end]));
            i = end + 1;
        } else {
            text += &class_char(chars[i]);
            i += 1;
        }
    }
    text
}

/// A character inside a class: `]`, `\`, `^` and `-` need a backslash
fn class_char(c: u8) -> String {
    match c {
        b']' | b'\\' | b'^' | b'-' => format!("\\{}", c as char),
        _ => (c as char).to_string(),
    }
}

//grcov-excl-start

#[cfg(test)]
mod tests {
    use super::*;

    fn set(chars: &[u8]) -> CharSet {
        chars.iter().fold(0, |set, &c| set | 1 << c)
    }

    #[test]
    fn classes_are_written_short() {
        assert_eq!(class_text(ALL), ".");
        assert_eq!(class_text(set(b"ab")), "[ab]");
        let letters: Vec<u8> = (b'a'..=b'z').collect();
        assert_eq!(class_text(set(&letters)), "[a-z]");
        // everything but a and b: the negated form is shorter
        assert_eq!(class_text(!set(b"ab")), "[^ab]");
        // the printable characters: the negated form would need NUL
        let printable: Vec<u8> = (b' '..=b'~').collect();
        assert_eq!(class_text(set(&printable)), "[ -~]");
        // \ ] ^ are consecutive, so they become a range
        assert_eq!(class_text(set(b"]\\^-")), "[\\-\\\\-\\^]");
    }
}

//grcov-excl-stop
