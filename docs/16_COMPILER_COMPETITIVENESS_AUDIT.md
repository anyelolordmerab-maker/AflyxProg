# Aflyx v6 — auditoría comparativa de competitividad del compilador

**Fecha de investigación:** 2026-12-25.
**Rama auditada:** work/b09-foundation.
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
| Rust / rustc | Lexer desacoplado de diagnósticos; parser/AST con spans; resolución antes de HIR; THIR post-type-checking, plenamente tipada y desazucarada; MIR para borrow checking; queries con caché e invalidación incremental. | Mantener fronteras explícitas, THIR por body sólo cuando aporte valor, MIR como base de análisis y queries por unidad semántica. | Tipos/identidades duplicados en semántica y HIR; sin Place/borrow checker completo; sin query engine incremental de producto. |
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

### 3.1 Lexer — competente para el subconjunto, no líder

**Implementado observado**
- Cursor UTF-8 por bytes y spans de tokens.
- Literales enteros con bases, separadores y formas numéricas; catálogo matemático amplio.
- Diagnósticos léxicos en vez de abortar por muchos errores ordinarios.
- Tokens de layout y tests de casos léxicos.

**Bloqueadores de madurez**
- Sustituir is_alphabetic/is_alphanumeric por XID_Start/XID_Continue según UAX #31, permitiendo underscore como inicio si la gramática lo decide.
- Fijar una versión Unicode explícita (la recomendación actual es Unicode 18.0.0) y comprobar en compile time que todas las tablas de identificadores, normalización, scripts y seguridad usan la misma versión. Rustc aplica esta clase de aserción entre unicode-ident y unicode-properties.
- Usar NFC para equivalencia de identificadores y conservar el spelling original para source maps, diagnósticos y pretty-printing.
- Implementar detección global de confusables por skeleton y diagnósticos de mixed-script según UTS #39/UTS #55. No emitir advertencias ingenuas por cada carácter no ASCII: UTS #55 advierte de falsos positivos para scripts legítimos.
- No prohibir en bloque todos los caracteres bidi: UTS #55 recomienda permitir directional formatting cuando la sintaxis lo necesite, advertir sobre usos que cruzan átomos y ofrecer conversión segura a plain text. Rechazar únicamente secuencias inválidas según el perfil léxico elegido.
- Preservar spelling original, valor cocinado y subspans de escapes.
- Definir de forma completa CRLF, tabs, whitespace, comentarios, EOF, strings raw/multilínea y errores.
- Alinear tokens con gramática y AST: token reconocido no significa feature soportada.
- Fuzz/property tests con garantía de progreso, spans UTF-8 válidos y cero panic.

**Perfil Unicode propuesto y criterios de aceptación**
- Referencia normativa: UAX #31 (Unicode 18.0.0) para XID_Start/XID_Continue y normalización; UTS #39 para skeleton/confusables; UTS #55 para fuente Unicode, bidi y diagnósticos.
- Dependencias candidatas: unicode-ident 1.0.27 (expone UNICODE_VERSION y propiedades XID), unicode-normalization 0.1.26, unicode-script 0.5.9 y unicode-security 0.1.3. Deben fijarse y comprobarse sus versiones Unicode en compile time; no asumir que versiones semver compatibles usan la misma tabla.
- Tests obligatorios: XID start/continue por tabla Unicode; underscore; NFC compuesto/descompuesto; scripts mixtos; confusables de alcance de crate/módulo; caracteres bidi y default-ignorable; spans UTF-8 que preserven la grafía original; fuzzing de UTF-8 y progreso del cursor.
- Perfil de referencia: rustc publica su versión Unicode y valida en compile time que unicode-ident y unicode-properties coincidan; Aflyx debe adoptar el control de versión, no sólo añadir una dependencia.

### 3.2 Parser — buena base manual, no lenguaje completo

**Implementado observado**
- Parser de expresiones con precedencia/associatividad y límites de profundidad.
- Parser de programa separado en program.rs, layout/indentación, bloques, funciones, declaraciones, contratos y efectos.
- Spans y acumulación de diagnósticos.

**Bloqueadores**
- Publicar una gramática EBNF/PEG normativa para el subset realmente implementado.
- Unificar la tabla de precedencia con operadores del lexer y semántica.
- Recuperación probada por punto de sincronización, con múltiples errores sin AST falso válido.
- Añadir AST sólo cuando existan reglas semánticas y lowering: structs/enums, genéricos, patrones, indexing/fields, closures, módulos, async, etc.
- Golden tests de AST/diagnósticos y fuzzing de fuentes truncadas/adversarias.

### 3.3 Resolución y semántica — base funcional, arquitectura por unificar

