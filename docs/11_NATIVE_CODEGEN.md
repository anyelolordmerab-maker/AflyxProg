# Aflyx v6 — Backend nativo y generación de código máquina

**Estado: decisión arquitectónica aprobada; implementación pendiente.** Este documento define qué significa generar código máquina en Aflyx y qué debe existir antes de declarar el backend terminado. No afirma que la rama actual emita ejecutables nativos.

## 1. Qué produce el compilador

La generación de código máquina traduce MIR tipada y verificada a instrucciones reales de la CPU de destino. El resultado AOT de Aflyx será:

1. Un objeto nativo relocatable (ELF `.o` en los targets iniciales).
2. Un ejecutable ELF final, enlazado con el runtime Aflyx y las bibliotecas del sistema del target.
3. Opcionalmente, información de depuración y símbolos para depuradores.

No cuentan como generación de código máquina: imprimir C o ensamblador sin ensamblarlo, guardar MIR, producir bytecode interpretado, ni ejecutar el intérprete MIR.

## 2. Backend seleccionado

**Cranelift 0.139.1**, integrado desde Rust, será el backend inicial AOT de Aflyx; JIT queda opcional y fuera del cierre inicial.

Motivos:
- Es un backend retargetable escrito en Rust y diseñado para ser embebido en compiladores.
- La serie 0.139.x declara Rust mínimo 1.98.0; la toolchain Termux conocida (rustc 1.98.1) cumple el mínimo declarado, pero todavía necesita build y pruebas reales.
- Emite código máquina desde una IR y ofrece soporte de arquitecturas x86-64 y AArch64, además de s390x y riscv64.
- Tiene uso de producción dentro de Wasmtime y una implementación activa.
- Permite que Aflyx mantenga frontend, análisis, MIR, runtime y orquestación del compilador en Rust.

Cranelift no sustituye la semántica Aflyx ni el verificador MIR. Tampoco garantiza por sí solo compatibilidad Android: el soporte de ISA AArch64 no demuestra que el objeto esté correctamente enlazado con Bionic ni que el ejecutable funcione en Termux.

## 3. Targets obligatorios iniciales

| Target | Objeto | Enlace | Ejecución requerida |
|---|---|---|---|
| `x86_64-unknown-linux-gnu` | ELF x86-64 | linker del sistema | Linux x86_64 |
| `aarch64-linux-android` | ELF AArch64 Android | Android NDK/LLD con sysroot y API level declarados | Android 14 ARM64/Termux Bionic nativo |

La configuración del target debe determinar ISA, ABI, formato de objeto, linker, sysroot, API level y librerías. No se debe deducir el target desde la máquina host. No se admite proot/glibc como sustituto de Android/Bionic.

Para Android, el linker debe recibir target `aarch64-linux-android{API}`, NDK/sysroot y API level compatibles. Los objetos AArch64 deben respetar AAPCS64, alineación de stack, registros preservados, convenciones de argumentos/retornos, relocations ELF y reglas de enlace del target. La equivalencia de ABI con el perfil Linux se debe demostrar mediante pruebas y no asumir.

## 4. Pipeline

```text
.aflyx
  → lexer/parser
  → resolución y semántica
  → HIR tipada
  → MIR SSA verificada
  → legalización de tipos/operaciones
  → Cranelift IR
  → verificador Cranelift
  → selección de instrucciones y asignación de registros
  → objeto ELF relocatable
  → linker del target + runtime Aflyx
  → ejecutable nativo
```

El pipeline debe conservar spans para diagnósticos y registrar el target, ABI, versión del backend y opciones de compilación en metadatos reproducibles.

## 5. Lowering numérico y runtime ABI

### Operaciones inline

Cuando la representación y semántica coincidan con las instrucciones de la ISA, se pueden emitir instrucciones nativas para:
- enteros I/U8, I/U16, I/U32 e I/U64;
- comparaciones, conversiones comprobadas, shifts y operaciones bitwise;
- F32/F64 y operaciones IEEE soportadas por la ISA, con flags/traps implementados por Aflyx;
- control de flujo, llamadas, parámetros de bloque SSA y retornos.

I/U128 solo se baja a operaciones nativas si el backend ofrece la operación con semántica exacta; de lo contrario se usa helper de dos palabras o runtime. Nunca se trunca silenciosamente.

### Helpers Rust obligatorios

