# Aflyx v6 — auditoría y arquitectura profesional del frontend

**Propiedad:** Aflyx y sus especificaciones pertenecen al proyecto Aflyx.
**Estado:** auditoría estática ampliada en `work/frontend-foundation`, derivada de `work/b09-professional`. Cambios del frontend implementados en esta rama; pendientes de `cargo fmt`, Clippy, tests, release y CI del SHA final.
**Autoridad:** `docs/ROADMAP_MASTER.md` define el estado y el orden del trabajo.

## 1. Objetivo

La gramática verificable del subconjunto actual está publicada en [`02_LANGUAGE_GRAMMAR.md`](02_LANGUAGE_GRAMMAR.md). La unificación de tipos y el contrato THIR están en [`19_CANONICAL_TYPES_AND_THIR.md`](19_CANONICAL_TYPES_AND_THIR.md). Es deliberadamente más pequeña que la visión de Aflyx v6; no se documentan como implementadas construcciones que sólo estén reconocidas por el lexer o planeadas.

Construir un frontend con garantías comparables en sus fundamentos a los compiladores de referencia, sin copiar ciegamente su complejidad. Cada etapa debe tener entradas/salidas explícitas, spans exactos, diagnósticos estructurados, recuperación segura, invariantes verificables, pruebas adversarias y costes medibles.

La calidad profesional no se mide por cantidad de tokens o variantes de AST. Se mide por corrección semántica, fidelidad de fuente, comportamiento ante errores, reproducibilidad, mantenibilidad, rendimiento y herramientas que consumen sus datos.

## 2. Investigación de referencia

### rustc

- Divide la tokenización de bajo nivel de la integración con parser, spans, interning y diagnósticos. El lexer base puede producir tokens sencillos y flags de error sin acoplarse al sistema de diagnósticos.
- El parser construye AST con spans y usa descenso recursivo; el pipeline separa parsing, resolución, HIR, type checking, THIR y MIR.
- HIR está después de macro expansion y name resolution, y desazucara construcciones para hacer el programa más analizable.
- THIR se genera después de type checking, está completamente tipada, desazucara más construcciones y se mantiene temporalmente por body para no disparar memoria.
- MIR se usa para borrow checking, análisis de flujo y optimizaciones; el sistema de queries hace explícitas dependencias e incrementalidad.

### Swift

- El frontend produce AST tipado y SIL de nivel semántico.
- SIL tiene etapas raw y canonical con invariantes diferentes. Las transformaciones obligatorias detectan errores de flujo y canonicalizan antes de codegen.
- Ownership SSA añade invariantes verificables a valores SSA y permite detectar uso después de liberar y fugas en la propia IR.

### Go

- Separa syntax/lexer/parser, type checking, construcción de IR interna, middle-end y SSA.
- El árbol sintáctico conserva posiciones de fuente; la IR de compilador no es simplemente el AST público reutilizado por todas las fases.

### Clang / LLVM

- Los diagnósticos son datos estructurados separados de su presentación; pueden incluir rangos, notas y fix-it hints.
- LLVM recomienda verificar IR antes de optimizarla. El verifier comprueba well-formedness y cada transformación debe preservar los invariantes.
- La arquitectura GlobalISel separa traducción, legalización, selección de instrucciones, selección de bancos y asignación; sus estados permiten verificar propiedades en cada frontera.

### Fuentes primarias

