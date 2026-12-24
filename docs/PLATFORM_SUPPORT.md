# Aflyx platform and terminal support

## Priority 1: Linux x86_64

GitHub Actions runs the mandatory automated CI on ubuntu-24.04:
- Rust formatting check.
- Complete test suite.
- Release build.
- CLI smoke tests against examples/hello.aflyx.
- Linux executable artifact.

Cargo's build cache is restored between runs to reduce repeat build time.

## Priority 2: Android ARM64 / Termux / Bionic

The required Android target is **native Android ARM64 using Bionic**, executed directly from the Termux application shell. It is not GNU/Linux ARM64 and must not use proot or a glibc compatibility layer.

| Property | Required value |
|---|---|
| Rust target | aarch64-linux-android |
| Android ABI | arm64-v8a |
| C runtime | Android Bionic |
| ELF interpreter | /system/bin/linker64 |
| Execution | Directly in Termux; no proot and no glibc layer |

### GitHub Actions limitation (verified)

GitHub-hosted runners offer Ubuntu, Windows and macOS images; there is no Android/Bionic-hosted runner image or runs-on: bionic label. GitHub's documented self-hosted runner operating systems list supported GNU/Linux distributions, Windows and macOS, but not Android or Termux. ARM64 is a supported Linux runner architecture (public preview), not a Bionic operating system.

Therefore:
- Do not schedule a self-hosted Actions agent in Termux and claim it is supported.
- Do not install glibc in Termux to make the Linux runner agent start; that changes the runtime and violates Aflyx's Bionic requirement.
- Do not treat NDK cross-compilation, an Android emulator, or an Ubuntu ARM64 runner as a native Termux test.
- The Termux acceptance script is run from the real Termux app shell on the Android device. Its successful result is the evidence for native Termux execution.

### Native Termux acceptance

From the repository checkout inside the Termux app, run:

    cd "$HOME/AflyxProg" || exit 1
    pkg install -y rust binutils
    bash scripts/test-termux-native.sh

The script verifies the Android/ARM64 environment, Termux prefix, Rust host triple, Bionic ELF interpreter and libc dependency; then it runs the full offline tests, release build and CLI smoke tests. It intentionally fails rather than falling back to proot, glibc, cross-compilation or emulation.

## Support policy

A platform is not declared validated until its own native executable has been built and executed in its intended environment.

| Environment | Rust target | Validation |
|---|---|---|
| Linux x86_64 GNU | x86_64-unknown-linux-gnu | GitHub Actions hosted CI |
| Android ARM64 / Bionic | aarch64-linux-android | Native Termux script; must run on the Android device |
| Linux ARM64 GNU | aarch64-unknown-linux-gnu | Not currently a target |
| Windows / macOS | Platform-specific | Not currently a priority |

Do not distribute one platform's executable as if it were portable to another. The Aflyx compiler frontend is still under development; a native compiler executable does not imply that Aflyx source programs can already be compiled into standalone applications.
