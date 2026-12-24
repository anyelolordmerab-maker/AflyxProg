#!/usr/bin/env bash
set -Eeuo pipefail
umask 077
RUNNER_ROOT="\${AFLYX_RUNNER_ROOT:-$HOME/.local/opt/aflyx-github-runner}"
[[ -f "$RUNNER_ROOT/.runner" ]] || { printf 'Runner no configurado: %s\n' "$RUNNER_ROOT" >&2; exit 1; }
cd "$RUNNER_ROOT"
if command -v termux-wake-lock >/dev/null 2>&1; then termux-wake-lock >/dev/null 2>&1 || true; fi
printf 'Aflyx Termux ARM64 runner activo. Ctrl-C detiene el runner.\n'
exec ./run.sh