- Rust compiler overview: https://rustc-dev-guide.rust-lang.org/overview.html
- Rust lexer/parser: https://rustc-dev-guide.rust-lang.org/the-parser.html
- Rust HIR: https://rustc-dev-guide.rust-lang.org/hir.html
- Rust THIR: https://rustc-dev-guide.rust-lang.org/thir.html
- Rust incremental queries: https://rustc-dev-guide.rust-lang.org/queries/incremental-compilation-in-detail.html
- rustc_lexer implementation: https://github.com/rust-lang/rust/blob/main/compiler/rustc_lexer/src/lib.rs
- Swift compiler architecture: https://www.swift.org/documentation/swift-compiler/
- Swift SIL/OSSA: https://github.com/swiftlang/swift/blob/main/docs/SIL/SIL.md
- Go compiler pipeline: https://go.dev/src/cmd/compile/README
- Clang diagnostics: https://clang.llvm.org/diagnostics.html
- Clang frontend internals: https://clang.llvm.org/docs/InternalsManual.html
- LLVM verifier: https://llvm.org/docs/Passes.html
- LLVM GlobalISel pipeline: https://www.llvm.org/docs/GlobalISel/Pipeline.html

## 3. Auditoría del código actual

La inspección se hizo sobre los archivos del SHA indicado, no sólo sobre nombres o documentación.

### 3.1 Lexer — `src/lexer.rs`

**Fortalezas observadas**
- Cursor UTF-8 que avanza por longitud de bytes de cada carácter; los spans usan offsets de bytes.
- Tokens con spans y diagnósticos independientes del AST.
- Identificadores Unicode con `unicode-ident` XID_Start/XID_Continue, exclusión explícita de símbolos matemáticos con tokens propios y normalización NFC mediante `unicode-normalization`; el span conserva la grafía fuente original.
- Escaneo de enteros en bases 2/8/10/16, separadores, decimales, exponentes y sufijos decimales.
- Cadenas con escapes `\0`, `\n`, `\r`, `\t`, `\"`, `\\` y `\u{HEX}`; escapes inválidos/incompletos y cadenas sin cerrar producen diagnósticos.
- Catálogo amplio de operadores, símbolos de conjuntos, lógica, cálculo y álgebra.
- Tests para operadores extendidos, notación Unicode, literales malformados y Unicode en identificadores.

**Brechas que impiden llamarlo de nivel líder**
- XID y NFC ya están implementados en `work/frontend-foundation`, con versiones fijadas en Cargo.toml/lock. Falta fijar explícitamente la versión Unicode exacta publicada por la tabla del crate y definir política de confusables/homoglifos por scripts.
- El lexer ahora rechaza controles bidi, ZWNJ/ZWJ y whitespace Unicode fuera de strings; la política todavía no inspecciona el contenido de comentarios y no calcula confusable skeletons. Los strings permiten expresar caracteres Unicode mediante escapes.
- El token `String` almacena valor cocinado y su span cubre la grafía original; falta exponer raw spelling, subspans de escapes y mapa de origen para herramientas/fix-its.
- La gran familia matemática del lexer excede la gramática del parser actual. Un token reconocido no significa que la construcción esté soportada por AST, semántica, MIR o runtime.
- No hay evidencia en este audit de fuzzing sostenido, propiedades de progreso/terminación ni límites configurables de recursos para fuentes adversarias.
- Debe verificarse la semántica de CRLF, tabulación, EOF, nesting y tokens de error en todo el corpus, no sólo casos aislados.

**Dictamen:** mejorado con XID/NFC y escapes Unicode en esta rama, aún no al nivel de rustc/Clang. Pendientes: raw spans de escapes, Unicode security completa, fuzz/property tests y validación ejecutable del SHA.

### 3.2 Parser — `src/parser.rs` y `src/program.rs`

**Fortalezas observadas**
- Parser de expresiones por precedencia (Pratt/precedence climbing), con asociatividad derecha para potencia; se corrigió la precedencia unaria para que potencia ligue más fuerte que el signo y multiplicación más débil.
- Preserva spans y construye AST explícito para literales, nombres, llamadas y operadores.
- Limita profundidad de expresiones y de bloques.
- `program.rs` implementa parser de programa con layout/indentación, bloques, funciones, declaraciones, efectos, contratos y políticas numéricas.
- El layout calcula transiciones en un recorrido monotónico; ahora detecta indentación inicial incluso después de líneas vacías y recupera la línea como top-level. Se agregaron tests de prefijos truncados y acumulación de errores.

