# Aflyx

Aflyx es un lenguaje de programación generalista, multiparadigma, legible, seguro por defecto, verificable y multiplataforma. El objetivo es combinar ergonomía de alto nivel, control de sistemas, rendimiento nativo y capacidades científicas/UI sin sacrificar una semántica coherente.

**La única fuente de verdad del alcance, arquitectura, orden de trabajo, bloques, subbloques, estados reales, criterios de aceptación y evidencia es [docs/ROADMAP_MASTER.md](docs/ROADMAP_MASTER.md).**

## Estado real

Aflyx sigue en desarrollo y **todavía no es un lenguaje generalista funcional de extremo a extremo**.

- Frontend: SourceMap/Unicode 18, lexer, CST lossless y proyección gramatical del AST actual, diagnósticos UTS #39 y formatter integrados; la aceptación de B01 sigue pendiente de completar cobertura, migraciones y validación consolidada. Resolución semántica y análisis de flujo: parciales.
- HIR: implementada en su base tipada; módulos y semántica avanzada incompletos.
- MIR/SSA y verificador: implementados en el alcance S1 validado. B09 sigue parcial, pero ya incluye ABI escalar System V/AAPCS64, parámetros de entrada, llamadas directas locales, argumentos por registros y pila, spill/reload para el subset, frames y un driver build que enlaza mediante Clang. CI #1013 validó el SHA 6c62f5d25b943a18b6f89f06c2c5c5fe1b9ad584: 770 tests, rustfmt, Clippy estricto, compilación de test targets, release, CLI smoke, build/link/run nativo Linux y cross-check Android ARM64/Bionic. El cross-check Android no demuestra ejecución nativa en Termux.
- Checker: análisis de intervalos, DBM, congruencias, SAT proposicional y VCs parciales; no es SMT aritmético completo ni prueba formal end-to-end.
- S1 numérica: CERRADA e integrada en main mediante PR #11; 680 tests pasan en CI #880 y CI post-merge #881.
- Intérprete MIR: experimental. No equivale a compilación nativa.
- Backend AOT: experimental y limitado a enteros/booleanos escalares de 8/16/32/64 bits. Soporta llamadas directas dentro del módulo, argumentos por registros y pila (hasta 30 argumentos en pila), frames y spills/reloads del subset; todavía rechaza block params no-entry, llamadas externas/indirectas, agregados, floats y relocations ELF externas.
- Backend de máquina propio: TargetSpec, LIR neutral, selector y encoder x86_64/AArch64 propios. aflyx build genera ELF y enlaza con Clang; examples/native_call.aflyx se compila, enlaza y ejecuta en Linux x86_64 en CI. Faltan relocations externas, parallel copies para block params, ABI de agregados/float/variadics, unwind/debug y ejecución nativa validada en Termux.
- Runtime general, ownership/borrowing/lifetimes, biblioteca estándar, módulos/paquetes, optimizador, concurrencia, UI-IR, IDE y auto-hospedaje: pendientes o especificados parcialmente.
- Android ARM64/Bionic: el cross-check de CI demuestra compilación cruzada, no ejecución nativa en Termux.

S1 quedó integrada en `970697ebeb88bdfa9623f194c593f28a6afbc483`; CI #880 validó el HEAD de PR #11 y CI #881 validó el merge en `main`. Android ARM64/Bionic pasó cross-check de compilación; esto no demuestra ejecución nativa de programas Aflyx en Termux. El estado vigente y los límites están en el roadmap maestro.

## Rendimiento

Aflyx optimiza por separado el tiempo de compilación y la velocidad de los programas nativos. La semántica, contratos, efectos y garantías numéricas no se sacrifican por rendimiento. El plan está en [docs/12_COMPILER_PERFORMANCE.md](docs/12_COMPILER_PERFORMANCE.md); no se publican cifras hasta tener mediciones reproducibles.

## Herramientas del frontend

- `aflyx format archivo.aflyx` aplica el formatter conservador y escribe el resultado en stdout sin modificar el archivo original.
- `aflyx expr archivo.aflyx` muestra el AST de una expresión.
- `aflyx check archivo.aflyx` valida el frontend y las fases semánticas/IR disponibles.

## Emisión experimental de objetos y ejecutables

- `aflyx obj archivo.aflyx linux-x86_64 salida.o` genera ELF64 ET_REL para el subset nativo admitido.
- `aflyx build archivo.aflyx linux-x86_64 salida` compila y enlaza un ejecutable con `clang` (o la ruta indicada por `AFLYX_CLANG`). Para Android: `aflyx build archivo.aflyx android-aarch64:28 salida`, usando un Clang/sysroot Android compatible.