**Implementado observado**
- Resolución a SymbolId, scopes, mutabilidad, chequeo de tipos numéricos, retornos/flujo, efectos y contratos.
- HIR vuelve a validar símbolos, tipos, flujo, contratos y efectos.

**Brechas críticas**
- semantic.rs mantiene un tipo propio mientras hir.rs declara HirType; crear un modelo canónico de tipos o una conversión única exhaustiva.
- Resolver usa SymbolId, pero partes del checker vuelven a usar HashMap<String, Binding>; la semántica debe operar sobre identidades resueltas.
- Diferenciar ErrorType, inferencia pendiente y tipo dinámico; nunca permitir que Unknown funcione como comodín de compatibilidad en una frontera aceptada.
- Convertir el análisis estructurado de flujo a análisis CFG para inicialización definitiva, retornos, break/continue y loops.
- Especificar conversiones, inferencia, subtipado, nulabilidad, ADTs, genéricos, traits, closures y overloads antes de implementarlos.
- Definir el álgebra de efectos: composición, propagación, polimorfismo, handlers y autoridad.
- Formalizar el lenguaje de contratos: ámbito, evaluación, llamadas, overflow, cuantificación y estados de prueba.

### 3.4 HIR — frontera válida para el subset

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
| B09.6 Object/calls | ELF64 ET_REL writer propio con secciones y símbolos básicos. | Parcial: sin relocations ni ABI calls general. |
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
4. Unificar SymbolId y tipos canónicos entre resolver, semántica y HIR.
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
3. Implementar spill/reload y parallel copies.
4. Completar calls/ABI/relocations/object writer.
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
- Zig language reference: https://ziglang.org/documentation/master/
- GHC pattern matching and GADTs: https://ghc.gitlab.haskell.org/ghc/doc/users_guide/exts/gadt.html
- OCaml compiler warning reference: https://ocaml.org/manual/5.1/ocaml-5.1-refman.pdf
- Haskell 2010 Report: https://haskell.foundation/haskell-2010-revised-report/introduction.html
- OCaml pattern matching diagnostics: https://ocaml.org/docs/common-errors
- Python lexical analysis: https://docs.python.org/3/reference/lexical_analysis.html
- Unicode UAX #31, Unicode Identifiers and Syntax: https://www.unicode.org/reports/tr31/
- Unicode UTS #39, Unicode Security Mechanisms: https://www.unicode.org/reports/tr39/
- Unicode UTS #55, Unicode Source Code Handling: https://www.unicode.org/reports/tr55/
- unicode-ident 1.0.27: https://docs.rs/unicode-ident/1.0.27/
- rustc lexer implementation and Unicode-version consistency assertion: https://github.com/rust-lang/rust/blob/main/compiler/rustc_lexer/src/lib.rs
- rustc Unicode 18 lexer update: https://github.com/rust-lang/rust/pull/165289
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

## 8. Historial de validación de B09

- SHA inicial de la PR: 278bfad7bc1f9767cc87eeb28bc32edfa24aceac.
- Run #882: FAILURE en formato, Clippy, compilación/tests y Android ARM64/Bionic.
- Run #885 sobre SHA 6c00578bcbd88c0131cf98da6e9ae4e4c22d4d6e: Android ARM64/Bionic, compilación de test targets, tests y release pasaron; formato, Clippy, CLI smoke y diff whitespace fallaron.
- Causas confirmadas en #885: formato pendiente en encode/program/main; lints manual_filter, identity_op, unnecessary_lazy_evaluations, clone_on_copy y chunks_exact_to_as_chunks; el ejemplo native_branch usaba retornar fuera de una función; docs/ROADMAP_MASTER.md tenía trailing whitespace/blank line final.
- Run #887 sobre SHA e7ab63f3c391e2508306d667b89c01483d6e35c9: Android ARM64/Bionic, Clippy estricto, compilación de test targets, tests, release, CLI smoke y diff whitespace pasaron; sólo falló rustfmt por la forma de un arm AArch64 en encode.rs.
- Corrección aplicada después de #887: arm AArch64 reescrito exactamente como solicita rustfmt. Hace falta un nuevo run para validar el SHA corregido.
- Ningún run anterior se reutiliza como evidencia de éxito; sólo cuenta un run verde sobre el SHA exacto final.


## 9. Incremento Unicode XID — 2026-12-26

**Implementado en `work/b09-foundation`:**
- Dependencia directa fijada a `unicode-ident = 1.0.27`, con entrada exacta en Cargo.lock.
- El lexer usa `XID_Start` más underscore para el primer carácter y `XID_Continue` para los siguientes, conforme a UAX #31.
- Se rechazan con diagnóstico explícito U+061C, U+200B–U+200F, U+202A–U+202E y U+2066–U+2069.
- Tests añadidos para griego, cirílico, CJK, marcas combinantes como continuación, marca combinante inicial inválida y controles bidi/zero-width.

