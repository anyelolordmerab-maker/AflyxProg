# Aflyx platform and terminal support

## Mandatory Android target: Termux ARM64 / Bionic

The primary Android target is **native Android ARM64 using Bionic**, including execution from the Termux shell. It is not a GNU/Linux ARM64 target.

| Property | Required value |
|---|---|
| Rust target | `aarch64-linux-android` |
| Android ABI | `arm64-v8a` |
| C toolchain | Android NDK LLVM/Clang |
| CI NDK baseline | `27.2.12479018` |
| Minimum API used for the cross-build | 24 |
| C runtime | Android Bionic |
| ELF interpreter | `/system/bin/linker64` |
| Termux execution | Directly in Termux; no proot and no glibc layer |

The Android build must be linked with the NDK driver `aarch64-linux-android24-clang`. CI checks the produced ELF machine, dynamic interpreter and Bionic libc dependency with the NDK's `llvm-readelf`. A binary linked to `aarch64-unknown-linux-gnu` or `aarch64-unknown-linux-musl` is not an acceptable substitute.

The current compiler uses Rust's standard library and declares no third-party Cargo dependencies. This avoids accidental dependence on glibc or external native libraries. Any future native dependency must be checked for Android/Bionic support, ARM64 availability, API-level requirements and offline reproducibility before it is accepted.

### What GitHub can verify without a Termux device

GitHub-hosted Linux runners can:
- compile the exact `aarch64-linux-android` target with the pinned NDK;
- inspect the ELF architecture, interpreter and dynamic dependencies;
- preserve the Android binary as a build artifact;
- run the complete compiler test suite on Linux.

GitHub Actions now boots an ARM64 Android API 35 emulator on an Apple-Silicon macOS runner, cross-compiles the Rust test executables for `aarch64-linux-android`, executes those tests on Android/Bionic through `adb`, and runs the Aflyx CLI there. This is real Android/Bionic runtime execution, not just cross-compilation. It still does **not** execute inside the Termux application shell or validate Termux package bootstrap, app UID, `$PREFIX`, or Termux-specific environment integration. No CI badge is to be described as a Termux-app runtime test.

### Native Termux build contract

When the same repository is built inside Termux, Rust must report host `aarch64-linux-android`; Cargo must build for that host, and the resulting executable must use `/system/bin/linker64`. The Termux prefix is supplied by the environment and must not be hard-coded into compiler binaries.

The native acceptance sequence, when a Termux runtime is available, is:

```sh
rustc -vV
cargo test --locked --offline
cargo build --release --locked --offline
readelf -h target/release/aflyx
readelf -l target/release/aflyx
target/release/aflyx --version
target/release/aflyx check examples/hello.aflyx
```

The ELF must identify AArch64 and the Android linker `/system/bin/linker64`. The CLI smoke tests must execute successfully from the Termux shell.

## Other terminal platforms

The source is written against Rust's portable standard library and the CLI uses ordinary filesystem and process APIs. The currently verified hosted build platforms are Linux x86_64 GNU; Android ARM64 Bionic runtime verification is being added in CI. Other targets are not declared supported until CI builds and tests them.

| Environment | Rust target | Status |
|---|---|---|
| Linux x86_64 terminal | `x86_64-unknown-linux-gnu` | CI build and tests |
| Android ARM64 / Bionic | `aarch64-linux-android` | Android ARM64 emulator tests and CLI runtime; Termux app shell remains distinct and unverified |
| Linux ARM64 GNU | `aarch64-unknown-linux-gnu` | Planned; not yet CI-verified |
| Windows x86_64 terminal | `x86_64-pc-windows-msvc` | Planned; not yet CI-verified |
| macOS ARM64 terminal | `aarch64-apple-darwin` | Planned; not yet CI-verified |
| macOS x86_64 terminal | `x86_64-apple-darwin` | Planned; not yet CI-verified |

Do not distribute one platform's executable as if it were portable to another. Build a separate artifact for each target triple. The Aflyx compiler frontend is still under development; a native compiler executable does not imply that Aflyx source programs can already be compiled into standalone applications.