**Brechas**
- `src/parser.rs` es un parser de expresiones; no representa por sí solo el parser completo del lenguaje. La gramática de programa reside en `program.rs` y debe documentarse en una única gramática normativa.
- La recuperación se prueba inicialmente con prefijos truncados de programas, expresiones incompletas y múltiples errores de sentencias; faltan corpus por delimitadores/listas/contratos, snapshots de cascadas y garantía de nodos recuperados.
- La AST actual de expresiones es pequeña frente al catálogo de tokens: faltan nodos explícitos para muchas familias matemáticas, rangos, acceso/indexado, agregados, patrones, lambdas, tipos compuestos y otras construcciones objetivo.
- Se debe fijar una política de precedencia/associatividad exhaustiva y generada desde una tabla declarativa; cada operador necesita tests de pares y combinaciones.
- La gramática necesita tests de ambigüedad, golden AST, snapshots de errores y pruebas de no-panic sobre entradas truncadas y malformadas.

**Detalle de implementación/performance:** `ProgramParser::advance` mueve tokens consumidos mediante `mem::replace`, mientras el parser de expresiones en `src/parser.rs` clona el token desde `peek()`. Son rutas distintas; no debe documentarse que todo el parser ya evita clones. Unificar el cursor/token ownership sólo después de benchmarks y sin introducir referencias inválidas.

**Dictamen:** buena base manual y acotada; no es aún un parser de lenguaje general de nivel Rust/Swift/Go.

### 3.3 Diagnósticos y fuente

El compilador ya tiene `Span` byte-based y `Diagnostic { message, span }`, y `main.rs` presenta fragmentos de fuente. Falta elevarlo a un modelo estable:
- `SourceId` y `FileId` explícitos; spans no deben ser ambiguos entre archivos.
- Rangos primarios y secundarios, labels, notes, help, code estable, severity, applicability y fix-it edits.
- Conversión centralizada byte offset → línea/columna/display width; distinguir bytes, escalares Unicode y columnas visuales.
- Diagnósticos deterministas y deduplicación con causalidad, no sólo igualdad de span.
- Tests golden multilingües, tabs, combining marks, emoji, CRLF y múltiples archivos.
- La fase de análisis debe devolver datos; CLI, IDE y JSON renderer los presentan por separado.

### 3.4 Resolución y semántica — `src/symbols.rs`, `src/semantic.rs`, `src/types.rs`, `src/hir.rs`

**Fortalezas observadas**
- Resolución a `SymbolId` con referencias y declaraciones asociadas a offsets.
- Separación de scopes para bloques y funciones.
- Semántica con tipos numéricos compartidos, mutabilidad, chequeo de expresiones, retorno y flujo de control.
- Análisis de efectos, contratos y análisis numérico se integran en la ruta semántica.
- HIR vuelve a validar símbolos, tipos, flujo, contratos y efectos; `Unknown` no es tipo válido en HIR validada.

