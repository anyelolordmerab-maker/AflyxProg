#!/usr/bin/env bash
set -Eeuo pipefail

cd "$(dirname "$0")/.."
fail() { printf 'ERROR: %s\\n' "$*" >&2; exit 1; }

[[ "$(uname -s)" == Linux ]] || fail "Se requiere Android/Linux."
[[ "$(uname -m)" == aarch64 ]] || fail "Se requiere ARM64 (aarch64)."
[[ "${PREFIX:-}" == *"/com.termux/"* && -d "${PREFIX:-/nonexistent}" ]] || fail "Ejecuta desde la aplicación Termux; PREFIX no corresponde a Termux."
command -v getprop >/dev/null 2>&1 || fail "No se detecta el entorno Android (getprop)."
[[ -x /system/bin/linker64 ]] || fail "No existe el linker Bionic /system/bin/linker64."
command -v readelf >/dev/null 2>&1 || fail "Falta readelf; instala binutils con: pkg install binutils."
command -v cargo >/dev/null 2>&1 || fail "Falta Cargo."
command -v rustc >/dev/null 2>&1 || fail "Falta rustc."

abi="$(getprop ro.product.cpu.abi)"
[[ "$abi" == arm64-v8a ]] || fail "ABI Android inesperada: $abi"
host="$(rustc -vV | sed -n 's/^host: //p')"
[[ "$host" == aarch64-linux-android ]] || fail "Rust host debe ser aarch64-linux-android; detectado: ${host:-desconocido}"

printf '%s\\n' "== Entorno nativo =="
printf 'Android ABI: %s\\nRust host: %s\\nTermux PREFIX: %s\\n' "$abi" "$host" "$PREFIX"

printf '%s\\n' "== Formato y pruebas =="
cargo fmt --all -- --check
cargo test --locked --offline

printf '%s\\n' "== Build release =="
cargo build --release --locked --offline
BIN="target/release/aflyx"
[[ -x "$BIN" ]] || fail "No se generó el ejecutable $BIN."

readelf -h "$BIN" | grep -Eq 'Machine:.*AArch64' || fail "El ELF no es AArch64."
readelf -l "$BIN" | grep -Fq '/system/bin/linker64' || fail "El ELF no usa el linker Bionic."
readelf -d "$BIN" | grep -Eq 'NEEDED.*libc\\.so' || fail "No se encontró la dependencia Bionic libc.so."

printf '%s\\n' "== Smoke test en Termux =="
"$BIN" --version
"$BIN" check examples/hello.aflyx
sha256sum "$BIN"
printf '%s\\n' "TERMUX_NATIVE_BIONIC_OK"