**No se declara terminado:**
- NFC en la identidad de símbolos; el lexer conserva el spelling original.
- Detección de homoglifos y mixed-script mediante UTS #39.
- Corpus exhaustivo por versión Unicode, fuzzing/property testing y medición de coste.
- El comportamiento nuevo queda pendiente de CI en el SHA que contiene este incremento.

**Base de referencia:** Rust usa el perfil UAX #31 XID_Start/XID_Continue, normaliza identificadores a NFC y prohíbe ZWNJ/ZWJ; Go usa categorías Unicode Letter/Digit, mientras Swift define su propio conjunto de identificadores Unicode. Aflyx adopta el perfil XID por precisión normativa y mantiene la normalización como gate separado.


### Corrección guiada por CI #923/#924

Los runs #923 (SHA `7c4733d8a5fe7f0cb3fe780d4150c86f6b6e1333`) y #924 (SHA `fd164776547dbe988269198cf01df7c8ceafa37e`) detectaron las mismas regresiones:
- U+200C era consumido dentro de un identificador porque la tabla XID_Continue lo admite en contextos restringidos. El predicado Aflyx ahora lo excluye antes de avanzar el cursor, permitiendo que el lexer emita el diagnóstico específico.
- Los símbolos matemáticos `ℝ ℤ ℕ ℚ ℂ ℙ` cumplen XID_Start pero tienen tokens propios; se reservan explícitamente tanto en inicio como en continuación.
- Rustfmt exigió dos cambios de formato en tests.

En ambos runs: Android ARM64/Bionic PASS; Clippy PASS; compilación de todos los test targets PASS; release PASS; CLI smoke PASS; diff PASS. Linux falló sólo formato y dos pruebas del lexer. Las correcciones anteriores están aplicadas en el HEAD siguiente y quedan pendientes de validación CI. No se afirma todavía que este incremento esté verde.


### Cierre de regresiones Unicode en CI #925/#926

- Ambos runs validaron con éxito Android ARM64/Bionic, Clippy estricto, compilación de todos los test targets, tests, release, CLI smoke y diff whitespace.
- Los tests del lexer que fallaban en #923/#924 pasan en #925/#926.
- El único gate rojo restante fue rustfmt: una condición de `identifier_start` debía quedar en una sola línea. La expresión se ajustó exactamente al diff de rustfmt.
- La aceptación de este cambio depende del check completo sobre el HEAD final de la PR; no se usa el resultado de un SHA anterior como evidencia del siguiente.


## 10. LIR — eliminación de operadores String (2026-12-26)

**Implementado:**
- `LirUnaryOp` y `LirBinaryOp` modelan mediante enums el vocabulario completo de operadores aceptado hoy por `MirProgram::verify`.
- El lowering MIR→LIR usa conversiones exhaustivas de enums; no parsea spelling ni permite que una variante MIR quede sin representación LIR.
- El selector recibe enums tipados y mantiene su selección de ISA existente.
- El adaptador de verificación LIR→MIR traduce enums a spellings canónicos.
- Tests de cobertura de la tabla y lowering real de una operación unaria.

**Criterio profesional pendiente:**
- Reemplazar los enums semánticos por opcodes primitivos neutrales cuando exista legalización definida.
- Añadir LIR verifier propio que no dependa exclusivamente del adaptador MIR.
- Separar LIR, legalized LIR y Machine IR; definir memoria, calls, traps, constraints y source mapping por etapa.
- Differential testing MIR interpreter↔LIR evaluator/translation validator y fuzzing.
- El cambio requiere CI sobre el SHA exacto antes de considerarse aceptado.


### Validación y ajuste de formato del LIR tipado

CI #928 sobre SHA `de12ed7a4cb3397a24c004e6c0703d51df8fcef9` pasó Clippy estricto, compilación de todos los test targets, pruebas, release, CLI smoke, diff y Android ARM64/Bionic. El único fallo fue el wrapping de la llamada `binary_opcode(...).ok_or_else(...)` en `src/backend/select.rs`; se aplicó el formato exacto de rustfmt. La aceptación del bloque requiere el check verde del HEAD que contiene esta corrección.


## 11. HIR — operadores tipados (2026-12-26)

**Implementado:**
- `HirUnaryOp` y `HirBinaryOp` como enums cerrados en la HIR.
- El AST→HIR convierte operadores de forma explícita; unknown spellings producen error HIR en lugar de persistir como texto libre.
- Constant folding/analysis y el HIR validator consumen los enums.
- HIR→MIR traduce a la forma MIR existente preservando el spelling canónico.

