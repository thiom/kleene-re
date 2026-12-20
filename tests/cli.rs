use assert_cmd::Command;
use predicates::prelude::*;

fn cli() -> Command {
    Command::cargo_bin("kleene-re").unwrap()
}

#[test]
fn trailing_backslash_is_a_parse_error() {
    cli()
        .arg("a\\")
        .assert()
        .success()
        .stdout(predicate::str::contains("Parsing error"))
        .stderr(predicate::str::contains("panicked").not());
}

#[test]
fn lone_backslash_is_a_parse_error() {
    cli()
        .arg("\\")
        .assert()
        .success()
        .stdout(predicate::str::contains("Parsing error"))
        .stderr(predicate::str::contains("panicked").not());
}

#[test]
fn escaped_backslash_matches_a_backslash() {
    cli()
        .arg("a\\\\")
        .write_stdin("a\\\n\n\n")
        .assert()
        .success()
        .stdout(predicate::str::contains("Regex read successfully"))
        .stdout(predicate::str::contains("ACCEPT"));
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
        .stdout(predicate::str::contains(
            "The string must contain valid ASCII characters only. Try again",
        ))
        // the next string after the non-ASCII one is still matched
        .stdout(predicate::str::contains("ACCEPT"))
        .stderr(predicate::str::contains("panicked").not());
}
