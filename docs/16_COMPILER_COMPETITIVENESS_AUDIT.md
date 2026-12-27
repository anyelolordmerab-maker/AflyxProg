# Aflyx v6 — auditoría comparativa de competitividad del compilador

**Fecha de investigación:** 2026-12-25.

> **Nota de vigencia:** las secciones 1–3 documentan la auditoría base e hipótesis iniciales. Los addenda fechados al final registran cambios posteriores con SHA/CI exactos y prevalecen cuando describen el mismo subsistema.
**Base integrada auditada:** `main` en `20c2652b30e810e2b7f692aad1cce797ca53539d`; la siguiente iteración se desarrolla en `work/typeck-verifier-hardening`. Base de comparación histórica: `work/b09-foundation`.
**Relación con main al iniciar esta auditoría:** 24 commits por delante, sin divergencia; base 970697ebeb88bdfa9623f194c593f28a6afbc483.
**Estado:** auditoría estática de fuentes y documentación; NO equivale a cargo test, Clippy, build ni CI del HEAD.
**Propiedad:** Aflyx y este diseño pertenecen al proyecto Aflyx.

## 1. Dictamen ejecutivo

Aflyx ya tiene fundamentos reales de compilador: lexer con spans UTF-8 y diagnósticos, parser con precedencia y límites de profundidad, resolución a SymbolId, HIR tipada y validable, MIR CFG/SSA con verificador, intérprete/VC, y un primer pipeline de backend propio para x86-64 y AArch64.

**No está al nivel de completamiento de rustc, Swift, Go, Clang/LLVM, MLIR, Kotlin, Haskell, OCaml, Zig, SPARK, CompCert, Rattle o Blood.** Es una base prometedora para el subconjunto que implementa, pero faltan subsistemas esenciales del lenguaje general y del backend. La comparación debe hacerse por capacidades verificadas, no por cantidad de archivos ni por nombres de módulos.

No se atribuyen a Aflyx garantías de ownership/borrowing, seguridad de memoria completa, genéricos, ADTs, pattern matching exhaustivo, módulos completos, THIR implementada, compilación incremental completa, ABI general ni generación de ejecutables nativos end-to-end mientras no existan reglas, código, pruebas y evidencia para cada una.

## 2. Investigación comparativa: qué se adopta y qué falta

| Referencia | Práctica documentada | Decisión para Aflyx | Brecha actual |
|---|---|---|---|
| Rust / rustc | Lexer desacoplado de diagnósticos; parser/AST con spans; resolución antes de HIR; THIR post-type-checking, plenamente tipada y desazucarada; MIR como CFG, sin expresiones anidadas y con tipos explícitos; casts representados como operaciones MIR. | Mantener fronteras explícitas, THIR por body sólo cuando aporte valor, MIR como base de análisis y queries por unidad semántica. | Aflyx tiene `HirExprId` owner-local, TypeckResults tipado y `NumericCast` explícito; B09 codifica widening exacto 8/16/32→64 en x86-64/AArch64, con cargas de rango verificado. Faltan unificar semantic.rs con el productor Typeck, ABI de parámetros, narrowing/float y query engine incremental. |
| Swift / SIL / OSSA | SIL conserva semántica de Swift; estados raw/canonical; optimizaciones obligatorias detectan errores de flujo; OSSA impone ownership verificable sobre valores SSA. | Separar IR semántica de IR low-level; introducir estados verificables y ownership SSA cuando Aflyx defina moves/borrows/drops. | MIR no representa ownership; no hay fases raw/canonical ni verifier de lifetime/consumo. |
| Go | Gramática EBNF pública; reglas léxicas precisas; AST/IR separados; SSA con IDs compactos, reglas y pases machine-independent. | Una gramática normativa versionada, AST separado, MIR y pases con contratos. | La gramática implementada no cubre el lenguaje objetivo; catálogo del lexer supera lo que AST/parser/semántica aceptan. |
| Clang | Lexer de alto rendimiento sobre buffers; parser recursivo; AST inmutable/canonicalizable; diagnósticos con rangos, notas y fix-it. | Diagnósticos como datos, source manager y AST estable; no acoplar análisis con salida CLI. | Diagnostic aún es básico (message + span); faltan labels, notes, help, códigos, severidad, fix-its y source IDs. |
| LLVM | IR con reglas de well-formedness y verifier; GlobalISel separa traducción, legalización, register-bank selection e instruction selection, imponiendo invariantes después de cada etapa. | LIR tipada neutral, legalizer, Machine IR, verifier por etapa y selección declarativa. | LIR casi copia MIR; operadores en cadenas; no hay legalizer ni Machine IR completa. |
| MLIR | Operations/Values/Blocks/Regions; dialectos extensibles; conversiones por patrones y type converters; canonicalización acotada y best-effort que nunca sustituye al verifier. | Adoptar conversiones explícitas y pases con límites/convergencia; evaluar dialectos sólo cuando haya múltiples dominios de IR. | Aflyx no tiene dialectos, regions generales ni framework de conversiones/passes de producto. No es requisito copiar MLIR completo. |
| Kotlin | Tipos nullable/no-nullable, flow typing/smart casts, genéricos con límites y varianza; conversiones inseguras explícitas. | Tipos canónicos, nulabilidad explícita, inferencia guiada por flujo y coerciones seguras. | No hay sistema completo de nulabilidad, genéricos, varianza, overload resolution ni smart casts. |
| Haskell | Tipos algebraicos, polimorfismo estático, pattern matching, módulos y semántica formal de lenguaje. | ADTs y tipos genéricos con reglas declaradas; pattern matching exhaustivo. | No hay ADTs/traits/genéricos/patrones exhaustivos ni módulos completos. |
| OCaml | El compilador advierte cuando el pattern matching no es exhaustivo; el análisis depende de los constructores del tipo. | Análisis de exhaustividad y redundancia como gate semántico, no warning cosmético. | No hay AST ni checker de patrones. |
| Python | Especificación léxica separada; reglas de líneas/literales; normalización Unicode NFKC para nombres. | Especificar de forma normativa Unicode, escapes, raw strings y layout. La normalización Aflyx debe elegirse explícitamente; no copiar NFKC automáticamente. | Aflyx usa categorías Unicode generales; falta XID/normalización y política anti-confusables. |
| Zig | Referencia de lenguaje explícita, control de errores y allocators visibles, compilación condicional y caché de compilación. | Sintaxis y errores explícitos; asignación y capacidades visibles; caché reproducible. | Tipos/errores/allocators aún no están implementados en el lenguaje. La investigación específica de Zig continúa como tarea de seguimiento. |
| Blood | needs/fails, owners/views, moves en call sites, borrow checker de origen, tipos lineales, concurrencia estructurada y cancelación. | Efectos tipados y ownership explícito; estudiar el modelo, no copiar sintaxis sin semántica. | Aflyx conserva listas de efectos, pero aún no aplica autoridad/ownership operacional. Blood declara ser early pre-alpha y reconoce brechas en su checker; no es una garantía de producción. |
| Rattle / AnTT | Contratos convertidos en obligaciones de prueba sobre MIR; AnTT es un proof assistant; backend verificado; bootstrap comprobado por recompilación. | Contratos con estados PROVEN/REFUTED/UNKNOWN, certificados y una frontera de confianza documentada. | Aflyx tiene contratos y análisis/VC parciales, pero no prueba formal end-to-end del frontend/backend. Rattle se presenta como research preview y no auditado; su alcance publicado es x86-64 Linux. |
| SPARK | Pre/postconditions, invariantes, assertions, análisis de flujo y verification conditions; prueba separa especificación de implementación. | Contratos composicionales, invariantes de loop y VCs por ruta. | No hay todavía garantía general de que todas las VCs de contratos se generen y demuestren para todas las construcciones. |
| CompCert | Teorema formal de semantic preservation entre AST fuente y assembly generado; se puede rechazar compilar cuando no se demuestra. | Objetivo de preservación semántica, primero por intérprete/differential testing y más adelante por pruebas formales. | No existe teorema formal de preservación para Aflyx. Tests diferenciales no equivalen a una prueba matemática. |

## 3. Auditoría por subsistema Aflyx

La gramática del subset implementado se ha separado de la visión completa en [`docs/02_LANGUAGE_GRAMMAR.md`](02_LANGUAGE_GRAMMAR.md), para impedir que el catálogo del lexer se confunda con soporte semántico.

### 3.1 Lexer — competente para el subconjunto, no líder

**Implementado observado**
- Cursor UTF-8 por bytes y spans de tokens.
- Literales enteros con bases, separadores y formas numéricas; catálogo matemático amplio.
- Diagnósticos léxicos en vez de abortar por muchos errores ordinarios.
- Tokens de layout y tests de casos léxicos.