BigInt, racionales, Decimal32/64, F16/BF16 cuando no haya instrucción adecuada, complejos, intervalos y cuantizados deben llamar helpers del runtime Rust cuando la operación no pueda expresarse directamente sin cambiar su semántica.

La ABI del runtime:
- será versionada y explícita;
- usará escalares `repr(C)`, handles opacos o buffers con layout documentado;
- tendrá códigos de error/flags explícitos y nunca permitirá unwinding Rust a través de la frontera ABI;
- especificará quién reserva, conserva y libera cada handle;
- preservará NumericContract: overflow, división, redondeo, precisión, finitud, flags IEEE, traps, saturación y límites de recursos;
- no expondrá structs Rust ordinarios, enums Rust ni layouts internos como ABI estable.

El backend no puede implementar una aritmética distinta a la del intérprete. Las funciones auxiliares compartidas son la referencia normativa.

## 6. Comandos de usuario

- `aflyx check archivo.aflyx`: análisis, contratos y verificación MIR; no genera binario.
- `aflyx run archivo.aflyx`: intérprete MIR de referencia mientras se completa la equivalencia del backend.
- `aflyx build archivo.aflyx -o programa`: genera y enlaza ejecutable nativo para el target host.
- `aflyx build --target aarch64-linux-android archivo.aflyx -o programa`: genera ejecutable Android con linker/sysroot/API level configurados.
- `aflyx emit-obj archivo.aflyx -o programa.o`: emite objeto relocatable sin afirmar que está enlazado o ejecutable.

Los comandos deben fallar con diagnóstico claro ante instrucciones, tipos, contratos, ABI o targets no soportados. No deben degradar silenciosamente a intérprete.

## 7. Seguridad y reproducibilidad

- No usar `unsafe` en frontend, checker, MIR ni runtime numérico seguro. Cualquier bloque unsafe de mmap/JIT o FFI queda aislado, auditado y documentado.
- No ejecutar código generado durante la compilación.
- Validar tamaños, offsets, aridad, tipos y relocations antes de escribir o enlazar.
- Límites de memoria/tiempo para BigInt, compilación y optimización.
- El modo reproducible fija target, backend, toolchain, linker, sysroot, API level, flags y dependencias.
- La ejecución de binarios no confiables requiere sandbox del SO; no se debe confundir un backend con aislamiento.

## 8. Criterios de aceptación

El backend no se considera terminado hasta cumplir todos:
1. MIR verificada → objeto ELF válido → ejecutable enlazado para ambos targets iniciales.
2. Pruebas de funciones, llamadas, ramas, bucles, retornos, errores, símbolos, relocations y ABI.
3. Matriz de operaciones × tipos × conversiones para S1; toda operación no soportada se rechaza explícitamente.
4. Pruebas diferenciales del mismo programa en intérprete MIR y ejecutable nativo, con resultados y errores idénticos según NumericContract.
5. Tests de overflow, división por cero, precisión, redondeo, NaN, infinitos, subnormales, intervalos, cuantización y límites de recursos.
6. Ejecutar los binarios en Linux x86_64 y en Android ARM64/Bionic nativo; compilar o enlazar no sustituye la ejecución.
7. `cargo fmt --check`, Clippy estricto, tests, release build, smoke CLI, `git diff --check` y cross-check Android sobre un SHA exacto.
8. Registrar benchmarks de compilación, tamaño y rendimiento contra el intérprete; no prometer velocidad superior sin medición.

JIT queda opcional y no es requisito de S1: Android puede imponer restricciones de memoria ejecutable/W^X. El cierre inicial se basa en AOT. SIMD, GPU, kernels científicos y backends CUDA/ROCm/Metal/Vulkan/WebGPU son bloques posteriores y no se marcan como cubiertos por el backend CPU inicial.

## Referencias técnicas

- Cranelift: https://cranelift.dev/
- Cranelift codegen: https://crates.io/crates/cranelift-codegen
- Cranelift object backend: https://crates.io/crates/cranelift-object
- Cranelift module: https://crates.io/crates/cranelift-module
- Android NDK target/linker: https://developer.android.com/ndk/guides/other_build_systems
- Cranelift y soporte de plataforma de Wasmtime: https://docs.wasmtime.dev/stability-platform-support.html

La documentación pública de Cranelift confirma soporte de ISA x86-64 y AArch64; la matriz Android/Bionic anterior es un requisito de Aflyx que todavía debe demostrarse con artefactos y ejecución nativa.
