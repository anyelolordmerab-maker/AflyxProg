# Aflyx frontend fuzzing

The fuzz package is intentionally isolated from the compiler's production
dependency graph. It uses cargo-fuzz/libFuzzer on host CI and does not add
unsafe code to the Aflyx compiler core.

Run from the repository root:

```sh
cargo install cargo-fuzz
cargo fuzz run frontend_invariants -- -max_len=65536 -timeout=10 -max_total_time=300 -print_final_stats=1
```

The target checks lexer/CST losslessness, UTF-8 span validity, bounded parser
behavior, grammar-node span containment, malformed token streams (including
out-of-order, overlapping, empty, and missing-EOF cases), and formatter
idempotence for every valid UTF-8 input. Invalid UTF-8 byte sequences are
rejected at the source boundary rather than passed to parser stages. The checked-in seed corpus is in `fuzz/corpus/frontend_invariants` and includes
valid programs, malformed strings/layout/delimiters, nested comments, NFC identifiers, mixed-script confusables, bidi controls, emoji graphemes and mixed line endings.