**Brechas**
- `src/types.rs` ahora define el tipo canónico compartido; `hir::HirType` es un re-export y `semantic.rs` consume el mismo tipo. La duplicación de enums quedó eliminada en esta rama.
- El resolver `symbols.rs` produce `SymbolId`; en la rama `work/semantic-symbolid-migration`, `semantic.rs` usa IDs para firmas, scopes, parámetros, declaraciones, lecturas, asignaciones, llamadas e inferencia de retornos. HIR consume retornos inferidos por ID. La propiedad de parámetros en CFG y el análisis dataflow/interval/congruence/relational del pipeline se consulta por ID; el grafo de efectos también. El API histórico `dataflow::analyze` conserva claves de texto por compatibilidad y no es usado por el pipeline semántico basado en símbolos. Los nombres quedan para diagnósticos. El SHA probado y el resultado de CI se registran en la PR #15 y su ejecución asociada. Siguen pendientes los resultados Typeck emitidos directamente por el checker, IDs owner-local de expresión, coerciones y tipos compuestos.
- `Unknown` es útil para recuperación, pero debe distinguirse de error, inferencia pendiente y tipo dinámico. Nunca debe atravesar una frontera validada como si fuera un tipo normal.
- La resolución actual no equivale a un sistema completo de módulos, imports, visibilidad, namespaces, reexports, interfaces o ciclos de dependencia.
- Faltan tipos algebraicos/compuestos, genéricos, traits/interfaces, funciones como valores, closures, referencias, lifetimes, coerciones, overload resolution y un algoritmo de inferencia especificado.
- El flujo actual es un análisis de control estructurado; debe convertirse en análisis CFG general para garantizar inicialización y retornos ante todos los patrones de control futuros.
- Efectos y capacidades deben tener un álgebra definida (subconjunto, propagación, polimorfismo, handlers y límites de confianza), no sólo listas de nombres.
- Contratos deben especificar lógica, ámbito de variables, orden de evaluación, overflow de la propia expresión, llamadas permitidas, cuantificación y estados PROVEN/REFUTED/UNKNOWN.
- Deben probarse errores en cascada, límites de complejidad y estabilidad de diagnósticos.

**Dictamen:** la semántica tiene más que un checker de juguete; el modelo de tipos ya es único entre semántica/HIR, pero la resolución por identidad todavía no atraviesa todo el checker y el lenguaje sigue siendo parcial. No se debe anunciar ownership, borrow checking, traits, genéricos ni módulos completos hasta que existan sus reglas y verificadores.

## 4. Contrato normativo del frontend

### Lexer
1. Avanza siempre o termina; nunca entra en un bucle sin progreso.
2. Todo token no-EOF tiene span no vacío, dentro de los límites de fuente y alineado a límites UTF-8.
3. Produce exactamente un EOF en la posición final.
4. Ninguna entrada UTF-8 válida hace panic; errores léxicos se convierten en diagnósticos/token de error y la exploración continúa cuando sea seguro.
5. Cada literal tiene reglas completas, límites y errores localizados.
6. Los identificadores cumplen una versión Unicode documentada y una política de normalización/confusables.
7. El token conserva suficiente origen para reconstruir spelling y rangos de subcomponentes.
8. Memoria y tiempo son O(n) en bytes de entrada, con límites explícitos para tokens enormes.

### Parser
1. Cada producción de la gramática tiene un punto de entrada y AST documentado.
2. Toda construcción AST tiene span de origen y relación con tokens fuente.
3. La precedencia y asociatividad de cada operador están en una única tabla normativa.
4. El parser garantiza progreso, no panic y recuperación en puntos de sincronización documentados.
5. Emite varios errores independientes sin cascadas descontroladas; el AST recuperado no puede entrar a semántica como si fuera válido.
6. Límites de profundidad/nodos son explícitos y diagnósticos, no abortos.
7. Golden tests cubren AST y diagnósticos del corpus.

### Semántica y resolución
1. Cada referencia se resuelve a identidad estable o produce diagnóstico.
2. Shadowing, namespaces, visibilidad, mutabilidad y orden de declaraciones están especificados.
3. Tipos, coerciones e inferencia se describen con reglas deterministas.
4. Ningún tipo error/unknown cruza una frontera validada.
5. Retornos, inicialización, break/continue y ramas se analizan sobre CFG completo.
6. Efectos/capacidades y contratos son composicionales y se verifican en cada call site.
7. Todo diagnóstico incluye span primario y explicación suficiente para corregir.
8. La misma entrada/configuración produce la misma resolución y diagnósticos.

## 5. Gates de aceptación del frontend

Un gate sólo puede marcarse PASS con evidencia del SHA exacto.

