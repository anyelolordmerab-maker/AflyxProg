# Aflyx frontend fuzzing

The fuzz package is intentionally isolated from the compiler's production
dependency graph. It uses cargo-fuzz/libFuzzer on host CI and does not add
unsafe code to the Aflyx compiler core.

Run from the repository root:

```sh
cargo install cargo-fuzz
cargo fuzz run frontend_invariants -- -max_len=65536 -timeout=10
```

The target checks lexer/CST losslessness, UTF-8 span validity, bounded parser
behavior, grammar-node span containment, and formatter idempotence for every
valid UTF-8 input. The checked-in seed corpus is in `fuzz/corpus/frontend_invariants` and includes
valid programs, malformed strings/layout/delimiters, nested comments and NFC identifiers.
