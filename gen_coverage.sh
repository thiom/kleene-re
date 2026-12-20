#!/bin/bash
# Builds with coverage instrumentation, runs all tests (unit and end-to-end)
# and writes an HTML report to coverage/. Needs grcov
# (cargo install grcov) and the llvm-tools component
# (rustup component add llvm-tools-preview).
set -euo pipefail
cd "$(dirname "$0")"

# A separate target directory, so the normal build in target/ is kept
build_dir=target/coverage
profiles="$PWD/$build_dir/profraw"
rm -rf "$build_dir" coverage/
mkdir -p "$profiles"

export CARGO_TARGET_DIR="$build_dir"
export RUSTFLAGS="-Cinstrument-coverage"
# Absolute path: the end-to-end tests run the binary, which writes its own
# profile wherever this points
export LLVM_PROFILE_FILE="$profiles/cov-%p-%m.profraw"
cargo build
cargo test

# Test modules are left out: everything from a top-level #[cfg(test)] to
# the closing brace of the module, and regions marked grcov-excl-start/stop
grcov "$profiles" -s . \
    --binary-path "./$build_dir/debug/" \
    -t html \
    --ignore-not-existing \
    -o ./coverage/ \
    --filter covered \
    --keep-only "src/*" \
    --excl-start "grcov-excl-start|^#\[cfg\(test\)\]" \
    --excl-stop "grcov-excl-stop|^}$" \
    --excl-line "grcov-excl-line|#\[derive\(|//!"

echo "coverage report generated: coverage/index.html"
