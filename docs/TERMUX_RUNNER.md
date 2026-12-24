# Runner nativo GitHub Actions — Termux ARM64

Este runner ejecuta el binario Linux ARM64 de GitHub Actions directamente en Termux con glibc. Las pruebas y el ejecutable se construyen y ejecutan en el dispositivo.

## Requisitos

- Android ARM64 (uname -m = aarch64).
- Termux con glibc >= 2.28.
- Rust/Cargo, Git, Python 3 y dependencias compartidas del runner instalados.
- Conectividad a GitHub y espacio para checkout, caché y compilación.

Instala utilidades si faltan:

    pkg install -y git curl tar python coreutils tmux

Comprueba:

    uname -m
    printf 'PREFIX=%s\n' "$PREFIX"
    getconf GNU_LIBC_VERSION
    ldd --version
    rustc --version
    cargo --version

## Registro (una sola vez)

1. Abre el repositorio privado AflyxProg.
2. Entra en Settings > Actions > Runners > New self-hosted runner.
3. Selecciona Linux y ARM64.
4. En Termux, desde el checkout del repositorio:

    cd "$HOME/AflyxProg" || exit 1
    bash scripts/install-termux-runner.sh

5. El script descarga la última release oficial ARM64 y verifica el SHA-256 publicado por GitHub. Solicita el token temporal sin mostrarlo ni guardarlo en el repositorio.
6. Inicia el runner:

    tmux new -s aflyx-runner bash "$HOME/AflyxProg/scripts/start-termux-runner.sh"

Para volver a la sesión: tmux attach -t aflyx-runner. Para salir sin detenerlo: Ctrl-B y después D. Para detenerlo: vuelve a la sesión y pulsa Ctrl-C.

## Ejecutar CI nativo

Con el runner en estado Online/Idle:

1. GitHub > Actions > Aflyx CI > Run workflow.
2. Selecciona la rama ci/linux-termux.
3. Activa run_termux_device y ejecuta.

El job está restringido a workflow_dispatch y a esa rama. Ejecuta formato, pruebas offline, build release, smoke test del ejemplo examples/hello.aflyx y publica el binario como aflyx-termux-aarch64.

## Seguridad y límites

- Un runner self-hosted ejecuta código del workflow con los permisos del usuario Android de Termux. No lo uses para pull requests de terceros ni código que no hayas revisado.
- El job no recibe secretos y no se ejecuta automáticamente en eventos pull_request o push.
- El token de registro es temporal; las credenciales del runner quedan en el dispositivo con permisos restrictivos.
- No compartas el token, archivos .credentials* ni el directorio del runner.
- Android puede suspender Termux. Mantén la sesión en tmux, usa termux-wake-lock si tienes Termux:API y excluye Termux de la optimización de batería.
- No se instala systemd: Android/Termux no lo ofrece de forma estándar. El proceso corre en primer plano dentro de tmux.
- Para retirar el runner, usa Settings > Actions > Runners > Remove y elimina $HOME/.local/opt/aflyx-github-runner.

## Diagnóstico

- Si Runner.Listener no arranca, revisa glibc y dependencias con:
  ldd "$HOME/.local/opt/aflyx-github-runner/bin/Runner.Listener"
- Si el runner está Offline, vuelve a iniciar start.sh y comprueba la red.
- Si el job no se asigna, confirma etiquetas self-hosted, Linux, ARM64 y termux, y que el workflow se ejecutó en ci/linux-termux.
- Si faltan bibliotecas, instala los paquetes correspondientes en Termux. El instalador inspecciona las dependencias de Runner.Listener con ldd y se detiene si falta alguna. No copies bibliotecas de otra arquitectura ni inventes enlaces simbólicos.
