# Aflyx

Aflyx es un lenguaje de programación generalista, multiparadigma, legible, seguro por defecto, verificable y multiplataforma. El objetivo es combinar ergonomía de alto nivel, control de sistemas, rendimiento nativo y capacidades científicas/UI sin sacrificar una semántica coherente.

**La única fuente de verdad del alcance, arquitectura, orden de trabajo, bloques, subbloques, estados reales, criterios de aceptación y evidencia es [docs/ROADMAP_MASTER.md](docs/ROADMAP_MASTER.md).**

## Estado real

Aflyx sigue en desarrollo y **todavía no es un lenguaje generalista funcional de extremo a extremo**.

- Frontend, resolución semántica y análisis de flujo: parciales.
- HIR: implementada en su base tipada; módulos y semántica avanzada incompletos.
- MIR/SSA y verificador: experimentales; falta cerrar invariantes y validación del HEAD actual.
- Checker: análisis de intervalos, DBM, congruencias, SAT proposicional y VCs parciales; no es SMT aritmético completo ni prueba formal end-to-end.
- S1 numérica: el candidato integra enteros, BigInt, racionales, Decimal, IEEE, complejos, intervalos, cuantizados, contratos fuente, matriz de operadores y runtime MIR con límites de pasos, profundidad, bits por valor/agregados y memoria estimada; sigue ABIERTA hasta validar el SHA final en CI.
- Intérprete MIR: experimental. No equivale a compilación nativa.
- Backend AOT y generación de objetos ELF: no implementados de forma funcional.
- Backend de máquina propio: objetivo obligatorio de Aflyx, todavía no implementado.
- Runtime general, ownership/borrowing/lifetimes, biblioteca estándar, módulos/paquetes, optimizador, concurrencia, UI-IR, IDE y auto-hospedaje: pendientes o especificados parcialmente.
- Android ARM64/Bionic: CI enlaza un ELF AArch64 contra Bionic con NDK r30/API 23 y verifica `/system/bin/linker64`; no ejecuta el binario en Termux.

El último CI completo verde es el run #868 sobre el SHA d8bad26d8f9980137c8d3bb0759f874f0ba78f1f. El candidato actual de work/s1-finalize desciende de ese SHA, pero no tiene CI asociado; ese verde no valida los commits posteriores. S1 sigue ABIERTA hasta que el SHA exacto de PR #11 pase formato, Clippy estricto, tests completos, release, CLI smoke, diff check y Android ARM64/Bionic. El workflow comprueba el SHA exacto de la cabeza de PR en Linux y Android, reúne los errores independientes en una sola ejecución, no usa [skip ci] y no cancela runs previos. El estado detallado está en el roadmap maestro.

## Arquitectura

- El compilador inicial está escrito en Rust.
- Pipeline propio: lexer/parser → AST → semántica → CFG → HIR → MIR/SSA → verificación → optimización → LIR → backend → objeto → linker/runtime.
- HIR y MIR son capas distintas y permanentes; el backend consume MIR verificada o LIR derivada, nunca sustituye las IR ni genera directamente desde AST.
- El backend final, la selección de instrucciones, la asignación de registros, los frames, ABI y emisión de objetos pertenecen a Aflyx y se implementarán en Rust.
- Cranelift puede ser un proveedor AOT temporal y referencia diferencial, no la semántica ni el backend definitivo.
- Linux x86_64 y Android ARM64/Bionic son los primeros targets. Android debe funcionar de forma nativa con Bionic, sin proot/glibc como sustituto.
- GitHub es la fuente de verdad del desarrollo, ramas, commits, PR y CI. Termux es un destino de compatibilidad/ejecución nativa; no se exige ejecutar Actions desde el teléfono.

## Documentación

- [Roadmap maestro único](docs/ROADMAP_MASTER.md) — plan determinista y estado real.
- [Especificación maestra](docs/00_MASTER_SPEC.md) — principios y semántica objetivo.
- [Núcleo del lenguaje](docs/01_LANGUAGE_CORE.md).
- [Backend nativo y codegen](docs/11_NATIVE_CODEGEN.md).
- [Modelo numérico](docs/adr/ADR-001-numeric-model.md).
- [Computación científica e IA](docs/08_SCIENTIFIC_COMPUTING_AND_AI.md).
- [Estudio de referencias](docs/09_REFERENCE_STUDY.md).
- [Plataformas](docs/PLATFORM_SUPPORT.md).

## Propiedad y autorización

Aflyx es propiedad de **Anyelo Mera Borrero**. El código y los materiales están sujetos a la licencia propietaria del repositorio. La reutilización, modificación, distribución o creación de derivados requiere autorización previa, expresa y por escrito del titular, y debe conservar la atribución exigida por la licencia. Los componentes de terceros mantienen sus propias licencias.

Consulta el archivo [LICENSE](LICENSE).