| Gate | Criterio obligatorio |
|---|---|
| Corpus léxico | 100% de tokens definidos en gramática tienen tests positivos; cada clase de error tiene negativos y span esperado. |
| Unicode | XID, NFC, caracteres invisibles/bidi, homoglifos y whitespace adversario con política explícita y tests. |
| Propiedades lexer | fuzz/property tests; progreso y spans válidos en 100% de casos; cero panic/crash. |
| Gramática | 100% de producciones soportadas tienen golden AST y tests de precedencia/associatividad. |
| Recuperación parser | corpus multi-error; sigue analizando después de cada error recuperable y no crea AST validable incorrectamente. |
| Diagnósticos | snapshots estables con código, severidad, labels, notes/help y fix-it cuando aplique; offsets correctos Unicode/CRLF/tab. |
| Resolución | pruebas exhaustivas de shadowing, scopes, símbolos duplicados/no resueltos, visibilidad y múltiples archivos. |
| Tipos | matriz de compatibilidad/coerción/inferencia; pruebas positivas y negativas por operador/tipo. |
| Flujo | CFG con ramas, loops, retornos, caminos inalcanzables y asignación definitiva; análisis no depende de orden accidental. |
| Seguridad | entradas grandes/profundas/adversarias; límites de memoria/profundidad; cero panic. |
| Rendimiento | baseline reproducible en Termux ARM64 y Linux x86_64; medir bytes/s, tokens/s, memoria pico y latencia. No fijar umbrales absolutos sin baseline. |
| Determinismo | mismos inputs/configuración → mismo AST normalizado, símbolos, HIR y diagnósticos. |

## 6. Prioridad de implementación

1. Cerrar contrato de fuentes/spans/diagnósticos y Unicode.
2. Formalizar gramática completa del subconjunto implementado; alinear catálogo del lexer con AST/parser.
3. Fortalecer recuperación y fuzzing lexer/parser.
4. Unificar identidad/tipos entre semántica y HIR, y definir estados de error/inferencia.
5. Completar resolución multiarchivo y módulos antes de añadir sintaxis dependiente de módulos.
6. Definir tipos compuestos, genéricos y coerciones antes de añadirlos a MIR.
7. Construir análisis CFG común para inicialización, retornos y flujo.
8. Añadir incrementalidad por queries/dependencias cuando las entradas y salidas por unidad sean puras y versionadas.

No se añadirán features de sintaxis que no tengan AST, reglas semánticas, lowering, verifier, pruebas y documentación.


## Identidad de expresiones y Typeck — 2026-12-26

La HIR asigna un `ExprId` explícito por body: `BodyId::Function(SymbolId)` o `BodyId::Principal`, más un índice local determinista. La identidad se reserva antes de bajar los hijos, por lo que la secuencia coincide con el recorrido preorden consumido por Typeck. Los IDs no dependen de nombres de variables ni se comparten entre funciones.

`TypeckResults` conserva el ID de la HIR y verifica owner e índice secuencial. El lowering HIR emite directamente el tipo de cada expresión en `TypeckResults`; `main` consume ese resultado. El verifier independiente reconstruye la expectativa desde HIR y `SemanticModel` y exige igualdad con los hechos emitidos. Se registran el destino `SymbolId` de llamadas y el operador normalizado a un enum junto con los tipos de operandos.

Esto elimina la fabricación tardía de IDs y la reconstrucción como ruta primaria, pero todavía no unifica `semantic.rs` con el checker de expresiones: hay lógica de tipado parcialmente duplicada entre el análisis AST y HIR lowering. Además, el lowering HIR todavía conoce tipos del módulo `typeck`; debe extraerse un contrato neutral de hechos y mover la orquestación al lado Typeck para evitar la inversión de dependencias HIR → Typeck. Siguen pendientes la promoción matemática exacta como plan de operación, ajustes/coerciones explícitos, tipos previo/ajustado y metadatos de divergencia/control-flow. `Unknown` no es un tipo de error final: el rechazo de expresiones HIR con `Unknown` permanece como gate.

`ExprId` es estable dentro de un HIR/body inmutable, no una identidad persistente entre ediciones; la incrementalidad futura requiere claves de consulta/dependencias separadas.

### Referencias primarias contrastadas para Typeck/IR