**Bloqueadores de madurez**
- XID_Start/XID_Continue y NFC ya implementados mediante unicode-ident 1.0.27 y unicode-normalization 0.1.26; falta documentar exactamente la versión Unicode de las tablas y verificar en CI.
- Rechazo inicial de controles bidi, ZWNJ/ZWJ y whitespace Unicode fuera de strings; falta escanear comentarios y política de confusables/homoglifos.
- Preservar spelling original, valor cocinado y subspans de escapes.
- Añadidos escapes `\0` y `\u{HEX}` con validación de escalares; faltan raw/multiline strings, subspans de escapes y política de bidi en comentarios.
- Alinear tokens con gramática y AST: token reconocido no significa feature soportada.
- Fuzz/property tests con garantía de progreso, spans UTF-8 válidos y cero panic.

### 3.2 Parser — buena base manual, no lenguaje completo

**Implementado observado**
- Parser de expresiones con precedencia/associatividad y límites de profundidad.
- Parser de programa separado en program.rs, layout/indentación, bloques, funciones, declaraciones, contratos y efectos.
- Spans y acumulación de diagnósticos.

**Bloqueadores**
- Publicar una gramática EBNF/PEG normativa para el subset realmente implementado.
- Corregida precedencia unaria respecto a potencia/multiplicación y añadidas pruebas; sigue pendiente una tabla declarativa única compartida por lexer/parser/semántica.
- Añadidos tests de prefijos truncados y acumulación multi-error; falta cobertura exhaustiva de puntos de sincronización y garantizar que ningún AST parcial alcance semántica como válido.
- Añadir AST sólo cuando existan reglas semánticas y lowering: structs/enums, genéricos, patrones, indexing/fields, closures, módulos, async, etc.
- Golden tests de AST/diagnósticos y fuzzing de fuentes truncadas/adversarias.

### 3.3 Resolución y semántica — base funcional, arquitectura por unificar

**Implementado observado**
- Resolución a SymbolId, scopes, mutabilidad, chequeo de tipos numéricos, retornos/flujo, efectos y contratos.
- HIR vuelve a validar símbolos, tipos, flujo, contratos y efectos.

**Brechas críticas**
- `semantic.rs` y HIR comparten `types::Type`; `SemanticModel` publica firmas/tipos de declaraciones por SymbolId y HIR los verifica. La PR #15 migró los lookups semánticos principales a `SymbolId`; faltan TypeContext/TypeId cuando los tipos compuestos lo justifiquen, emisión directa de tipos de expresión por el checker y ajustes.
- Resolver, SemanticModel y checker principal usan `SymbolId` para scopes, funciones, referencias, declaraciones, inferencia de retornos y efectos. `dataflow::analyze` conserva una API histórica name-keyed, fuera del pipeline semántico principal.
- Diferenciar ErrorType, inferencia pendiente y tipo dinámico; nunca permitir que Unknown funcione como comodín de compatibilidad en una frontera aceptada.
- Convertir el análisis estructurado de flujo a análisis CFG para inicialización definitiva, retornos, break/continue y loops.
- Especificar conversiones, inferencia, subtipado, nulabilidad, ADTs, genéricos, traits, closures y overloads antes de implementarlos.
- Definir el álgebra de efectos: composición, propagación, polimorfismo, handlers y autoridad.
- Formalizar el lenguaje de contratos: ámbito, evaluación, llamadas, overflow, cuantificación y estados de prueba.

### 3.4 HIR — frontera válida para el subset
- `src/types.rs` es el modelo source-level canónico compartido por semantic/HIR; la duplicación de enums está cerrada e integrada en `main` mediante PR #14.

**Fortalezas**
- AST separado; símbolos resueltos a IDs; tipos por expresión; spans, módulos, efectos, contratos y política numérica.
- Mantiene control estructurado y no mezcla decisiones de ISA.
- Tiene HirProgram::validate.

**Brechas**
- Tipos compuestos/nominales, ADTs, genéricos, traits, funciones, closures y referencias.
- Imports, visibilidad, interfaces, ciclos y resolución multiarchivo.
- Error type distinto de Unknown y modelo canónico de tipos.
- Validación de módulos/visibilidad completa y pruebas independientes del lowerer.

### 3.5 THIR — preparar interfaces, no crear un clon vacío
- Arquitectura y criterios de aceptación: [`docs/19_CANONICAL_TYPES_AND_THIR.md`](19_CANONICAL_TYPES_AND_THIR.md).

La decisión de no añadir THIR por moda se mantiene. Crear THIR por body cuando patrones/exhaustividad, coerciones, métodos/overloads, autoref/autoderef, closures/capturas, temporales/drop o async/await necesiten una representación totalmente tipada y desazucarada.

Antes de implementarla deben existir:
- tipos canónicos y categorías de valor (place/value/borrow);
- reglas semánticas definidas para las features disparadoras;
- mapping HIR↔source y spans;
- body owner e identidad estable;
- verifier de tipos, categorías de valor, captures, exhaustividad y scopes;
- lifecycle temporal y medición de memoria;
- tests diferenciales THIR→MIR frente al modelo semántico de referencia.

### 3.6 MIR — base SSA real, todavía no memoria/ownership general

**Fortalezas**
- CFG, terminadores, block arguments SSA, verificación de definiciones/usos, dominancia, tipos, llamadas, aristas y retornos.
- Intérprete MIR y generación de VCs.

**Brechas**
- Place/projections, storage live/dead, load/store, aggregates.
- Move/copy/borrow/end-borrow/drop, inicialización y análisis de loans.
- Efectos operacionales y edges normal/error/unwind/cancel.
- ADTs/discriminants/switch, atomics, volatile, intrinsics y coroutine state.
- Debug scopes/locations/unwind.
- Pass manager con preconditions/postconditions/preserved analyses y verifier antes/después.

### 3.7 LIR — actualmente frontera experimental, no LIR de máquina madura

- LIR preserva CFG/SSA/contracts, pero es casi un espejo de MIR.
- Operadores como +, * y otros se transportan como String, no como opcodes tipados.
- LirProgram::verify convierte la LIR de vuelta a MIR para reutilizar el verificador MIR. Es mejor que duplicar lógica, pero no es un kernel LIR independiente.
- No hay legalización completa de dominios BigInt/Decimal/quantized/intervalos, memoria ni llamadas.
- B09 requiere LIR neutral de operaciones primitivas tipadas y un legalizer explícito antes de selección.

## 4. B09: situación técnica y límites

| Subbloque | Evidencia de código observada | Estado honesto |
|---|---|---|
| B09.1 Target/ABI | TargetSpec para Linux x86-64/System V y Android AArch64/AAPCS64, data layout básico y API Android. | Parcial: faltan descriptors versionados completos, scalar layout, register classes, reloc model, features y fixtures ABI. |
| B09.2 LIR | LIR propia y verificación mediante adaptación a MIR. | Experimental: todavía demasiado isomórfica a MIR. |
| B09.3 Selection | Selector x86-64/AArch64, preserva NumericContract y rechaza lowering no soportado. | Parcial: faltan tablas/patrones completos y legalización previa. |
| B09.4 Regalloc | Liveness CFG, intervalos conservadores, linear scan, caller/callee-saved y slots lógicos. | Parcial: no hay spill/reload real, eviction/splitting ni parallel-copy resolution. |
| B09.5 Frames | Plan de frame y emisión leaf de prologue/epilogue con registros callee-saved. | Parcial: no integra spills/locales/outgoing args ni todos los exits. |
| B09.6 Object/calls | ELF64 ET_REL, símbolos básicos y calls locales directas parcheadas por layout. | Parcial: sin relocations externas ni ABI general; readelf/objdump verifican el objeto local. |
| B09.7 Linker/runtime | No hay driver de linker/runtime completo observado. | No iniciado/parcial según roadmap. |
| B09.8 Debug/unwind | Spans fuente disponibles en IR; no debug info/unwind completo. | No iniciado. |

**Regla de cierre B09:** generar, enlazar, ejecutar y depurar binarios reales en targets declarados, incluyendo Android ARM64/Bionic. Un objeto ET_REL leaf no cierra B09.

## 5. Contratos de aceptación transversales

Cada etapa debe tener verifier que falle cerrado y devuelva errores estructurados. Un pase no puede asumir que su input está bien sólo porque lo produjo otro pase.

1. **Correctness:** verifier de IR; pruebas positivas y negativas; mutation/property testing sin panic.
2. **Semantic preservation:** intérprete de referencia y differential tests para cada lowering/pase; para claims formales, prueba de preservación real.
3. **Source fidelity:** spans UTF-8, source IDs, mapping de nodos desazucarados, diagnósticos golden.
4. **Robustness:** fuzzing con semillas reproducibles, límites de tamaño/profundidad y cero loops infinitos.
5. **Determinism:** misma entrada/configuración produce AST/HIR/MIR/diagnósticos equivalentes byte-a-byte en dumps normalizados.
6. **Performance:** benchmarks por fase, throughput, latencia, memoria pico; Linux x86-64 y Termux ARM64.
7. **Incrementality:** invalidación transitiva correcta, cache keys versionadas, tests que cambian una unidad y comprueban qué queries se recalculan.
8. **Backend:** verificar LIR, Machine IR, asignación, frames, relocations y ELF con herramientas externas; ejecutar fixtures reales.
9. **Security:** core safe Rust; entradas malformadas no panic; no invocar herramientas externas mediante shell string.
10. **Release gate:** cargo fmt --check, Clippy -D warnings, todos los test targets, tests sin fail-fast, release, CLI smoke, git diff --check, Android Bionic check y SHA exacto reportado.

