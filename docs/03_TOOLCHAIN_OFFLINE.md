# Aflyx v6 — Toolchain, GitHub y compatibilidad offline

## Fuente de verdad y flujo de trabajo

GitHub es el entorno de trabajo, revisión, historial y fuente de verdad del código. GitHub Actions ejecuta CI. No es requisito ejecutar Actions dentro de Termux ni usar el teléfono para desbloquear el desarrollo.

Termux/Android es una plataforma de compatibilidad que debemos preservar. El código compartido no puede asumir glibc, proot, rutas GNU/Linux ni APIs exclusivas de escritorio.

## Targets iniciales

| Target | Uso | Validación |
|---|---|---|
| Linux x86_64 GNU | CI hosted y desarrollo general | fmt, tests, build, smoke tests |
| Android ARM64 / Bionic | target obligatorio | `aarch64-linux-android` cargo check; runtime nativo solo se afirma con prueba real |
| Windows 10 | secundario y offline cuando sea viable | toolchain y artefactos reales |
| Windows 7 | experimental | no prometer soporte hasta validar toolchain/runtime/binarios |

Android usa ABI `arm64-v8a`, Bionic y linker `/system/bin/linker64`. Un cross-check en Ubuntu no es ejecución nativa Termux.

## Offline y dependencias

- Mantener el núcleo pequeño y sin dependencias innecesarias.
- Respetar `Cargo.lock` y comandos `--locked`.
- La caché de Cargo acelera los jobs; las descargas se permiten cuando el runner no tiene dependencias cacheadas. `--locked` mantiene reproducible la resolución.
- Dependencias nativas requieren auditoría para Android ARM64/Bionic.
- Evitar ejecutar scripts de build de terceros sin revisar.
- Separar dependencias opcionales por backend/plataforma.

## Política CI actual (snapshot revisado)

Linux ejecuta:
- `cargo fmt --all -- --check`;
- `cargo test --locked --no-fail-fast`;
- `cargo build --release --locked`;
- smoke test `aflyx --version` y `aflyx check examples/hello.aflyx`;
- `git diff --check`.

Android ejecuta:
- `cargo check --target aarch64-linux-android --locked`.

El workflow actual ignora cambios exclusivos en `docs/**` y `README.md`. Verificar siempre el YAML actual antes de depender de esa política.

## Regla de validación

Antes de push/PR: inspeccionar el diff, ejecutar el mismo formato y comandos que CI, revisar tests afectados, revisar el target Android, confirmar que no hay cambios no intencionados y verificar los checks del SHA exacto. Nunca decir que un run será verde antes de que GitHub lo complete.
