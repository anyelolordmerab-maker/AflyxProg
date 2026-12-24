# Validación nativa de Aflyx en Termux (ARM64 / Bionic)

GitHub Actions no ofrece un runner Bionic ni documenta Android/Termux como sistema operativo compatible con su agente self-hosted. No instales glibc ni uses proot para intentar convertir el runner GNU/Linux en un runner Termux: eso deja de validar Bionic.

La validación de Termux se ejecuta directamente desde la aplicación Termux del dispositivo Android.

## Requisitos

- Android ARM64 (aarch64).
- Termux nativo, no una sesión proot.
- Rust/Cargo para el target host aarch64-linux-android.
- readelf (paquete Termux binutils).
- Checkout del repositorio.

## Ejecutar

    cd "$HOME/AflyxProg" || exit 1
    pkg install -y rust binutils
    bash scripts/test-termux-native.sh

## Qué valida

1. Kernel Android y ABI ARM64.
2. Prefijo real de Termux.
3. Host Rust aarch64-linux-android.
4. ELF AArch64 con intérprete /system/bin/linker64 y dependencia Bionic libc.so.
5. cargo test --locked --offline.
6. Build release y ejecución real de aflyx --version y aflyx check examples/hello.aflyx.

Si la prueba termina correctamente, la salida corresponde a ejecución nativa Bionic en el dispositivo. GitHub Actions sigue ejecutando automáticamente el job Linux; no se crea un job Termux falso que quede en cola esperando un agente no compatible.