No se asignan umbrales de rendimiento absolutos sin baseline medido. No se convierte UNKNOWN en PASS.

## 6. Orden de ejecución paralela

### Track A — Frontend / HIR
1. Definir SourceMap/SourceId y diagnósticos estructurados.
2. Formalizar Unicode XID/NFC/security y fidelidad de literales.
3. Congelar gramática del subset y alinear lexer/parser/AST.
4. Con SymbolId/Resolution ya integrados en el checker principal (PR #15), hacer que el checker produzca `TypeckResults` por body y registrar tipos/ajustes por identidad owner-local almacenada en HIR.
5. Ampliar resolución multiarchivo/imports antes de ampliar sintaxis.

### Track B — MIR / ownership
1. Definir Place/projections y operaciones de memoria.
2. Añadir definite initialization y move paths.
3. Diseñar borrow/loan model y regions; no anunciar borrow checking hasta tener verifier y corpus.
4. Incorporar drops y edges de error/cancelación.
5. Añadir ADTs y pattern-switch sólo tras el sistema de tipos.

### Track C — LIR / Machine IR
1. Reemplazar operadores String por enums/opcodes tipados.
2. Separar LIR neutral, legalization y Machine IR.
3. Ampliar spill/reload y parallel copies a CFG/ABI general con pruebas diferenciales.
4. Completar relocations externas, symbols/visibility, ABI general y runtime/linker.
5. Linker/runtime/debug/unwind.

### Track D — THIR
1. Mantener el diseño y los contratos de docs/15_IR_DESIGN_AND_ACCEPTANCE.md.
2. Construirla sólo cuando el Track A/B tenga al menos una feature disparadora y reglas semánticas cerradas.
3. Implementar THIR verifier y lowering diferencial.

Los tracks comparten contratos de tipos, spans, efectos, source mapping y pruebas; no deben crear sistemas paralelos incompatibles. Los cambios se integran en lotes revisables sobre work/b09-foundation.

## 7. Fuentes primarias consultadas

### Compiladores e IR
- Rust compiler overview: https://rustc-dev-guide.rust-lang.org/overview.html
- Rust lexer/parser: https://rustc-dev-guide.rust-lang.org/the-parser.html
- Rust HIR: https://rustc-dev-guide.rust-lang.org/hir.html
- Rust THIR: https://rustc-dev-guide.rust-lang.org/thir.html
- Rust borrow checker: https://rustc-dev-guide.rust-lang.org/borrow_check.html
- Rust name resolution: https://rustc-dev-guide.rust-lang.org/name-resolution.html
- Swift compiler architecture: https://www.swift.org/documentation/swift-compiler/
- Swift SIL: https://github.com/swiftlang/swift/blob/main/docs/SIL/SIL.md
- Swift Ownership SSA: https://github.com/swiftlang/swift/blob/main/docs/SIL/Ownership.md
- Go language specification: https://go.dev/ref/spec
- Go compiler pipeline: https://go.dev/src/cmd/compile/README
- Go SSA backend: https://go.dev/src/cmd/compile/internal/ssa/README
- Clang diagnostics: https://clang.llvm.org/diagnostics.html
- Clang internals: https://clang.llvm.org/docs/InternalsManual.html
- LLVM Language Reference: https://llvm.org/docs/LangRef.html
- LLVM GlobalISel pipeline: https://llvm.org/docs/GlobalISel/Pipeline.html
- MLIR Language Reference: https://mlir.llvm.org/docs/LangRef/
- MLIR dialect conversion: https://mlir.llvm.org/docs/DialectConversion/
- MLIR canonicalization: https://mlir.llvm.org/docs/Canonicalization/

### Sistemas de tipos, ownership y verificación
- Kotlin type system: https://kotlinlang.org/spec/type-system.html
- Haskell 2010 Report: https://haskell.foundation/haskell-2010-revised-report/introduction.html
- OCaml pattern matching diagnostics: https://ocaml.org/docs/common-errors
- Python lexical analysis: https://docs.python.org/3/reference/lexical_analysis.html
- Blood language: https://github.com/anomalyco/blood/blob/dev/docs/guide/language.md
- Blood ownership: https://github.com/anomalyco/blood/blob/dev/docs/guide/ownership.md
- Blood effects: https://github.com/anomalyco/blood/blob/dev/docs/guide/effects.md
- Rattle: https://github.com/anthropics/rattle/blob/main/rattle/README.md
- AnTT: https://github.com/anthropics/rattle/blob/main/antt/README.md
- SPARK Proof Manual: https://docs.adacore.com/sparkdocs-docs/Proof_Manual.htm
- CompCert: https://compcert.org/doc/

### Advertencias de interpretación
- Rattle y Blood son referencias de investigación, no equivalentes a estándares maduros de producción: Rattle se declara research preview/no auditado; Blood se declara early pre-alpha y reconoce brechas en ownership.
- CompCert ofrece un estándar formal mucho más fuerte que pruebas de regresión; no afirmar que Aflyx hereda su garantía.
- Rust/Swift/LLVM/MLIR son proyectos de escala y madurez muy superiores; Aflyx debe adoptar sus invariantes por etapas, no copiar sus volúmenes o complejidad.
- Esta auditoría es estática. La validación ejecutable del HEAD de la rama sigue pendiente de toolchain Rust y CI.

## 8. Estado de validación del frontend

- CI #902 validó el SHA `0915eea2198f539494e4b02c0e01f582d8e00dcb`: fmt, Clippy estricto, 297 tests, release, CLI smoke, diff y Android ARM64/Bionic pasaron.
- Ese run cubre lexer XID/NFC, escapes, precedencia, recuperación y las reparaciones B09 de esa revisión.
- CI #910 también validó la unificación de `src/types.rs` en semantic/HIR. `SemanticModel` y el verificador cruzado HIR añadidos después de ese SHA quedan pendientes de CI actual.
- La existencia de tests nuevos no constituye evidencia hasta que el SHA exacto complete todos los jobs.

## 9. Historial de validación de B09

- SHA inicial de la PR: 278bfad7bc1f9767cc87eeb28bc32edfa24aceac.
- Run #882: FAILURE en formato, Clippy, compilación/tests y Android ARM64/Bionic.
- Causas confirmadas en logs: formato pendiente en benches/backend, patrón de operands con tipo Option incorrecto en el encoder, variable no utilizada en TargetError y whitespace introducido en documentos.
- Correcciones aplicadas en work/b09-foundation: formato Rust de los archivos reportados, extracción correcta de SelectedOperand::Value, uso del campo de InvalidCpuFeature y limpieza de trailing whitespace/EOF en documentación.
- La corrección no se considera validada hasta que un nuevo run complete todos los jobs sobre el nuevo HEAD. El primer run no se reutiliza como evidencia de éxito.


## 10. Actualización de investigación primaria — 2026-12-26

- **rustc:** HIR precede al type checking; THIR se construye después de typeck y antes de MIR cuando hace falta una representación plenamente tipada/desazucarada. El MIR type checker recoge restricciones de regiones para borrowck; no es una segunda pasada genérica de tipos. Las queries permiten invalidación/cache incremental por unidad semántica. Fuentes: https://rustc-dev-guide.rust-lang.org/overview.html y https://rustc-dev-guide.rust-lang.org/borrow_check/type-check.html
- **Swift:** el type checker separa constraint generation, constraint solving y solution application; la última fase hace explícitos overloads y conversiones. El solver limita normalmente el alcance a expresión/statement para mantener tiempos y diagnósticos. Fuente: https://github.com/swiftlang/swift/blob/main/docs/TypeChecker.md
- **MLIR:** conversiones se definen con Conversion Target, Rewrite Patterns y Type Converter; la legalización debe ser una frontera explícita y verificable. Fuentes: https://mlir.llvm.org/docs/DialectConversion/ y https://mlir.llvm.org/docs/TargetLLVMIR/
- **Rattle:** AnTT es un proof assistant de teoría de tipos; las obligaciones se elevan sobre MIR y el backend forma parte de la historia de preservación. El frontend source→MIR permanece en la base de confianza. Rattle se declara research preview/no auditado. Fuentes: https://github.com/anthropics/rattle y https://github.com/anthropics/rattle/blob/main/antt/README.md
- **Blood:** el proyecto vigente es anomalyco/blood; documenta needs/fails, ownership, concurrencia estructurada e incrementalidad direccionada por definiciones, pero sigue en early pre-alpha y declara gaps de ownership. Su lista de targets Linux requiere glibc; no demuestra Android Bionic/Termux. Fuente: https://github.com/anomalyco/blood

**Decisión de arquitectura:** Aflyx conserva sus IR propias y los verifiers por etapa. `TypeckResults` actual es un índice/verifier post-HIR, no el output directo del checker. La migración principal del checker a `SymbolId` ya está implementada y validada; lo pendiente es que el checker emita tipos/ajustes directamente y que HIR almacene IDs de expresión owner-local. El verifier Typeck también comprueba operadores unarios/binarios de forma independiente. Después, HIR + TypeckResults verificados deben ser la única entrada a MIR. THIR permanece condicionada a necesidades semánticas reales. Ver el diseño y los criterios en `docs/19_CANONICAL_TYPES_AND_THIR.md`.

**Límite de evidencia:** estas comparaciones son investigación documental. No certifican equivalencia de Aflyx con rustc, Swift, MLIR, Rattle o Blood ni sustituyen tests/CI del SHA exacto.


## 11. Investigación ampliada de referencias del roadmap — 2026-12-26

### Go: desazucarado, SSA genérica y lowering por target

El pipeline documentado de Go ordena primero evaluación y temporales, desazucara construcciones complejas, convierte a SSA genérica y aplica pases machine-independent. Después un lowering dependiente de arquitectura reemplaza operadores genéricos, aplica optimizaciones específicas, asigna registros y organiza stack frames antes de emitir código. Los valores/bloques SSA usan IDs secuenciales que no pretenden representar nombres fuente.

**Decisión Aflyx:** separar lowering neutral de legalización por target; los IDs de valores SSA son identidades de IR, no nombres de variables. Mantener source mapping/debug metadata aparte. El pass manager debe documentar precondiciones, invariantes y qué análisis conserva cada pase.

Fuentes:
- https://go.dev/src/cmd/compile/README
- https://go.dev/src/cmd/compile/internal/ssa/README

### Kotlin: null safety y smart casts son análisis de flujo

Kotlin distingue tipos nullable y non-nullable; las conversiones implícitas se limitan principalmente a upcasts seguros. Sus smart casts dependen de análisis de flujo sobre CFG y sólo afectan sinks estables; no basta con ver una condición local si el valor puede cambiar o ser invalidado por aliasing.

**Decisión Aflyx:** diseñar nulabilidad como parte del sistema canónico de tipos y los refinamientos como resultados de dataflow por CFG. Definir qué bindings son estables y cuándo una escritura/alias invalida un refinamiento. No permitir conversiones implícitas inseguras.

Fuentes:
- https://kotlinlang.org/spec/type-system.html
- https://kotlinlang.org/spec/type-inference.html

### Haskell: polimorfismo y sobrecarga no son sólo genéricos

Haskell 2010 parte de inferencia/polimorfismo Hindley–Milner y añade type classes para sobrecarga estructurada. Sus patrones y expresiones case tienen reglas de tipado y semántica; las alternativas deben producir tipos compatibles y el orden de matching/guards forma parte de la semántica.

**Decisión Aflyx:** no llamar genéricos a un simple parámetro de tipo ni sobrecarga a un dispatch por nombre. Antes de traits/typeclasses deben existir variables de tipo, constraints, resolución coherente de instancias, reglas de ambigüedad y límites de inferencia. Antes de pattern matching deben definirse constructores, binding, guards y exhaustividad.

Fuentes:
- https://haskell.foundation/haskell-2010-revised-report/declarations.html
- https://haskell.foundation/haskell-2010-revised-report/expressions.html

### OCaml: exhaustividad y redundancia son análisis semánticos

El compilador de OCaml detecta patrones no exhaustivos y ramas redundantes/inutilizables. La recomendación oficial es enumerar constructores explícitos en vez de añadir catch-all innecesarios, para que un nuevo constructor vuelva visible la omisión.

**Decisión Aflyx:** cuando existan ADTs y patterns, añadir análisis de exhaustividad y redundancia sobre el tipo real; las pruebas negativas deben comprobar tanto missing cases como unreachable cases. No introducir un catch-all como escape que oculte una matriz incompleta.

Fuentes:
- https://ocaml.org/docs/common-errors
- https://ocaml.org/docs/guidelines

### Python: política Unicode de identificadores debe ser normativa

Python normaliza identificadores a NFKC durante el análisis léxico y define conjuntos XID_Start/XID_Continue derivados de propiedades Unicode, con versión de Unicode ligada a su base de datos. La normalización es léxica, no una transformación general de strings en runtime.

Aflyx actualmente usa XID/NFC en su lexer. No se debe cambiar a NFKC sólo por copiar Python: NFKC fusiona más variantes de compatibilidad. Debe decidirse explícitamente la forma canónica, la versión Unicode, la detección de confusables, bidi controls y el comportamiento de nombres en módulos/FFI. Los tests deben cubrir equivalencias y colisiones entre declaraciones y referencias.

Fuentes:
- https://docs.python.org/3/reference/lexical_analysis.html
- https://peps.python.org/pep-0672/

### Zig: declarar tiers de soporte por target

Zig publica niveles de soporte. Tier 1 busca que las features no experimentales funcionen y que el compilador genere machine code sin LLVM; Tier 2 exige abstracciones de stdlib y CI de module tests; Tier 3 permite backend externo como LLVM; Tier 4 puede limitarse a emitir assembly o C. El objetivo de cero tests deshabilitados para Tier 1 está documentado como requisito futuro post-1.0, no como condición ya satisfecha en toda versión actual.

**Decisión Aflyx:** cada target tendrá un estado explícito: experimental, cross-compile-only, stdlib-tested o native-validated. Android ARM64/Bionic no se marcará como soportado por tener un target triple o compilar un crate; requiere sysroot/ABI, linker, runtime y ejecución real en Termux. El CI de cross-check y el test en dispositivo son evidencias distintas.

Fuente:
- https://ziglang.org/intro/platform-support/

### SPARK: contratos generan VCs por caminos y dependen de invariantes

SPARK describe VCs como obligaciones asociadas a caminos entre cutpoints: precondición, postcondición y assertions. El razonamiento se puede expresar mediante weakest preconditions; loops requieren invariantes/cutpoints adecuados. La prueba modular de un caller asume el contrato del callee, por lo que cambiar la especificación de una función obliga a revisar sus callers.

**Decisión Aflyx:** cada VC debe conservar owner, span, path condition, hipótesis, conclusión, estado y dependencias de contratos llamados. Separar PROVEN, REFUTED con contraejemplo y UNKNOWN. Los invariantes de loop y las pre/postcondiciones son parte del sistema de prueba, no comentarios.

Fuente:
- https://docs.adacore.com/sparkdocs-docs/Proof_Manual.htm

### CompCert: el teorema tiene una frontera exacta

CompCert prueba preservación semántica entre AST fuente de CompCert C después de preprocessing/parsing/typechecking/elaboration y AST de ensamblador antes de ensamblar/enlazar. El teorema permite que el compilador rechace programas y afirma que el comportamiento observable del código generado pertenece a los comportamientos permitidos por el programa fuente.

**Decisión Aflyx:** no llamar “verificado formalmente” a un backend sólo porque tenga verifier y differential tests. El objetivo debe formularse por fronteras: semántica de MIR, preservación de cada lowering, y más adelante un teorema compuesto sobre un subconjunto definido. El parser/frontend y assembler/linker sólo quedan cubiertos si se incluyen explícitamente en la prueba.

Fuentes:
- https://compcert.org/doc/
- https://compcert.org/man/manual001.html

### Resultado transversal

Los proyectos de referencia no comparten una única arquitectura ni el mismo nivel de madurez. Aflyx adopta invariantes concretos: identidades separadas de nombres, tipos/ajustes explícitos, CFG para refinamientos, legalización por target, pruebas por caminos, verifiers en fronteras y niveles honestos de soporte por target. Ninguna referencia justifica anunciar features que Aflyx todavía no implementa.


## Estado posterior a PR #15 y endurecimiento del verifier — 2026-12-26

La base integrada en `main` incluye la migración de las rutas semánticas principales a `SymbolId`: scopes/bindings, funciones, parámetros, declaraciones, referencias, asignaciones, inferencia de retornos, efectos y propiedad de parámetros CFG. CI #950 validó el SHA de PR #15 y CI #951 validó el commit integrado `20c2652b30e810e2b7f692aad1cce797ca53539d`; ambos jobs del run #951 (Linux x86_64 y Android ARM64/Bionic) terminaron SUCCESS.

No confundir este resultado con Typeck terminado: `TypeckResults::from_hir` sigue construyéndose después de HIR y sus IDs ordinales no están embebidos en los nodos HIR. La rama `work/typeck-verifier-hardening` añade un chequeo independiente de compatibilidad para operadores unarios y binarios y regresiones que mutan HIR para comprobar el rechazo de tipos incoherentes. Este incremento requiere su propio CI sobre el SHA exacto antes de declararse validado.

La investigación primaria vigente respalda separar identidad de nodo owner-local y claves de query incremental (rustc HIR); producir resultados del checker en una fase explícita de solución/aplicación, incluyendo conversiones (Swift); y declarar legalidad/conversiones mediante targets y TypeConverters en vez de conversiones implícitas dispersas (MLIR). Fuentes: https://rustc-dev-guide.rust-lang.org/hir.html, https://github.com/swiftlang/swift/blob/main/docs/TypeChecker.md y https://mlir.llvm.org/docs/DialectConversion/.

## Implementación posterior: identidad de expresión HIR — PR #16

La rama work/typeck-verifier-hardening introduce HirOwnerId y HirExprId en cada HirExpr. HirLowerer::lower_expr asigna la identidad directamente al entrar en la expresión y antes de bajar operandos/argumentos; los contadores se reinician por función (SymbolId) y por principal. TypeckResults consume la identidad que HIR ya transporta y verifica owner/ordinal. Se elimina el recorrido mutador post-lowering. El análisis de contratos conserva la identidad de origen al crear sustituciones temporales.

La decisión sigue el modelo de rustc de HirId compuesto por owner y local_id, pero no afirma estabilidad entre ediciones. rustc diferencia IDs locales de HIR y DefPathHash/fingerprints usados para cachear definiciones y queries. Aflyx debe mantener la misma separación conceptual: identidad del nodo en la sesión actual versus identidad/versionado incremental.

El bloque previo de HIR/Typeck/MIR metadata y la primera selección de extensiones pasó CI #994 sobre SHA `4f626fed7f7cda5d2b3369f924f85e44f1c2d436`. La corrección actual limita el destino a 64 bits, valida loads signed/unsigned de 8/16/32/64 bits, permite moves canonicalizados y corrige el MOV r32 de zero-extension. El CI de esta corrección debe evaluarse sobre el SHA exacto de PR #16; no hereda el resultado #994.

Fuentes primarias:
- https://rustc-dev-guide.rust-lang.org/hir.html
- https://rustc-dev-guide.rust-lang.org/queries/incremental-compilation-in-detail.html
- https://github.com/swiftlang/swift/blob/main/docs/TypeChecker.md
- https://mlir.llvm.org/docs/DialectConversion/
- Rust MIR and explicit cast rvalues: https://rustc-dev-guide.rust-lang.org/mir/index.html and https://doc.rust-lang.org/stable/nightly-rustc/rustc_middle/mir/enum.Rvalue.html
- Swift typed AST to raw/canonical SIL pipeline: https://www.swift.org/documentation/swift-compiler/ and https://github.com/swiftlang/swift/blob/main/docs/SIL/SIL.md
- Intel SDM, MOVSX/MOVSXD/MOVZX: https://www.intel.com/content/www/us/en/developer/articles/technical/intel-sdm.html
- Arm A64 ISA, SBFM/UBFM: https://developer.arm.com/documentation/ddi0602/latest


## Implementación de casts enteros exactos en selección/codificación — 2026-12-27

La siguiente iteración de PR #16 implementa una primera legalización nativa de conversiones enteras exactas para x86-64 y AArch64:

- La selección acepta únicamente conversiones enteras de ampliación con ConversionKind::Exact, fuente de 8/16/32 bits y destino exactamente de 64 bits. Verifica compatibilidad según NumericType::conversion_to, tipo real del operando y resultado LIR; rechaza destinos 8/16/32 para evitar codificar un resultado de 64 bits con un tipo lógico más estrecho.
- Para origen con signo selecciona extensión con signo; para origen sin signo selecciona extensión con ceros. Los loads inmediatos de 8/16/32/64 bits validan el rango y canonicalizan el valor en registros de 64 bits; los movimientos mantienen esa representación. Se preserva NumericContract en la instrucción seleccionada.
- x86-64 emite MOVSX/MOVSXD o MOVZX; para U32→64 usa MOV r32,r/m32 con el orden de operandos correcto para limpiar la mitad alta. AArch64 emite SBFM/UBFM equivalentes.
- Tests verifican extensiones signed/unsigned de fuente 8/16/32 en ambas arquitecturas, cargas pequeñas fuera de rango, rechazo de destino no-64 y una función MIR leaf con I32/U32→I64 compilada a bytes x86-64 y palabras AArch64.
- Todavía no se habilitan casts narrowing, checked, saturating, float, decimal, racional, complejo, intervalos ni I128. Deben permanecer rechazados hasta implementar y probar su semántica exacta, incluidos traps/rangos/redondeo.

### Lectura comparativa actualizada

- Rust/rustc: MIR es CFG sin expresiones anidadas y con tipos explícitos; sus casts son operaciones MIR, no conversiones implícitas que el backend invente. Aflyx sigue esta dirección, pero aún no tiene borrow checker ni ownership MIR completos. Fuente: https://rustc-dev-guide.rust-lang.org/mir/.
- Swift/SIL: distingue AST tipada, SIL raw, transformaciones obligatorias que establecen SIL canonical y optimización posterior. Aflyx necesita formalizar estados equivalentes cuando tenga moves, drops, closures y borrowing; no debe crear THIR/SIL-like stages sin una necesidad semántica demostrable. Fuente: https://www.swift.org/documentation/swift-compiler/.
- MLIR: conversiones guiadas por target legal, patrones de reescritura y TypeConverter; Aflyx adopta legalización explícita y fail-closed, aunque todavía no posee un framework general de conversion patterns. Fuente: https://mlir.llvm.org/docs/DialectConversion/.
- LLVM: diferencia trunc, zext y sext; la extensión con ceros rellena bits altos con cero y la extensión con signo replica el bit de signo. Aflyx implementa sólo el caso widening entero exacto de esta familia, no toda la tabla de conversiones LLVM. Fuente: https://llvm.org/docs/LangRef.html.
- Rattle: su repositorio se declara research preview/no mantenido, no auditado, sólo x86-64 Linux y con lenguaje/stdlib incompletos; su backend verificado y AnTT son una referencia de arquitectura, no una feature que Aflyx pueda atribuirse. Fuente: https://github.com/anthropics/rattle.
- Blood: el README vigente advierte early pre-alpha y gaps conocidos en ownership; sus targets Linux exigen glibc 2.27+, por lo que no demuestra compatibilidad Android/Bionic/Termux. Sus ideas de effects/needs-fails, structured concurrency e incrementalidad son referencias a validar, no evidencia de madurez equivalente. Fuente: https://github.com/anomalyco/blood.
- Go: mantiene una especificación pública en EBNF y compatibilidad de lenguaje Go 1; Aflyx necesita congelar y versionar una gramática normativa, además de reglas de compatibilidad por edición. Fuente: https://go.dev/ref/spec.

### Qué falta para competir como lenguaje general

La brecha no se cierra acumulando sintaxis. Aflyx necesita completar, especificar y medir al menos estos frentes:

1. Lenguaje normativo: gramática EBNF versionada, reglas de evaluación/overflow/conversiones, módulos multiarchivo, imports/ciclos, visibilidad, package manager, edición y política de compatibilidad.
2. Sistema de tipos: ErrorType/InferVar/DynamicType separados, unificación, ADTs/enum/struct, genéricos, traits/interfaces, bounds, associated types, const generics, closures/capturas, inferencia controlada y diagnóstico de tipos.
3. Memoria y recursos: ownership/moves/borrows/lifetimes, drop elaboration, alias analysis, FFI seguro y frontera unsafe auditada. Hoy no debe anunciarse seguridad de memoria completa.
4. Control y efectos: Resultado/Opcion, propagación, efectos/capacidades, handlers, async/await, structured concurrency, cancelación, atomics y memory model formalizado.
5. IR y verificación: MIR ownership-aware, borrow checker, dataflow CFG, contracts/VC con PROVEN/REFUTED/UNKNOWN, loop invariants, solver escalable y explicación de pruebas; THIR sólo si el desazucarado tipado lo exige.
6. Backend real: completar selección y codificación por target, ABI/argumentos/retornos, stack maps/unwind/debug info, linker/object formats, register allocation robusta, legalización I128/float/SIMD, optimizaciones y preservación de contratos.
7. Plataformas: Linux glibc, Android ARM64/Bionic nativo, Windows y macOS con estados de soporte independientes. Cross-compilation no sustituye pruebas de ejecución nativa en dispositivo.
8. Biblioteca estándar científica: unidades dimensionales, precisión/tolerancias, racionales/decimales, complejos, intervalos con redondeo dirigido, álgebra lineal/tensores, diferenciación automática, ODE/PDE, estadística, GPU/CUDA y formatos científicos. El núcleo debe seguir ligero y cargar bibliotecas especializadas sólo cuando se usan.
9. Herramientas y ecosistema: formatter, LSP, debugger, test runner, docs, package manager, build system, profiler, sanitizers/fuzzing, reproducible builds, supply-chain security y migraciones.
10. Competitividad demostrable: benchmarks públicos y reproducibles de compile-time, incrementalidad, runtime, memoria, tamaño de binario, latencia, seguridad y productividad; comparar mismos algoritmos, flags, hardware y dependencias frente a Rust/Go/Zig/C++/Swift/Kotlin/Python según dominio.

Criterio honesto: Aflyx no será mejor que todos por diseño ni por cantidad de features. Sólo podrá afirmarlo en dominios medidos, con suites comparables y garantías verificables. El objetivo debe ser superioridad por dominio y una experiencia general consistente, no una promesa absoluta imposible de demostrar.

## Investigación B09 siguiente: llamadas y ABI

La siguiente ampliación del backend no debe inventar una convención común. \`TargetSpec\` ya distingue \`SystemV64\` y \`Aapcs64\`; B09 debe convertir esos perfiles en reglas tipadas consumidas por selección, asignación, frames, encoder y object writer.

### System V AMD64

- Los primeros seis argumentos INTEGER se asignan, en orden, a RDI, RSI, RDX, RCX, R8 y R9; los retornos INTEGER usan RAX y, cuando el tipo lo requiere, RDX.
- RBX, RBP y R12–R15 son preservados por el callee; los demás registros generales habituales son caller-clobbered. RSP debe estar alineado a 16 bytes inmediatamente antes de ejecutar CALL.
- La zona red-zone de 128 bytes sólo es una optimización de funciones leaf bajo el ABI System V; Aflyx no debe depender de ella para funciones que llaman ni para el target Android.

### AAPCS64

- X0–X7 transportan argumentos y resultados generales; X8 tiene el rol de indirect result location. X19–X28 son callee-saved; X29 es frame pointer y X30 es link register.
- SP debe permanecer alineado a 16 bytes en accesos a memoria mediante SP y en interfaces públicas. BL/BLR escriben el retorno en X30; una función no-leaf debe preservar su LR antes de ejecutar otra llamada.
- X16/X17 son registros temporales de veneer/PLT y no deben reservarse como valores vivos a través de una llamada.

### Primer subset Aflyx que se puede implementar sin fingir soporte completo

1. Aceptar inicialmente parámetros y retornos INTEGER/Bool de hasta 64 bits; como máximo seis argumentos en System V64 y ocho en AAPCS64. Rechazar argumentos stack, agregados, varargs y FP hasta implementar sus reglas.
2. Generar movimientos paralelos de argumentos de llamada y parámetros de entrada. El algoritmo debe resolver ciclos con scratch reservado o spill temporal; no emitir una secuencia ingenua que destruya argumentos aún no copiados.
3. Marcar los valores vivos a través de CALL/BL como caller-clobbered y asignarlos a callee-saved o spill; el análisis de liveness ya identifica valores que cruzan llamadas, pero falta conectarlo con lowering/codificación real.
4. Guardar/restaurar los registros callee-saved usados. Para AAPCS64, guardar X30 en toda función no-leaf; mantener SP alineado a 16 bytes en prologue, outgoing area y epilogue.
5. Emitir relocations explícitas para llamadas: \`R_X86_64_PLT32\`/\`PC32\` en ELF x86-64 y \`R_AARCH64_CALL26\` en ELF AArch64. No parchear símbolos externos como si fueran direcciones locales; el object writer debe conservar símbolo, tipo y addend.
6. Implementar llamadas internas primero; después símbolos externos y linker driver. Stack arguments, retornos agregados, floats, varargs, unwind y debug info siguen siendo etapas separadas.

Fuentes primarias:
- x86-64 System V psABI: https://gitlab.com/x86-psABIs/x86-64-ABI
- System V AMD64 ABI reference: https://refspecs.linuxfoundation.org/elf/x86_64-SysV-psABI.pdf
- Arm AAPCS64 oficial: https://github.com/ARM-software/abi-aa/blob/main/aapcs64/aapcs64.rst
- LLVM Code Generator design and target lowering: https://llvm.org/docs/CodeGenerator.html


## 4. Addendum de implementación — 2026-12-27

**HEAD auditado en esta iteración:** rama work/typeck-verifier-hardening, commit 7329194b28fbc67323eace4a77b39e3fc2c29c0a. La evidencia de CI corresponde exactamente a ese SHA y debe actualizarse cuando cambie el HEAD.

### Avances demostrados en B09

- ABI escalar entero/booleano: clasificación de registros GPR y argumentos overflow en stack para System V AMD64 y AAPCS64. El test de encoder verifica dos slots de stack en caller y loads de los offsets entrantes correspondientes; esto no equivale a soporte de aggregates, floats, varargs o ABI externo completo.
- CFG/SSA: parámetros de bloques no-entry ahora se trasladan mediante edge stubs independientes por arista. La resolución de parallel copies elimina identidades, ordena movimientos acíclicos y rompe ciclos de 2/3 registros usando scratch reservado.
- Los edge stubs pueden transferir entre registros y spills, incluyendo ciclos mixtos; la codificación tiene cobertura para x86-64 y AArch64. Se mantienen los fallos cerrados ante scratch ocupado y tipos incompatibles.
- La rama se valida con cargo fmt, Clippy estricto, compilación de todos los test targets, suite completa, release build, CLI smoke, ELF checks y cargo check --target aarch64-linux-android. La prueba de AArch64 es de compilación/bytes, no ejecución en Android/Bionic.
- El smoke nativo x86-64 usa una función de nueve argumentos para atravesar dos slots de stack; el resultado aún no se contrasta con un oracle de salida, por lo que es una prueba de ejecución básica, no una prueba diferencial completa.

### Límites que siguen abiertos

- El encoder sigue siendo un subset: no implementar por ello el ABI general de aggregates, vectores, float/SIMD, variadics, callbacks, tail calls o interoperabilidad C general.
- Las llamadas locales se parchean dentro del módulo; el ELF writer todavía no emite relocations para símbolos externos, GOT/PLT, TLS, unwind ni debug info.
- El linking sigue dependiendo del toolchain del host; no existe todavía un linker Aflyx ni una matriz de ejecución nativa x86-64/AArch64 Android Bionic.
- Los edge stubs resuelven copias SSA; esto no constituye aún una prueba de preservación semántica de CFG, ownership/lifetimes, efectos o contratos hasta el código nativo.
- Deben añadirse pruebas diferenciales de ejecución con múltiples predecesores, loops/backedges, critical edges, spill cycles y valores observables; la suite de bytes no sustituye esas pruebas.


## 5. Validación posterior: CFG/SSA y ejecución nativa — 2026-12-27

**Snapshot:** 93d4533333f13f8a3e17968c7080132f71d1f222. **CI #1025:** SUCCESS en ambos jobs; 779 tests sin fallos, rustfmt, Clippy estricto, build de test targets, release, CLI smoke, ELF checks y cross-check Android ARM64/Bionic.

- Los parámetros de bloques no-entry se trasladan mediante edge stubs separados por arista. La resolución cycle-safe soporta movimientos acíclicos, ciclos de 2/3 registros, ciclos mixtos con spills y rechazo de scratch ocupado/tipos incompatibles.
- Tests de encoder cubren Jump y Branch con dos aristas, ciclos en registros y spills, para x86-64 y AArch64.
- El smoke Linux ejecuta un ejemplo que valida un merge SSA y un loop backedge mediante una condición de no terminación acotada por timeout. El ejemplo de llamada local ahora usa nueve argumentos, atravesando dos slots de stack.
- El objeto AArch64 se genera e inspecciona; el job Android compila el compilador para aarch64-linux-android. Ninguna de esas dos comprobaciones demuestra ejecución nativa de un programa Aflyx en Termux/Bionic.
- Siguen abiertos ABI general (float/SIMD/agregados/variádicos/FFI), relocations externas, GOT/PLT/TLS, linker/runtime general, DWARF/unwind, ownership/contratos hasta código nativo y corpus diferencial amplio.


## 6. Validación de retorno ABI en ejecución — 2026-12-27

**Snapshot:** 36ae2eef15d566891bf84f7291bda981c66076a7. **CI #1027:** SUCCESS; 779 tests sin fallos y ambos jobs completados.

- native_call.aflyx ahora usa nueve argumentos y consume el retorno del noveno (segundo slot overflow) en una condición de bucle. La ejecución está limitada a 2 segundos: un valor de retorno incorrecto no puede quedar como smoke silencioso, porque deja el proceso en el loop y hace fallar el job.
- native_branch_args.aflyx cubre un merge SSA de asignación mutable y un loop backedge con actualización de variable; también se ejecuta con timeout de 2 segundos.
- CI produce e inspecciona el objeto AArch64 de este ejemplo y compila el compilador para Android ARM64/Bionic. No se afirma ejecución del binario AArch64 en Android.


## 7. Aserción de retorno en smoke ABI — 2026-12-27

**Snapshot:** da1a8647f84b008b1ef0db22b05658be134620b7. **CI #1028:** SUCCESS en ambos jobs; 779 tests sin fallos.

- native_call.aflyx ya no descarta el retorno de la función de nueve argumentos: comprueba que el noveno parámetro (segundo slot overflow) vuelve al caller con el valor esperado. Un loop sentinel bajo timeout convierte un resultado incorrecto en fallo observable del CI.
- Se mantiene el límite de evidencia: ejecución nativa Linux x86-64; AArch64 sólo generación/inspección del objeto y compilación cruzada del compilador, no ejecución Bionic.


## 8. Critical edges y auditoría ELF independiente — 2026-12-27

**Snapshot:** 5793b8c682117f8986f16b813300b6ac256d01eb. **CI #1031:** SUCCESS; 780 tests sin fallos, ambos jobs completados.

- Se añade un caso CFG donde un branch tiene dos sucesores y uno de sus destinos también recibe una arista desde otro bloque; el critical edge se divide mediante un edge stub con parallel copies. El test valida el parcheo x86-64/AArch64.
- El smoke produce un ET_REL x86-64 de native_call y lo inspecciona independientemente: readelf verifica tipo, .text, símbolos y ausencia de relocations; objdump verifica una instrucción call; size reporta 516 bytes de texto para ese objeto.
- La ausencia de relocations es válida sólo porque las calls de esta unidad se resuelven localmente antes de escribir el objeto. No es soporte de relocations externas ni linker general.


## 9. Estado vigente del roadmap B09 — 2026-12-27

**Snapshot de código/documentación:** df384aa8a50fb0bf55327d793bb3cf4c36f0f4f8. **CI #1032:** SUCCESS, 780 tests, ambos jobs completados.

- Los parámetros de bloques no-entry, edge stubs, parallel copies, ciclos con spills, Jump/Branch y un critical edge están implementados para el subset entero/bool x86-64/AArch64.
- El smoke Linux ejecuta una llamada local de nueve argumentos y comprueba el retorno del segundo slot overflow; otro fixture ejecuta un merge SSA y loop backedge.
- readelf verifica ET_REL, secciones y símbolos; objdump verifica la instrucción call; size mide 516 bytes de texto para native_call.o en el snapshot de CI #1031. No hay relocations porque las calls son locales y se parchean antes de escribir el objeto.
- Siguen pendientes relocations externas/PLT/GOT/TLS, ABI float/SIMD/agregados/variádicos/FFI, runtime general, linker Aflyx, DWARF/unwind, ejecución Termux/Bionic y pruebas diferenciales amplias.


## Addendum B01/B02 — 2026-12-27: canonicalización nominal y obligaciones recursivas

En la rama `work/b01-b02-professional-engine` se han ampliado las fronteras internas del sistema de tipos:

- `TypeContext` ya no almacena `Named` como una identidad nominal paralela: intenta resolver el nombre NFC a una definición registrada, valida la aridad y canonicaliza recursivamente a `Nominal(TypeDefId, arguments)`. Los nombres no registrados y las aplicaciones con aridad incorrecta se rechazan.
- Los `TypeParameterId` quedan asociados a una única definición dentro de un `TypeContext`; se rechaza su reutilización entre definiciones para evitar colisiones de sustitución.
- `TraitSolver` admite obligaciones `where` asociadas a implementaciones, prueba recursivamente sus requisitos, rechaza parámetros que sólo aparezcan en requisitos y aplica límites de búsqueda explícitos. El estado de inferencia se confirma sólo ante una solución única completa; los ciclos no coinductivos y los límites excedidos fallan cerrados.

**Dictamen:** son mejoras del motor interno de B02, no soporte de traits/genéricos de cara al usuario. No existe aún integración con AST/gramática, recolección de declaraciones fuente, resolución de métodos ni aplicación de coerciones. Associated types, supertraits, orphan rules, specialization, negative impls y reglas de solver de orden superior siguen fuera de la capacidad implementada. Los cambios no han recibido todavía la validación integral del HEAD actual y no alteran el estado PARCIAL de B01/B02.

**Referencias de contraste:** el flujo HIR/typeck y la separación entre recolección de firmas y comprobación de cuerpos de rustc; la inferencia de tipos del Rust Compiler Development Guide; el tratamiento lógico de obligaciones y coherencia documentado por Chalk; y la detección de confusables definida por UTS #39. Fuentes: https://rustc-dev-guide.rust-lang.org/hir-typeck/summary.html, https://rustc-dev-guide.rust-lang.org/type-inference.html, https://rust-lang.github.io/chalk/book/clauses/coherence.html, https://www.unicode.org/reports/tr39/.

## 7. Comparación estratégica directa: Rattle y Blood

**Corte documental:** 2026-12-27. Esta sección compara capacidades descritas por los repositorios y guías oficiales; no es una auditoría independiente de sus benchmarks ni una certificación de seguridad. Rattle y Blood son competidores/referencias directas para Aflyx en el espacio de lenguajes de sistemas modernos, aunque sus objetivos diferenciales no son idénticos.

### 7.1 Rattle (Anthropic): verificación de corrección y cadena de confianza

**Propuesta diferencial documentada**
- Dialecto de Rust con ownership/borrowing, structs, enums, pattern matching, generics, traits, closures y async.
- Contratos requires/ensures expresados en AnTT; el compilador los transforma en obligaciones de prueba sobre MIR.
- El borrow checker descarga automáticamente obligaciones rutinarias; las restantes requieren tácticas o pruebas explícitas.
- AnTT comprueba los términos de prueba. El backend declara teoremas de preservación desde MIR hasta ejecutables para el modelo de x86-64/Linux.
- El proyecto estudia bootstrap, un kernel de confianza explícito y verificación de optimizaciones; sus demos incluyen compilador de expresiones, zlib y ray tracer.

**Ventajas competitivas que Aflyx debe tomar en serio**
1. La corrección no se reduce a tipos o ausencia de errores de memoria: los contratos pueden expresar propiedades funcionales.
2. MIR es una frontera semántica para formular y comprobar obligaciones, no solo una representación conveniente para optimizar.
3. La cadena de confianza se hace explícita: frontend, IR, proof checker, backend, modelo de máquina y entorno tienen responsabilidades diferenciadas.
4. Las optimizaciones y el código de bajo nivel pueden quedar sujetas a pruebas, en lugar de confiar únicamente en tests.
5. El enfoque conecta matemática formal, compilación de sistemas y rendimiento nativo.

**Límites y riesgos reconocidos por el propio proyecto**
- Rattle se presenta como research preview, no mantenido/no abierto a contribuciones y no auditado para despliegue o verificación de código no confiable.
- El soporte publicado se limita a x86-64 Linux; el lenguaje y la biblioteca estándar son incompletos.
- La semántica formal cubre MIR, pero la traducción del frontend desde source a MIR sigue siendo parte confiada; la correspondencia del modelo de hardware/OS con el mundo real también exige hipótesis.
- La documentación enumera límites de generación de pruebas, escalabilidad, FFI verificado, información de depuración y comprobaciones de tipos genéricos en compilación.

**Decisiones obligatorias para Aflyx inspiradas por Rattle**
- Definir semántica operacional normativa de MIR y un intérprete de referencia antes de afirmar corrección de optimizaciones.
- Generar VCs desde contratos y control de flujo, con estados inequívocos PROVEN, REFUTED, UNKNOWN y ERROR; UNKNOWN nunca equivale a éxito.
- Separar generación de pruebas y kernel pequeño de comprobación; los certificados deben poder verificarse sin confiar en el generador.
- Establecer una matriz de confianza que identifique qué partes del frontend, runtime, FFI, linker, ABI y modelo de target están probadas, asumidas o fuera del alcance.
- Exigir preservación semántica por etapa y por backend. Differential testing aporta evidencia, pero no se presentará como teorema formal.
- Priorizar un camino incremental: soundness de MIR/VC y subconjuntos verificables antes de prometer verificación end-to-end.

### 7.2 Blood (Anomaly): productividad de sistemas, efectos y compilador integrado

**Propuesta diferencial documentada**
- Lenguaje de sistemas que compila a código nativo y WebAssembly, con compilador self-hosted.
- Ownership y value semantics sin garbage collector ni parámetros de lifetime explícitos; el proyecto reconoce que su checker tiene huecos conocidos.
- Efectos tipados y declaraciones de servicios/errores (needs/fails), con resolución de servicios en compilación para sustituir dependencias en tests.
- Concurrencia estructurada: tareas acotadas por scope, race/parallel, timeouts, cancelación y espera de tareas hijas antes de salir del ámbito.
- Derives/codegen en compilación, bibliotecas integradas (UI nativa, SQL, HTTP, entre otras), property-based testing y model checking.
- Compilación y tests incrementales mediante store/query engine e invalidación por dependencias.
- Pipeline amplio y visible: frontend/resolución; tipos/derives/comptime; ownership/CFG/BIR verification; codegen/LLVM/asm/link; store/query/codec; driver, diagnósticos, lint, LSP y runner.

**Ventajas competitivas que Aflyx debe tomar en serio**
1. Los efectos y servicios forman parte del contrato de una función y hacen posible sustituir capacidades externas en tests.
2. La concurrencia estructurada da reglas de ciclo de vida y cancelación que reducen tareas huérfanas y recursos no controlados.
3. El diseño de ownership busca seguridad sin obligar al usuario a escribir anotaciones de lifetime en cada referencia.
4. Incrementalidad del compilador y selección incremental de tests reducen el ciclo de feedback en repositorios grandes.
5. La estrategia de self-hosting fuerza al lenguaje a ser suficientemente expresivo para construir y mantener su propio compilador.
6. La integración de UI, SQL, HTTP, LSP, runner y generación de código muestra una visión de lenguaje más ecosistema, no solo parser + codegen.

**Límites y riesgos reconocidos por el propio proyecto**
- Blood se declara early pre-alpha, sin compatibilidad estable antes de 1.0; la documentación advierte que el checker de ownership tiene gaps.
- Criptografía y TLS no auditadas; no deben considerarse bibliotecas de producción por el mero hecho de estar incluidas.
- Sus resultados de velocidad/tamaño son cifras publicadas por el proyecto y dependen de workloads, hardware, flags y metodología; Aflyx debe reproducir comparativas equivalentes antes de usarlas como objetivos.
- Los requisitos de plataforma y el estado de targets cambian entre releases; el soporte Linux glibc no demuestra compatibilidad Android Bionic.
- Un pipeline amplio y un compilador self-hosted no demuestran por sí mismos corrección formal ni completitud semántica.

**Decisiones obligatorias para Aflyx inspiradas por Blood**
- Convertir necesita/falla en un sistema de efectos tipado y composicional, conectado a llamadas, propagación, handlers, capabilities y fronteras del host; no dejarlo como metadatos decorativos.
- Definir ownership/value semantics, loans, vistas, moves, destrucción y aliasing operacionalmente antes de habilitar sintaxis avanzada.
- Diseñar concurrencia estructurada con scope, cancelación, join, errores y reglas de memoria; no prometer seguridad de datos por el mero uso de async.
- Diseñar test providers y model checking finito como capacidades del lenguaje/toolchain, manteniendo claro qué propiedades son exhaustivas y cuáles estadísticas.
- Implementar incrementalidad con query keys versionadas, dependencias explícitas, invalidación transitiva correcta y tests de no-recomputación; no confundir caché con compilación incremental correcta.
- Mantener codegen y semántica independientes del proveedor (LLVM/asm/Cranelift); la interfaz Aflyx debe permitir backends distintos sin cambiar el significado del programa.
- Tratar self-hosting como gate de madurez tardío, con bootstrap por etapas y comparación del compilador donante.

### 7.3 Matriz competitiva y consecuencias de producto

| Eje | Rattle | Blood | Respuesta exigida a Aflyx |
|---|---|---|---|
| Seguridad de memoria | Ownership/borrowing y prueba de unsafe dentro de su modelo | Ownership/value semantics; checker con gaps declarados | Modelo propio de moves/loans/aliasing/drop, soundness y corpus negativo; core Rust safe |
| Corrección funcional | Contratos y VCs comprobadas con AnTT | Contratos/verification library y model checking finito | Contratos composicionales, solver/certificados y estados de prueba explícitos |
| Semántica de IR | MIR formal como base de obligaciones y backend probado | CFG/BIR y verificación de ownership | HIR/MIR/BIR con semántica normativa, verifier independiente y preservación por lowering |
| Efectos/capacidades | Contratos de función y pruebas | needs/fails, servicios reemplazables | Efectos tipados que gobiernen autoridad, errores, handlers y test doubles |
| Concurrencia | Soporte async; prueba de propiedades según el modelo | Structured concurrency, cancelación, scopes, channels/atomics | Tareas estructuradas y modelo de memoria formalmente definido |
| Rendimiento | Backend verificado O3 y demos de alto rendimiento (claims del proyecto) | Incrementalidad y benchmarks de workloads (claims del proyecto) | Benchmarks reproducibles por fase/target, optimizaciones preservadoras y compilación incremental correcta |
| Backend/targets | x86-64 Linux publicado | Nativo y WASM; targets documentados por release | Rust core, backend desacoplado, Android ARM64/Bionic nativo obligatorio, más targets por gates |
| Ecosistema | Lenguaje/stdlib incompletos | UI, SQL, HTTP, tooling y self-hosting en evolución | Core ligero + bibliotecas/runtime especializados, CLI/TUI/UI, paquetes y tooling integrados |
| Madurez | Research preview; no mantenido/no auditado según README | Early pre-alpha; ownership gaps y crypto/TLS no auditadas | No competir con claims: demostrar madurez con gates, releases, auditorías y soporte real |

### 7.4 Posicionamiento de Aflyx: no copiar, integrar y demostrar

La oportunidad estratégica de Aflyx es combinar la profundidad de verificación de Rattle con la experiencia de desarrollo, efectos, concurrencia e incrementalidad que Blood persigue, sin sacrificar la amplitud de un lenguaje generalista ni los requisitos de ciencia/IA/UI del proyecto. Esto no significa que Aflyx ya tenga esas capacidades ni que deba implementarlas todas en el core.

La arquitectura objetivo debe separar:
- **Core semántico ligero:** lexer/parser, resolución, tipos, efectos, ownership y contratos con semántica estable.
- **Motor de análisis/verificación:** MIR formal, CFG/dataflow, abstract interpretation, VCs, solver y certificados, invocado según necesidad.
- **Runtime y bibliotecas por dominio:** concurrencia, UI, red, SQL, matemática, física, tensores e IA cargados solo cuando se usan.
- **Backends desacoplados:** interfaces propias, preservación de semántica y validación por target, sin acoplar el lenguaje a LLVM, C o una ISA.
- **Toolchain incremental:** store/query, formatter, linter, test runner, LSP/DAP, debugger y profiler.

**Prioridad de implementación (orden de dependencias):**
1. B01/B02: especificación del lenguaje, frontend, resolución, tipos canónicos, genéricos/ADTs y diagnósticos; cerrar primero la semántica básica.
2. Ownership/borrowing/value semantics y efectos operacionales, con MIR capaz de representar memoria, moves, loans, drops y errores.
3. Contratos y verificación: intérprete MIR, VCs, estados UNKNOWN seguros, solver/certificados y verificación de pases.
4. Concurrencia estructurada, cancelación y modelo de memoria.
5. Incrementalidad del compilador y selección incremental de tests.
6. Backend/ABI/runtime y targets, validando Android ARM64/Bionic de forma nativa.
7. Bibliotecas científicas/IA/UI y self-hosting, cada uno con gates propios.

### 7.5 Gates de comparación competitiva

Una ventaja no se considera conseguida porque exista una sintaxis o una demo. Para cada eje se requiere:
- especificación semántica versionada;
- implementación integrada desde fuente hasta IR/runtime/backend;
- verifier o comprobación apropiada que falle cerrado;
- pruebas positivas, negativas, property/fuzz y diferenciales pertinentes;
- benchmark con baseline, hardware, flags, corpus y metodología publicados;
- matriz de targets con ejecución real, no inferida de un cross-check;
- documentación de límites y estado de madurez;
- evidencia vinculada al SHA exacto.

### 7.6 Fuentes primarias y cautelas de evidencia

- Rattle README y estado del proyecto: https://github.com/anthropics/rattle/blob/main/README.md
- Rattle lenguaje/compiler: https://github.com/anthropics/rattle/blob/main/rattle/README.md
- Rattle guide: https://github.com/anthropics/rattle/blob/main/rattle/docs/GUIDE.md
- Rattle reference frontend: https://github.com/anthropics/rattle/blob/main/rattle/reference/README.md
- Blood repository/README: https://github.com/anomalyco/blood
- Blood compiler pipeline: https://github.com/anomalyco/blood/blob/dev/compiler/README.md
- Blood language guide: https://github.com/anomalyco/blood/blob/dev/docs/guide/language.md
- Blood ownership guide: https://github.com/anomalyco/blood/blob/dev/docs/guide/ownership.md

Los estados, limitaciones y capacidades deben revisarse al actualizar una release o tomar una decisión de arquitectura. Las cifras de benchmark, declaraciones de rendimiento y claims de seguridad publicados por los proyectos se registran como afirmaciones de sus autores hasta reproducirse o auditarse independientemente.
