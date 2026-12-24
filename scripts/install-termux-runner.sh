#!/usr/bin/env bash
set -Eeuo pipefail
umask 077
readonly REPO_URL="https://github.com/anyelolordmerab-maker/AflyxProg"
readonly RUNNER_ROOT="${AFLYX_RUNNER_ROOT:-$HOME/.local/opt/aflyx-github-runner}"
readonly API_URL="https://api.github.com/repos/actions/runner/releases/latest"
fail() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }
for cmd in curl python3 tar sha256sum ldd grep; do command -v "$cmd" >/dev/null 2>&1 || fail "Falta '$cmd'."; done
[[ "$(uname -s)" == Linux ]] || fail "Se requiere Linux/Termux."
[[ "$(uname -m)" == aarch64 ]] || fail "Se requiere aarch64; detectado: $(uname -m)."
[[ -n "${PREFIX:-}" && -d "$PREFIX" ]] || fail "No se detectó PREFIX de Termux."
libc="$(getconf GNU_LIBC_VERSION 2>/dev/null || true)"
[[ "$libc" == glibc\ * ]] || fail "Se requiere Termux con glibc; detectado: ${libc:-ninguno}."
version="${libc#glibc }"; major="${version%%.*}"; rest="${version#*.}"; minor="${rest%%.*}"
(( major > 2 || (major == 2 && minor >= 28) )) || fail "Se requiere glibc >= 2.28; detectado: $libc."
[[ ! -f "$RUNNER_ROOT/.runner" ]] || fail "Ya existe un runner configurado en $RUNNER_ROOT."
mkdir -p "$RUNNER_ROOT"; chmod 700 "$RUNNER_ROOT"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
curl -fsSL --retry 3 "$API_URL" -o "$tmp/release.json"
python3 - "$tmp/release.json" "$tmp/asset.env" <<'PY'
import json, re, sys
data = json.load(open(sys.argv[1], encoding="utf-8"))
name = f"actions-runner-linux-arm64-{data['tag_name'].lstrip('v')}.tar.gz"
asset = next((a for a in data.get("assets", []) if a.get("name") == name), None)
if not asset: raise SystemExit(f"No se encontró el asset oficial {name}")
digest = asset.get("digest") or ""
if not re.fullmatch(r"sha256:[0-9a-f]{64}", digest):
    raise SystemExit("La release no publica SHA-256 verificable; se cancela.")
with open(sys.argv[2], "w", encoding="utf-8") as f:
    f.write("ASSET_URL=" + asset["browser_download_url"] + "\n")
    f.write("ASSET_NAME=" + name + "\n")
    f.write("ASSET_SHA256=" + digest.split(":", 1)[1] + "\n")
    f.write("RUNNER_VERSION=" + data["tag_name"] + "\n")
PY
source "$tmp/asset.env"
printf 'Descargando %s (%s)...\n' "$ASSET_NAME" "$RUNNER_VERSION"
curl -fL --retry 3 "$ASSET_URL" -o "$tmp/runner.tar.gz"
printf '%s  %s\n' "$ASSET_SHA256" "$tmp/runner.tar.gz" | sha256sum -c -
tar -xzf "$tmp/runner.tar.gz" -C "$RUNNER_ROOT"
ldd "$RUNNER_ROOT/bin/Runner.Listener" > "$tmp/runner-ldd.txt" 2>&1 || fail "No se pudo inspeccionar Runner.Listener."
if grep -q "not found" "$tmp/runner-ldd.txt"; then
  cat "$tmp/runner-ldd.txt" >&2
  fail "Faltan bibliotecas compartidas del runner. Instala los paquetes Termux correspondientes y repite."
fi
printf '\nGenera un token en GitHub: Repository > Settings > Actions > Runners > New self-hosted runner > Linux > ARM64\n'
printf 'Pega el token temporal aquí. No lo compartas en el chat.\n'
IFS= read -r -s -p 'Registration token: ' RUNNER_TOKEN; printf '\n'
[[ -n "$RUNNER_TOKEN" ]] || fail "Token vacío."
RUNNER_NAME="${AFLYX_RUNNER_NAME:-termux-$(hostname 2>/dev/null || printf android)-arm64}"
set +x
"$RUNNER_ROOT/config.sh" --url "$REPO_URL" --token "$RUNNER_TOKEN" --name "$RUNNER_NAME" --labels termux --work _work --unattended
unset RUNNER_TOKEN
chmod 600 "$RUNNER_ROOT/.credentials" "$RUNNER_ROOT/.credentials_rsaparams" 2>/dev/null || true
printf '\nRunner configurado: %s\nVersión: %s\n' "$RUNNER_ROOT" "$RUNNER_VERSION"
printf 'Inícialo con: bash "$HOME/AflyxProg/scripts/start-termux-runner.sh"\n' "$RUNNER_ROOT"