- Rust Compiler Development Guide — HIR, THIR, MIR, type checking y queries: https://rustc-dev-guide.rust-lang.org/overview.html
- Rust compiler `TypeckResults` — tipos de expresiones y ajustes registrados por separado: https://github.com/rust-lang/rust/blob/master/compiler/rustc_middle/src/ty/typeck_results.rs
- Swift SIL — raw/canonical SIL, pipeline de generación y OSSA verificable: https://github.com/swiftlang/swift/blob/main/docs/SIL/SIL.md
- MLIR Dialect Conversion — conversión explícita de tipos, materializaciones y legalización: https://mlir.llvm.org/docs/DialectConversion/
- Kotlin FIR — fases de resolución con invariantes de fase: https://github.com/JetBrains/kotlin/blob/master/docs/fir/fir-basics.md
- Go `go/types.Info` — separación de definiciones, usos, tipos y símbolos implícitos: https://pkg.go.dev/go/types#Info
- OCaml Typedtree — AST posterior al tipado con tipos y rutas resueltas: https://ocaml.org/docs/compiler-frontend

**Aplicación a Aflyx:** identidad de expresión local al body, hechos de tipo emitidos durante el lowering, destinos de llamada por `SymbolId`, registro explícito del operador y tipos de sus operandos, y un verifier que reconstruye expectativas desde HIR. No se añade una capa THIR hasta que patrones, coerciones, métodos, closures o async introduzcan desugaring semántico que la justifique.


### Estados de tipo internos

A partir de esta etapa no existe `Type::Unknown`. `Type::Error` es recuperación tras diagnóstico y no es una variable sin resolver; `Type::InferVar(InferVarId)` representa una incógnita real durante inferencia de retorno (el identificador se deriva del `SymbolId` de la función en este algoritmo); `Type::Dynamic` es una categoría interna reservada para una futura frontera dinámica/FFI y no tiene sintaxis fuente habilitada. Ninguno de estos tres estados puede cruzar la HIR verificada ni llegar a MIR. Los verificadores los rechazan con diagnósticos diferenciados y los checks de compatibilidad los tratan como recuperación sólo donde corresponde.

La distinción sigue el modelo de rustc, que separa errores de inferencia de variables de tipo, y Kotlin FIR, que diferencia error types, type variables y dynamic types: https://github.com/rust-lang/rust/blob/main/compiler/rustc_middle/src/ty/sty.rs y https://github.com/JetBrains/kotlin/blob/master/compiler/fir/cones/src/org/jetbrains/kotlin/fir/types/ConeTypes.kt.


### Referencias comparativas para la siguiente etapa

- **rustc:** `TypeckResults` es local al owner HIR y separa tipos de nodo, resoluciones dependientes del tipo y ajustes; `expr_ty` conserva el tipo pre-ajuste y `expr_ty_adjusted` obtiene el tipo tras los ajustes. Aflyx debe adoptar esa misma distinción antes de insertar coerciones: https://github.com/rust-lang/rust/blob/main/compiler/rustc_middle/src/ty/typeck_results.rs.
- **Kotlin FIR:** el frontend usa fases de resolución explícitas y tipos distintos para errores y dinámicos; los tipos variables forman parte del modelo de inferencia. Aflyx no debe colapsar esos estados en un único sentinel: https://github.com/JetBrains/kotlin/blob/master/docs/fir/fir-basics.md y https://github.com/JetBrains/kotlin/blob/master/compiler/fir/cones/src/org/jetbrains/kotlin/fir/types/ConeTypes.kt.
- **Swift SIL:** el compilador separa raw SIL de canonical SIL y valida invariantes de ownership con OSSA antes de bajar a SSA simple. La lección para Aflyx es que cada frontera IR necesita invariantes verificables y que el lowering no debe borrar información semántica antes de comprobarla: https://github.com/swiftlang/swift/blob/main/docs/SIL/SIL.md y https://github.com/swiftlang/swift/blob/main/docs/SIL/Ownership.md.
