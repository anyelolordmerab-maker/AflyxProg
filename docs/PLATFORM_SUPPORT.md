# Aflyx platform and terminal support

## First-class targets: Linux and Android/Termux

Linux x86_64 GNU and Android ARM64 / Termux / Bionic are the two initial platform targets. They are peers in the product roadmap; Linux is the hosted CI execution environment, while Android compatibility is preserved and checked through its Rust target.

### Linux x86_64 GNU

GitHub Actions runs the mandatory automated CI on ubuntu-24.04:
- Rust formatting check.
- Complete test suite.
- Release build.
- CLI smoke tests against examples/hello.aflyx.
- Experimental ELF64 object generation for x86_64 and AArch64, inspected with readelf.
- Linux compiler executable artifact.

### Android ARM64 / Termux / Bionic

The required Android target is native Android ARM64 using Bionic. The resulting executable must run directly in Termux, without proot or a glibc compatibility layer.

| Property | Required value |
|---|---|
| Rust target | aarch64-linux-android |
| Android ABI | arm64-v8a |
| C runtime | Android Bionic |
| ELF interpreter | /system/bin/linker64 |
| Execution environment | Termux on Android, directly |

GitHub Actions is used for source-level and target-level validation. Its Ubuntu runner is not an Android runtime, so an Android cross-check must never be reported as native Termux execution. CI installs the Rust Android target and runs cargo check --target aarch64-linux-android; the host compiler also emits an experimental AArch64 ELF64 relocatable object and CI inspects its ELF machine/symbol table. These checks validate target selection/object structure and Rust compilation, not final Android linking or execution on Bionic.

A device-native acceptance script may be used when convenient to confirm the final executable on a real Android device, but running it is not a prerequisite for continuing language development or merging otherwise validated compiler changes. No development workflow may require the user to run commands on the phone to unblock ordinary implementation.

### Platform invariants

- Do not assume glibc, GNU/Linux ABI, proot, desktop filesystem paths or desktop-only dependencies in shared compiler code.
- Keep dependencies compatible with Android ARM64/Bionic.
- Keep platform-specific code behind explicit target boundaries.
- Never describe cross-compilation, an emulator or Ubuntu ARM64 as native Termux validation.

## Later targets

Windows and other terminal environments follow after the language core, compiler pipeline, runtime and standard library are substantially implemented. Windows 10 is a secondary target; Windows 7 compatibility requires separate feasibility and runtime validation.

| Environment | Rust target | Current validation |
|---|---|---|
| Linux x86_64 GNU | x86_64-unknown-linux-gnu | GitHub Actions tests and release build |
| Android ARM64 / Bionic | aarch64-linux-android | GitHub Actions target check; native execution is a separate acceptance test |
| Windows 10 | Platform-specific | Later target |
| Windows 7 | Platform-specific | Experimental; compatibility not yet established |
| Other terminals/platforms | Platform-specific | Later targets |

The compiler executable being portable does not imply that Aflyx source programs can already be compiled into standalone applications. B09 now has a restricted Aflyx-owned leaf encoder and ELF64 ET_REL writer, but general ABI lowering, relocations, runtime, linker driver, executable generation and Termux execution remain pending.