**Pendiente:**
- MIR executable operations todavía guarda `String`; tipar esa frontera y actualizar verifier/interpreter/VC generation.
- Contratos HIR/MIR tienen expresiones simbólicas con operadores string; deben recibir AST de operadores separado y tipado sin mezclarlo con operadores ejecutables.
- Extender HIR type context/canonical types y módulos/visibilidad según el contrato de aceptación.
- Añadir tests negativos para lowering de operador no reconocido y cobertura exhaustiva de todos los operadores.


### Corrección de la migración HIR tras CI #930

CI #930 identificó consumidores adicionales en `src/contracts.rs` que evaluaban expresiones HIR y aún comparaban los operadores como strings, además de un literal negativo que seguía construyendo el operador con `String`. Se migraron esos consumidores a `HirUnaryOp`/`HirBinaryOp`, se corrigió la frontera HIR→MIR y se definió unary plus como identidad (MIR Copy). Se añadió una prueba de representación tipada. El HEAD siguiente requiere CI completo.


### Ajustes de consumidores HIR tras CI #931

- CI #931 localizó tres comparaciones de operadores binarios que, durante la migración, se habían asignado por error a variantes unarias. Se corrigieron a `HirBinaryOp::Add`/`Subtract`.
- Se ajustó el formato rustfmt en contratos, HIR y tests.
- Se conserva `HirUnaryOp::Positive` únicamente en expresiones unarias; las formas afines usan operadores binarios tipados.
- El nuevo HEAD requiere CI completo antes de aceptar la migración.


### Cierre de Clippy/rustfmt para HIR tipada tras CI #932

- CI #932: compilación de todos los test targets PASS; tests PASS; release PASS; CLI smoke PASS; Android ARM64/Bionic PASS; diff PASS.
- Clippy detectó cuatro `clone_on_copy` en la copia de enums HIR dentro de transformaciones contractuales; ahora se desreferencian directamente.
- rustfmt pidió retirar comas finales tras brazos de match con bloque en `src/contracts.rs`. El resto de diferencias de formato reportadas se comparó con el contenido del commit actual y ya coincide con el estilo requerido.
- El nuevo HEAD necesita CI completo para cerrar la aceptación.


## 12. MIR — operadores ejecutables tipados (2026-12-26)

**Implementado en el candidato actual:**
- `MirUnaryOp` y `MirBinaryOp` como enums cerrados.
- HIR→MIR usa `TryFrom<HirUnaryOp>` para excluir Positive (identity lowering) y `From<HirBinaryOp>` para el resto.
- MIR verifier conserva las comprobaciones de tipos/contratos sobre el spelling canónico de los enums.
- Interpreter y VC lowering convierten a texto sólo en sus fronteras.
- MIR→LIR usa `From` exhaustivos entre enums de las dos IR.

**Pendiente de CI y de madurez:**
- Completar tests de cobertura para todas las variantes MIR, incluido rechazo de Positive en executable MIR.
- Migrar expresiones simbólicas de contratos a su propio AST tipado.
- Places/memoria/moves/borrows/drops y verifier MIR independiente de los adapters.
- Differential testing MIR interpreter↔runtime, fuzzing y benchmarks.


### Estado de la migración MIR tipada

La migración separa ahora:
- HIR executable expressions: `HirUnaryOp`/`HirBinaryOp`.
- MIR executable SSA operations: `MirUnaryOp`/`MirBinaryOp`.
- LIR executable operations: `LirUnaryOp`/`LirBinaryOp`.
- Contract expressions: AST simbólico separado; sus spellings siguen textuales y quedan como trabajo propio, no forman parte de `MirOperation`.

Las conversiones HIR→MIR, MIR→LIR y LIR→MIR son exhaustivas. Unary plus se representa en HIR y se baja a MIR Copy, por lo que no introduce una operación MIR indefinida.


### Rustfmt de MIR tipado tras CI #935

CI #935 pasó Clippy, compilación de test targets, tests, release, CLI smoke, diff y Android ARM64/Bionic. El único fallo fue formato en imports, una rama match del intérprete y un predicado del verifier; se ajustaron según el diff de rustfmt. El siguiente check valida el HEAD final.


### Rustfmt final de MIR tras CI #936

CI #936 confirmó Clippy, compilación de todos los test targets, pruebas, release, CLI smoke, diff y Android ARM64/Bionic PASS. El único diff restante era una coma redundante después de un brazo match con bloque en `src/mir/execute.rs`; se eliminó conforme a rustfmt. La aceptación depende del check del HEAD siguiente.