El subset actual admite funciones `principal` que retornan `Unidad`, llamadas directas del mismo módulo y argumentos enteros/booleanos escalares por registros o pila. No hay todavía llamadas externas, relocations externas, agregados, float ABI, unwind ni soporte general de runtime. La prueba CI ejecuta Linux x86_64; Android ARM64/Bionic solo pasa compilación cruzada del compilador, no ejecución del programa Aflyx.

## Arquitectura

- Auditoría profesional del frontend y sus gates: [docs/14_FRONTEND_ARCHITECTURE.md](docs/14_FRONTEND_ARCHITECTURE.md).
- Contratos y aceptación de HIR/THIR/MIR/LIR/backend: [docs/15_IR_DESIGN_AND_ACCEPTANCE.md](docs/15_IR_DESIGN_AND_ACCEPTANCE.md).
- Comparación competitiva, auditoría de lexer/semántica/IR y brechas de B09: [docs/16_COMPILER_COMPETITIVENESS_AUDIT.md](docs/16_COMPILER_COMPETITIVENESS_AUDIT.md).

- El compilador inicial está escrito en Rust.
- Pipeline propio: lexer/parser → AST → semántica → CFG → HIR → MIR/SSA → verificación → optimización → LIR → backend → objeto → linker/runtime.
- HIR y MIR son capas distintas y permanentes; el backend consume MIR verificada o LIR derivada, nunca sustituye las IR ni genera directamente desde AST.
- El backend final, la selección de instrucciones, la asignación de registros, los frames, ABI y emisión de objetos pertenecen a Aflyx y se implementarán en Rust; el encoder/ELF writer inicial ya está en Rust, pero su alcance es experimental.
- Cranelift puede ser un proveedor AOT temporal y referencia diferencial, no la semántica ni el backend definitivo.
- Linux x86_64 y Android ARM64/Bionic son los primeros targets. Android debe funcionar de forma nativa con Bionic, sin proot/glibc como sustituto.
- GitHub es la fuente de verdad del desarrollo, ramas, commits, PR y CI. Termux es un destino de compatibilidad/ejecución nativa; no se exige ejecutar Actions desde el teléfono.

## Documentación

- [Roadmap maestro único](docs/ROADMAP_MASTER.md) — plan determinista y estado real.
- [Especificación maestra](docs/00_MASTER_SPEC.md) — principios y semántica objetivo.
- [Núcleo del lenguaje](docs/01_LANGUAGE_CORE.md).
- [Backend nativo y codegen](docs/11_NATIVE_CODEGEN.md).
- [Auditoría y arquitectura de HIR, MIR y LIR](docs/13_IR_ARCHITECTURE.md).
- [Auditoría comparativa de competitividad del compilador](docs/16_COMPILER_COMPETITIVENESS_AUDIT.md).
- [Fuentes, spans, diagnósticos y límites del frontend](docs/20_FRONTEND_SOURCE_AND_DIAGNOSTICS.md).
- [Rendimiento del compilador y optimización](docs/12_COMPILER_PERFORMANCE.md), incluidos los benchmarks `compiler_pipeline` y `native_backend`.
- [Modelo numérico](docs/adr/ADR-001-numeric-model.md).
- [Computación científica e IA](docs/08_SCIENTIFIC_COMPUTING_AND_AI.md).
- [Estudio de referencias](docs/09_REFERENCE_STUDY.md).
- [Plataformas](docs/PLATFORM_SUPPORT.md).

## Propiedad y autorización

Aflyx es propiedad de **Anyelo Mera Borrero**. El código y los materiales están sujetos a la licencia propietaria del repositorio. La reutilización, modificación, distribución o creación de derivados requiere autorización previa, expresa y por escrito del titular, y debe conservar la atribución exigida por la licencia. Los componentes de terceros mantienen sus propias licencias.

Consulta el archivo [LICENSE](LICENSE).

## Language specification

- [Aflyx v6 language core](docs/01_LANGUAGE_CORE.md)
- [Implemented grammar subset](docs/02_LANGUAGE_GRAMMAR.md)
- [Frontend architecture and acceptance](docs/14_FRONTEND_ARCHITECTURE.md)
- [Canonical types and THIR architecture](docs/19_CANONICAL_TYPES_AND_THIR.md)
