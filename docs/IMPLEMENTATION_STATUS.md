# Aflyx implementation status

## Implemented

### Project and compiler core
- Rust library and binary package.
- Offline-compatible dependency baseline with no external crate dependencies currently declared.
- Lexer with UTF-8 byte spans and recoverable diagnostics.
- Identifiers, integer and decimal numeric tokenization, strings and escape sequences.
- Operators, punctuation, comments and newline tokens.

### Expression frontend
- Expression AST with source spans.
- Pratt parser with arithmetic and comparison precedence.
- Unary expressions and nested expressions.
- Function calls, including nested calls and argument lists.
- Absolute source-span adjustment for expressions parsed from program statements.

### Program frontend
- Indentation processing with Indent and Dedent tokens.
- Diagnostics for tabs, inconsistent indentation and unexpected initial indentation.
- Module declaration syntax.
- Function declarations, typed parameters and optional return types.
- Principal block and indented statement blocks.
- let and var declarations, optional explicit local type annotations, and variable assignment.
- retornar, si/sino si/sino, mientras, romper and continuar statements.
- CLI commands: `--help`, `--version`, `check` and `expr`; `.aflyx` extension is enforced for source files.

### Semantic analysis
- Function signatures collected before body analysis; calls validate names, arity and argument types.
- Integer types Entero8/16/32/64/128 and Natural (unsigned 128-bit), with contextual literal range checking and same-type integer arithmetic/comparisons; Cadena/Texto and Booleano. `Texto + Texto` concatenates; mixed text/numeric addition is rejected.
- Name resolution, duplicate declarations, unknown types and unknown names.
- Arithmetic, comparison and unary operand validation.
- let immutability and var reassignment type checks.
- Return validation inside and outside functions, including missing-return paths for typed functions.
- Structured flow outcomes for fallthrough, return, break and continue.
- Branch-sensitive flow for si/sino si/sino and loop flow for mientras.
- Conservative constant evaluation for signed and unsigned 128-bit integers, booleans and strings, including bounded text concatenation (1 MiB maximum fold); arithmetic uses checked operations, mixed signed/unsigned comparisons avoid lossy casts, and logical `y`/`o` short-circuit.
- Invalid function calls still analyze every supplied argument, preserving diagnostics for undefined names and nested errors even when the callee or arity is invalid.
- Numeric literal range validation for Entero8/16/32/64/128 and Natural, including signed minimum values and rejection of out-of-range magnitudes.
- Decimal32/64 literals with explicit d32/d64 suffixes; Real32/64 scientific literals; complex and interval constructors with typed components; quantized constructors with compile-time raw/scale/zero-point validation.
- Constant conditions select reachable flow while all branches are still semantically analyzed.
- Regression tests cover signed/unsigned 128-bit boundaries, overflow, underflow, division by zero, mixed comparisons and mixed-representation Natural arithmetic, boolean negation and logical short-circuiting, plus diagnostics inside invalid calls.
- Sequential unreachable-statement diagnostics; unreachable code is analyzed in an isolated scope.

## Verification

El registro #348 que sigue es histórico. La validación vigente debe consultarse en los checks de la PR #11 para el SHA más reciente; Android ARM64/Bionic es compilación cruzada y no demuestra ejecución nativa dentro de Termux.

Required CI checks:
- `cargo fmt --all -- --check`
- `cargo clippy --all-targets --locked -- -D warnings`
- `cargo test --locked --no-fail-fast`
- `cargo build --release --locked`
- Linux CLI smoke: `aflyx --version` y `aflyx check examples/hello.aflyx`
- Android ARM64/Bionic cross-check: `cargo check --target aarch64-linux-android --locked`
- `git diff --check`


## S1 — Fundamentos numéricos y contratos (estado vigente)

**Estado: EN CURSO; el runtime numérico y el intérprete MIR ya existen en la rama, pero no están validados en el HEAD actual.** La presencia de código y pruebas no equivale a validación del SHA.

**Último intento observado:** Actions run `51803685098` sobre `b797bc0b1384fb32d53f94c6398fadd6e05c79dd`: release build y CLI smoke pasaron; Android ARM64/Bionic cross-check pasó; Linux falló formato, Clippy y tests (288 unitarias pasaron, 11 fallaron; además 2 contratos y 1 semántica). Los fallos incluyeron fixtures con identificadores reservados, igualdad/representación decimal, intervalo cero por no acotado, `abs` cuantizado, rango entero y una expectativa semántica obsoleta. Se corrigieron fixtures, runtime y lint en commits posteriores con `[skip ci]`; esos cambios todavía no se han ejecutado ni validado.

- Catálogo compartido en `src/numeric.rs`, con dominios I/U8–128, BigInt, Rational, Decimal32/64, F16/BF16/F32/F64, C64/C128, intervalos y cuantizados; reglas de promoción y contratos numéricos.
- Tipos fuente sin signo U8/U16/U32/U64/U128 reconocidos; `src/mir/execute.rs` incluye pruebas de lowering y ejecución para los cinco anchos.
- Runtime en `src/numeric_runtime.rs` y submódulos: BigInteger, Rational, Decimal, BinaryFloat, Complex, Interval y Quantized. `NumericValue` centraliza operaciones y conversiones.
- Intérprete MIR acotado en `src/mir/execute.rs`: valores SSA, argumentos de bloques, saltos, ramas, retornos, llamadas, pre/postcondiciones, propagación de errores y límites de pasos, profundidad y bits numéricos.
- CLI `aflyx run` analiza fuente, baja HIR a MIR y ejecuta `__aflyx_principal` mediante `execute_detailed`; reporta flags decimales e IEEE-754.
- Hay pruebas unitarias del runtime y del intérprete para enteros sin signo, overflow, conversiones, complejos, flotantes, decimales, cuantizados, intervalos, contratos y límites de recursos. Su existencia no afirma que hayan pasado en el HEAD actual.
- El checker combina intervalos, DBM, congruencias y SAT proposicional en los fragmentos conectados; no equivale a SMT aritmético completo ni a prueba formal general.
- Las funciones `exp/ln/sin/cos` de intervalos permanecen deliberadamente conservadoras cuando no hay cotas estrechas certificadas.

Pendiente para cerrar S1: auditar la cobertura completa operación × tipo × conversión; demostrar que cada NumericContract se aplica en todos los caminos ejecutables; corregir cualquier defecto encontrado; añadir/terminar pruebas de propiedades, diferenciales, fuzz/adversariales y fuente→AST→semantic→HIR→MIR→runtime; implementar backend AOT que emita código máquina real desde MIR verificada; validar build/tests/Clippy/release/CLI, objetos y ejecutables nativos Linux y Android ARM64/Bionic sobre SHA exacto; y ejecutar pruebas nativas en Termux/Bionic. La compilación cruzada Android no sustituye la ejecución nativa.


## Bloque 1.1 — Análisis de flujo de datos

**Estado: implementado y validado en GitHub Actions #201.**

Validación del commit `7c975f608f220f2a8a1b0e13edb1190df94a74a2`: formato correcto, 153 pruebas superadas, build release, smoke test CLI, diff check y Android `cargo check --target aarch64-linux-android` correctos.

Implementado en el compilador:
- Análisis de variables vivas (live-in/live-out) por bloque, con iteración hasta punto fijo.
- Análisis de definiciones alcanzantes con identidad de bloque e índice de sentencia, unión en ramas y eliminación de definiciones anteriores dentro de cada bloque (transferencia kill/gen).
- Análisis de inicialización definida mediante intersección de estados de predecesores.
- Los parámetros de funciones comienzan inicializados; también se propagan las definiciones e inicializaciones del bloque de entrada.
- Las expresiones de condiciones, retornos y valores se incluyen en el conjunto de usos.

Límite explícito: el AST actual no permite declarar variables sin inicializador. El análisis por nombre de este bloque cubre el lenguaje existente; la pasada por SymbolId y su integración con el checker se desarrolla en el bloque 1.3. Los diagnósticos de lectura antes de inicialización requieren incorporar primero esa forma sintáctica.

## Bloque 1.2 — Resolución léxica de símbolos

**Estado: resolver implementado; run #216 validó sus pruebas y el target Android. La integración con dataflow se añade en el bloque 1.3.**

La rama de trabajo introduce `src/symbols.rs`:
- IDs estables por declaración para funciones, parámetros y variables locales.
- Tabla de ámbitos léxicos anidados y búsqueda desde el ámbito más interno.
- Shadowing permitido entre ámbitos distintos; duplicados rechazados dentro del mismo ámbito.
- Resolución de llamadas adelantadas y recursivas.
- Diagnósticos para variables/funciones no definidas y reasignación de bindings inmutables.
- Referencias y declaraciones indexadas por offsets de bytes.

Ocho pruebas nuevas cubren identidad de parámetros/locales, shadowing, aislamiento de ámbitos, llamadas adelantadas, nombres desconocidos, inmutabilidad y asignación mutable.

**Límite actual:** el resolver todavía no alimenta el checker semántico ni reemplaza las claves por nombre de `dataflow`. No declarar terminado el bloque hasta integrar SymbolId en los hechos de flujo, probar shadowing a través de CFG y ejecutar CI Linux + Android en el head exacto.


## Bloque 1.6 — Refinamiento de predicados por intervalos

**Estado: implementado y validado en GitHub Actions #348, SHA `d573a595d63ffc01688c6305e18842ad8905df7f`.**

- Añade demostración conservadora de comparaciones enteras usando cotas de intervalos.
- Distingue probado, refutado y desconocido mediante `Option<bool>`; desconocido no se trata como verdadero.
- Refina cotas bajo condiciones verdaderas simples y conjunciones.
- Admite comparaciones con el literal a la izquierda invirtiendo el operador.
- Los estados abstractos vacíos representan caminos inalcanzables; las propiedades son verdaderas de forma vacua en esos caminos.
- No se conecta todavía con contratos de funciones, refinamientos de tipos ni eliminación de checks runtime.
- No se modelan todavía negación de predicados, disyunciones para refinamiento, rangos simbólicos generales ni relaciones entre dos variables.

El análisis opera sobre CFG, usa widening para converger en ciclos, expone aristas factibles y alimenta la inicialización definida. Sus resultados y límites están cubiertos por pruebas positivas, negativas y de bucles; no se usa como prueba formal ni como optimizador.

## Bloque 1.7 — HIR estructural tipada

**Estado: implementada y endurecida; validada en GitHub Actions #348 sobre `d573a595d63ffc01688c6305e18842ad8905df7f`.**

- Introduce una HIR independiente del AST superficial y del backend C.
- Convierte expresiones y sentencias a nodos HIR con spans y `SymbolId` resueltos.
- Conserva funciones, parámetros, locales, asignaciones, retornos, ramas, bucles y controles de bucle.
- Introduce tipos HIR explícitos para unidad, booleano, enteros con ancho/signo y texto. Unknown es solo un centinela de error y no puede aparecer en una HIR validada.
- Comprueba tipos de argumentos, operadores, asignaciones y retornos durante el lowering.
- Incluye un verificador estructural que comprueba identidad/clase de símbolos, mutabilidad y referencias.
- `Unknown` se conserva como desconocido; nunca se interpreta como prueba de compatibilidad.
- El verificador también valida nombres de efectos y propagación de capacidades/fallos por llamadas anidadas y ramas.

Límites: la HIR todavía conserva expresiones estructuradas; no es MIR, no introduce temporales SSA ni bloques de parámetros, y no genera C. Los tipos decimales, genéricos, colecciones y tipos algebraicos siguen pendientes.

## Not implemented

- for loops and pattern matching.
- Complete module loading and import resolution.
- Rich type system, generics, structs, enums and traits.
- Ownership, borrowing and lifetime analysis.

- Code generation and executable backend.
- Runtime, standard library and package manager.
- UI-IR, UI runtime and platform renderers.
- IDE, debugger and complete developer tooling.
- Formal verification of compiler correctness.


## Estado vigente de MIR y análisis matemático (snapshot de `work/congruence-analysis`)

- **MIR/SSA:** implementadas en `src/mir.rs` y `src/mir/lower.rs`. `aflyx check` baja HIR validada a MIR tipada y ejecuta el verificador. Incluye CFG explícito, parámetros de bloque SSA, merges de ramas y backedges de bucles. El intérprete ejecutable de MIR está en `src/mir/execute.rs` y el comando `aflyx run` lo invoca; esto es ejecución interpretada, no codegen nativo ni prueba de corrección del compilador. Validación del estado actual pendiente.
- **Backend/codegen nativo:** no implementado todavía. Decisión arquitectónica para S1: Cranelift 0.139.1 como backend Rust para AOT y emisión de objetos (MSRV declarada 1.98.0); `aflyx build` debe producir ejecutables ELF enlazados con el ABI/sysroot del target. Los tipos numéricos avanzados usarán helpers del runtime Rust mediante ABI versionada; no se expondrán layouts Rust como ABI. La compatibilidad AArch64 de Cranelift no se considerará prueba de Android/Bionic: se exige enlazado y ejecución nativa Termux. Especificación y gates: `docs/11_NATIVE_CODEGEN.md`.
- **DBM:** dominio relacional y análisis sobre CFG; integra refinamientos con intervalos para diferencias `x - y <= c`. Conservador ante overflow y widening.
- **SAT:** solver proposicional Tseitin/DPLL integrado como fallback conservador para condiciones booleanas puras. `UNKNOWN` no prueba una propiedad.
- **Congruencias:** dominio abstracto de residuos/divisibilidad y análisis por CFG. Sus estados y pruebas de condiciones participan en el análisis combinado con intervalos y DBM; las constantes demostradas refinan intervalos.
- **Producto reducido parcial DBM+congruencias:** reducción iterativa por igualdades, constantes y propagación de residuos en ambos sentidos; si la intersección resulta incompatible, se descartan esos estados relacionales y se conserva el análisis de intervalos. No hay aún reducción completa con intervalos ni dominios de mayor precisión.
- **Validación:** run #51700987676 PASS en Linux x86_64 y Android ARM64/Bionic sobre el SHA exacto `f368b3055e92ec719882acd83e485aa9d2bd27ae`. Incluye el producto reducido parcial, los tests de contratos y las regresiones de ramas. Android pasó cross-check ARM64/Bionic; no demuestra ejecución nativa Termux.

## Safety and guarantees

No memory-safety, formal-verification, sandboxing or generated-program safety guarantee is claimed beyond what has actually been implemented and tested. Rust's memory-safety properties do not by themselves prove the correctness or safety of Aflyx programs or compiler behavior.

## Development principle

Implementation status must reflect executable code and reproducible tests. Planned features must remain explicitly marked as not implemented until code, regression tests and documentation support the claim.

## Bloque 0.4 — Condicionales `si/sino`

**Registro histórico del bloque 0.4 (2026-12-24).** El estado actual está consolidado en los bloques 0.6–0.8 y en la sección `Current limitations`.

### Implementado
- Nodo condicional en el AST con condición, rama principal y rama alternativa opcional.
- Análisis sintáctico de `si condición:` y `sino:`.
- Condicionales anidados.
- Comprobación semántica de que la condición sea `Booleano`.
- Ámbitos independientes para ambas ramas.
- Acceso y asignación a variables mutables declaradas en el ámbito exterior.
- Comprobación de retorno: ambas ramas deben retornar para garantizar el retorno del condicional.
- Detección de código inalcanzable después de un retorno garantizado.
- Análisis de errores dentro de código inalcanzable.

### Validación comunicada
- `cargo fmt --check`: correcto.
- `cargo test --offline`: 58 pruebas superadas, 0 fallidas.
  - `compiler_core`: 11.
  - `program_frontend`: 10.
  - `semantic`: 37.
- `git diff --check`: correcto.

### Límites que existían al cerrar el bloque 0.4
Los límites de esta instantánea histórica fueron abordados parcialmente en los bloques 0.5–0.8: `sino si`, bucles, `romper`, `continuar` y evaluación constante ya están implementados. Siguen pendientes un CFG general y análisis de flujo de datos completo.

## Bloque 0.5 — Bucles mientras

**Registro histórico del bloque 0.5 (2026-12-24).** La cifra de pruebas y los límites siguientes corresponden a esa etapa, no al estado actual.
**Fecha:** 2026-12-24.

Implementado:
- Nodo `Statement::While` con condición, cuerpo y span.
- Parser de `mientras condición:` y bloques indentados.
- Validación semántica de condición `Booleano`.
- Ámbito independiente para las variables locales del bucle.
- Validación de asignaciones a variables mutables externas.
- Análisis semántico del cuerpo, incluidos errores y código inalcanzable.
- El bucle no garantiza retorno: puede ejecutarse cero veces.
- Pruebas de parsing, spans absolutos, condiciones, ámbitos, asignaciones y anidamiento.

Validación comunicada:
- `compiler_core`: 11 pruebas.
- `program_frontend`: 11 pruebas.
- `semantic`: 43 pruebas.
- Total: 65 pruebas, 0 fallos.

Límites de esa etapa, posteriormente ampliados en los bloques 0.6–0.8: el código actual incluye `romper`, `continuar` y evaluación constante conservadora. Siguen sin existir análisis de terminación general ni CFG completo.

## Bloque 0.6 — Control de bucles: romper y continuar

**Estado:** implementado y validado localmente.
**Fecha:** 2026-12-24.

Implementación:
- AST y parser reconocen `romper` y `continuar`.
- El análisis semántico rechaza ambos controles fuera de bucles.
- Modelo de flujo con resultados independientes: continuación normal, retorno, ruptura y continuación del bucle.
- Los bucles consumen sus propias rupturas y continuaciones.
- Se conserva el análisis de ramas condicionales mixtas y bucles anidados.
- Se detecta código inalcanzable después de controles terminales.

Validación:
- `cargo fmt`
- `cargo test --offline`: 73 pruebas superadas (11 núcleo, 11 frontend y 51 semánticas).
- `git diff --check`: correcto.

Límites pendientes:
- No se demuestra que un bucle termine.
- `mientras` se considera potencialmente ejecutable cero veces.
- No hay todavía análisis de flujo de datos ni de valores constantes.
- No se implementan funciones anidadas ni cierres.

## Bloque 0.7 — Cadenas `sino si`

Estado: implementado; validación automatizada ejecutada en el entorno de desarrollo.

- El AST conserva `else_branch` y añade `else_if_branches`.
- El parser admite múltiples ramas `sino si condición:` y un `sino:` final opcional.
- Se comprueba que todas las condiciones sean booleanas.
- Cada rama dispone de un ámbito independiente.
- El análisis combina los resultados de flujo de todas las ramas.
- Las funciones con retorno declarado deben retornar en todas las rutas posibles.
- Sin rama final `sino`, se conserva la posibilidad de continuar.
- Se incluyen pruebas de retorno completo, rutas incompletas, condición inválida y aislamiento de ámbitos.

Límites: el análisis de flujo sigue siendo conservador y no constituye todavía un CFG; no evalúa condiciones constantes ni demuestra terminación de bucles.

## Bloque 0.8 — Evaluación constante y flujo de control

Implementado en el código:
- Evaluador constante puro y conservador para enteros, booleanos y cadenas.
- Operaciones aritméticas con `checked_*`; overflow y división/modulo por cero no producen constantes.
- Flujo sensible a condiciones constantes en `si` y cadenas `sino si`.
- Flujo de bucles constantes verdaderos/falsos, incluyendo retorno, ruptura y continuación.
- Las ramas siguen analizándose para detectar errores aunque no sean ejecutables.

Validación pendiente en el entorno local del proyecto.


## Bloque 0.9 — Representación de flujo de control (CFG)

**Implementación inicial en revisión; validación CI pendiente.**

- Añade un CFG independiente por función y por bloque `principal`.
- Representa bloques básicos, saltos, bifurcaciones, retornos y salida.
- Baja `si/sino si/sino` a ramas con bloque de unión.
- Baja `mientras` a condición, cuerpo, salida y arista de retorno.
- `romper` y `continuar` apuntan a la salida y condición del bucle más interno.
- Conserva las sentencias fuente en los bloques para las siguientes pasadas.
- Incluye pruebas estructurales de aristas, terminadores, ramas terminales y bucles anidados.

Límites:
- No existe aún análisis de inicialización definida ni propagación de estados por las aristas.
- El CFG conserva expresiones y sentencias AST; no es todavía HIR/MIR.
- No hay lowering de llamadas, temporales, SSA, tipos de bloque ni backend.
- La validación solo se considerará cerrada cuando CI ejecute formato, suite offline y build sobre el head exacto.


## Bloque 1.0 — Análisis estructural del CFG

**Estado: implementado; CI de la integración #198/#199 correcto.**

Implementado:
- Sucesores y predecesores de cada bloque.
- Cálculo de bloques alcanzables desde la entrada.
- Cálculo iterativo de dominadores mediante punto fijo.
- Validación de IDs, terminadores finales y destinos de aristas.
- Los bloques inalcanzables se conservan para diagnóstico y no contaminan dominadores.

El bloque 1.1 añade análisis de flujo de datos; sus diagnósticos semánticos completos siguen pendientes.


## Bloque 1.3 — Flujo de datos con identidad de símbolo

**Implementado y validado en GitHub Actions #220 (Linux y Android ARM64 Bionic).**

- Mantiene la API histórica de flujo por nombre para no romper consumidores existentes.
- Añade una pasada paralela cuyos conjuntos live-in/live-out, reaching definitions e inicialización se indexan por SymbolId.
- Vincula parámetros al nombre de su función propietaria para evitar colisiones entre funciones con parámetros homónimos.
- Conserva identidades distintas para variables sombreadas incluso cuando sus nombres coinciden.
- Los estados de inicialización expuestos se restringen a los símbolos vivos en live-in/live-out; una variable local ya fuera de alcance no contamina bloques posteriores.
- La prueba de vivacidad coloca el uso en un bloque CFG posterior a la declaración: una variable definida antes del uso dentro del mismo bloque no pertenece a live-in de ese bloque.
- El bloque 1.5 añade declaraciones mutables tipadas sin inicializador y diagnósticos de lectura antes de inicialización.

## Bloque 1.4 — Efectos tipados inspirados en Blood

**Implementado y validado en GitHub Actions #223 (Linux y Android ARM64 Bionic).**

- Las firmas admiten cláusulas `necesita Capacidad, ...` y `falla Error, ...`.
- El checker detecta efectos duplicados en una misma firma.
- Cada llamada entre funciones exige que el llamador declare las capacidades y fallos posibles del llamado.
- El análisis recorre expresiones, argumentos, condiciones, ramas y bucles.
- La composición es transitiva por contrato: cada función valida sus llamadas directas y los llamadores confían en firmas verificadas.
- Los diagnósticos señalan el identificador de la llamada.
- `principal` es por ahora la frontera de autoridad del host; sus grants explícitos quedan pendientes.
- No hay todavía efectos inferidos desde intrínsecos, recuperación de errores ni runtime de capacidades. No se afirma aislamiento de seguridad en ejecución.

Sintaxis inicial:

```aflyx
funcion leer_config(ruta: Texto) -> Texto necesita Fs falla IoError:
    retornar ruta

funcion iniciar(ruta: Texto) -> Texto necesita Fs falla IoError:
    retornar leer_config(ruta)
```


## Bloque 1.5 — Declaraciones sin inicializador e inicialización definida

**Implementado y validado en GitHub Actions #227: Linux x86_64 y Android ARM64 Bionic.**

- Añade `var nombre: Tipo` para declarar una variable mutable sin valor inicial.
- `let` continúa exigiendo inicializador; una variable sin valor necesita tipo explícito.
- El resolver asigna SymbolId independiente a cada declaración, incluido el shadowing.
- El CFG conserva las declaraciones sin tratarlas como escrituras.
- La pasada de inicialización definida reutiliza los estados SymbolId y la intersección de predecesores.
- Los usos se comprueban en el punto exacto de lectura; el lado derecho de una asignación se evalúa antes de inicializar su destino.
- Se aceptan asignaciones previas a la primera lectura y asignaciones realizadas en todas las ramas.
- No se presupone que un bucle se ejecute; una asignación exclusiva dentro de él no garantiza inicialización al salir.
- Se añaden pruebas positivas y negativas para ramas, bucles, autolectura y shadowing.

El narrowing conservador por condiciones del CFG se incorporó en el bloque 1.8 mediante aristas factibles e intervalos. Sigue sin equivaler a ownership/borrow checking ni a una prueba formal.

## Validación integrada — GitHub Actions #227

- Commit validado: `ac60f4e906081a67a3ffbf083e28668f5c767597`.
- Linux x86_64: formato, 185 pruebas, build, smoke test y diff whitespace correctos.
- Android ARM64: comprobación de compilación para `aarch64-linux-android` correcta.
- El run valida el head exacto de la rama `feat/symbol-resolution-v2`; no se ha integrado todavía en `main`.

## Próximo bloque — Contratos verificables (dirección Rattle)

Diseñar e integrar `requiere` y `garantiza` en firmas de funciones, representar las condiciones en AST/HIR y generar obligaciones de verificación. La aceptación de sintaxis no contará como prueba: se exigirán diagnósticos para contratos incumplidos, pruebas de casos demostrables y checks runtime cuando el verificador no pueda demostrar una propiedad.


## Auditoría de integración — pipeline de validación

Se detectó una brecha en la CLI: antes `aflyx check` ejecutaba únicamente parser y checker semántico, por lo que no ejercitaba resolver, efectos, lowering HIR ni validación CFG.

Ahora `aflyx check` ejecuta análisis semántico, resolución de símbolos, efectos, inicialización definida, intervalos, lowering HIR y validación estructural CFG. Los diagnósticos se acumulan antes del lowering.

La HIR conserva el nombre del módulo y las cláusulas `necesita`/`falla` con sus spans originales. Se agregan regresiones para preservación de metadatos y rechazo CLI de una capacidad no propagada.

Esto no equivale a MIR, ownership/borrowing, verificación formal ni ejecución del programa. La actualización del bloque 1.8 integra intervalos y flujo de datos en el checker; siguen siendo análisis estáticos conservadores, no una prueba completa de contratos.


La auditoría también conectó `check_definite_initialization` al comando CLI. `aflyx check` ya no se limita a tener la pasada disponible en biblioteca: rechaza una lectura de `var` sin inicializar en cualquier ruta de control. La regresión CLI cubre expresamente este caso.


## Validación de auditoría — GitHub Actions #245

Commit de código validado: `9211951459464989d5a49731d6609ef592fedc59`.

- Linux x86_64: `cargo fmt --all -- --check`, 196 pruebas, build release, smoke CLI, artefacto y `git diff --check`: correctos.
- Android ARM64: `cargo check --target aarch64-linux-android --locked`: correcto.
- El smoke CLI confirma que `aflyx check examples/hello.aflyx` recorre semántica, efectos, HIR y CFG.
- La suite incluye regresiones CLI para propagación de efectos y lectura antes de inicialización.

La comprobación Android es compilación cruzada para el target Bionic; no demuestra ejecución nativa dentro de Termux/Android.


## Bloque 1.8 — Cierre de brechas en frontend, HIR y análisis estático

Este bloque completa y conecta capacidades que ya existían parcialmente; no introduce MIR ni declara terminado el compilador.

- El carácter # funciona como comentario de línea sin alterar cadenas.
- Las declaraciones de módulo aceptan rutas segmentadas y rechazan segmentos vacíos o separadores finales.
- Unidad es un tipo semántico real. Las funciones sin anotación infieren retorno mediante punto fijo entre llamadas; sin retornos de valor infieren Unidad. Los ciclos recursivos sin tipo resoluble requieren anotación explícita.
- La negación unaria solo acepta enteros con signo, conserva el ancho del operando y propaga el contexto en expresiones anidadas.
- La inferencia contextual de literales enteros se aplica de forma consistente en semántica y HIR.
- Los literales/tipos decimales se rechazan con diagnóstico específico hasta aprobar el ADR obligatorio de representación, precisión y overflow; no se simula una semántica incompleta.
- El análisis de intervalos se ejecuta en CFG: propaga estados, refina ramas, converge en ciclos mediante widening y expone aristas factibles.
- El checker diagnostica divisiones/módulos por cero demostrables y código inalcanzable demostrado por intervalos. La inicialización definida reutiliza esas aristas para evitar falsos positivos en ramas imposibles.
- HIR exige tipos concretos, valida completitud de retornos por ramas/bucles, rutas de módulo, nombres de función únicos, ámbito léxico de SymbolId, mutabilidad, firmas, argumentos, operadores y control de bucles.
- El verificador HIR comprueba además identificadores de efectos y propagación de capacidades/fallos por llamadas anidadas y ramas; valida nombres de símbolos, parámetros inmutables y unicidad de nombres por ámbito, preservando shadowing en bloques anidados.
- `Texto + Texto` está implementado en semántica y HIR; la evaluación constante pliega concatenaciones hasta 1 MiB para demostrar condiciones sin crecimiento de memoria ilimitado.
- El parser limita expresiones anidadas a 256 niveles y bloques a 128; las entradas excesivas reciben diagnósticos y recuperación, no recursión ilimitada.
- El corpus adversarial incluye 512 fuentes deterministas generadas, además de casos explícitos de profundidad extrema.
- El código del compilador y la CLI prohíbe `unsafe` mediante `#![forbid(unsafe_code)]`.
- aflyx check muestra fragmento de código y subrayado preciso; la suite incorpora corpus adversarial de parser y regresiones positivas/negativas.
- CI valida también cambios de documentación, ejecuta Clippy con warnings como errores y comprueba el diff real del PR.

**Validado:** GitHub Actions #348 sobre el SHA exacto `d573a595d63ffc01688c6305e18842ad8905df7f`. Linux: 294 pruebas, formato, Clippy estricto, build release, smoke CLI, artefacto y diff whitespace correctos. Android: `cargo check` ARM64/Bionic correcto. La compilación cruzada no demuestra ejecución nativa dentro de Termux.

**Fuera del alcance de este bloque:** contratos requiere/garantiza, MIR/SSA, ownership/borrowing/lifetimes, backend C/runtime, módulos/imports ejecutables, concurrencia, optimizador y UI-IR/IDE. No se declaran completos.


## Bloque 1.8 — Dominio abstracto de congruencias

**Estado: implementado y validado en GitHub Actions #368 sobre el SHA exacto `8f0a9bc8a8b43b0d97e8eefc1b401bd8f33e6ede`.**

- Añade `src/congruence.rs`, un dominio abstracto de congruencias enteras (x \equiv r \pmod m).
- `m = 0` representa una constante exacta y `m = 1` representa TOP.
- Incluye normalización de residuos negativos, pertenencia, join, suma, resta y multiplicación abstractas.
- Las operaciones usan aritmética comprobada; ante overflow del propio dominio amplían a TOP en vez de fabricar una restricción.
- Las pruebas comprueban inclusión de resultados concretos en resultados abstractos para muestras finitas, join y casos límite.
- Este dominio permite expresar propiedades de paridad y divisibilidad que los intervalos no representan.

**Validación #368:** 254 pruebas Rust superadas; formato, Clippy con `-D warnings`, build release, smoke CLI, artefacto Linux, `git diff --check` y compilación cruzada Android ARM64/Bionic correctos. La validación Android es cross-check, no ejecución nativa en Termux.

**Límite:** es un dominio independiente con tests unitarios; aún no forma un producto reducido con intervalos, no refina ramas del CFG y no demuestra contratos. No está integrado en `aflyx check`.


## Bloque 1.9 — Lógica proposicional y motor SAT acotado

**Validado en GitHub Actions #372 sobre el SHA exacto `d9a6066ffed8099fe95b8bbef81b29fc4621b787`:** 315 pruebas Rust, 0 fallidas; rustfmt, Clippy con `-D warnings`, build release, smoke CLI, artefacto Linux, `git diff --check` y compilación cruzada Android ARM64/Bionic correctos. Android cross-check no equivale a ejecución nativa Termux.

- Añade src/logic.rs con fórmulas booleanas: constantes, variables, negación, conjunción, disyunción, implicación y equivalencia.
- Traduce fórmulas a CNF mediante variables auxiliares de Tseitin.
- Resuelve SAT con propagación unitaria y búsqueda DPLL determinista.
- Devuelve Sat(model), Unsat o Unknown al agotar el presupuesto.
- Unknown nunca debe interpretarse como demostración.
- Incluye pruebas para modelos, contradicciones, implicación, equivalencia, constantes, conectivos vacíos y límites de búsqueda.

**Límite:** el motor SAT es proposicional; no es SMT, no conoce aritmética de enteros ni demuestra contratos por sí solo. La integración con expresiones fuente se describe en el bloque 1.10.


## Bloque 1.10 — Integración inicial de lógica proposicional en condiciones

**Validado en GitHub Actions #372 sobre el SHA exacto `d9a6066ffed8099fe95b8bbef81b29fc4621b787`:** el run completo pasó con 315 pruebas Rust, formato, Clippy estricto, build release, smoke CLI, artefacto Linux, diff whitespace y Android ARM64/Bionic cross-check.

- El motor SAT acepta fórmulas construidas a partir de expresiones booleanas puras del AST.
- Las comparaciones se convierten en átomos estables identificados mediante SymbolId; el shadowing no mezcla variables.
- Se rechazan llamadas dentro de los átomos porque sus efectos/estabilidad no están modelados por esta pasada.
- La prueba de condiciones del análisis por intervalos usa SAT como fallback para demostrar contradicciones o tautologías proposicionales.
- Si el solver devuelve SAT o Unknown sin una demostración concluyente, el análisis conserva el resultado desconocido y no elimina caminos.
- Se añaden pruebas para una contradicción construida desde el AST y la identidad léxica de símbolos.

**Límite:** no existe todavía razonamiento aritmético entre comparaciones diferentes (por ejemplo, no deriva x < 5 de x < 3), ni cuantificadores, SMT, contratos o VCs. La integración es proposicional y conservadora.

## Bloque 1.11 — Dominio relacional de diferencias (DBM)

**Implementado y validado en GitHub Actions #406 sobre el SHA exacto `ed647e9b1a95640ca9cd546b30e48d4bfe460b0b`.**

- Añade un dominio DBM sobre identidades SymbolId. Cada restricción representa x - y <= c; el nodo cero permite codificar límites superiores e inferiores.
- El cierre transitivo deriva relaciones entre variables y detecta ciclos negativos como estados inconsistentes.
- Incluye operaciones de restricción, igualdad con desplazamiento, consulta de implicación, olvido de variables, meet e join.
- La unión conserva únicamente límites válidos en ambos estados; la intersección combina restricciones y vuelve a cerrar la matriz.
- El overflow al sumar caminos descarta el límite derivado: reduce precisión, pero no crea una demostración falsa.
- Las pruebas cubren transitividad, contradicciones, límites absolutos, igualdad, join/meet, olvido y overflow.

**Límite:** este dominio es una primitiva matemática aislada; todavía no está conectado al CFG, al refinamiento de ramas ni a aflyx check. No es aún un dominio octagonal, polyhedral ni SMT, y no verifica contratos.


### Seguimiento de validación del bloque 1.11

- El run #380 sobre el head anterior falló por formato y Clippy; no se usó como evidencia de validación.
- Las correcciones posteriores se validaron en el run #406 sobre `ed647e9b1a95640ca9cd546b30e48d4bfe460b0b`.
- **Resultado #406:** 81 pruebas de biblioteca, además de todas las suites de integración; rustfmt, Clippy con `-D warnings`, build release, smoke CLI, artefacto Linux, `git diff --check` y compilación cruzada Android ARM64/Bionic correctos.
- La validación Android es cross-check de compilación; no demuestra ejecución nativa dentro de Termux.


## Bloque 1.12 — Lowering HIR → MIR y verificación MIR en CLI

**Implementado y validado en GitHub Actions #406 sobre el SHA exacto `ed647e9b1a95640ca9cd546b30e48d4bfe460b0b`.**

- Añade `src/mir/lower.rs` para convertir HIR validada en MIR tipada con CFG explícito y SSA mediante parámetros de bloque.
- Lowering de funciones y del bloque `principal` (como función sintética `__aflyx_principal`).
- Soporta tipos Unidad, Booleano, texto e enteros; constantes, locales, operaciones unarias/binarias y llamadas.
- Construye merges SSA para `si/sino`, incluidos locales declarados antes de la rama y asignados en todos los caminos que continúan.
- Construye cabeceras de bucle con parámetros SSA y aristas de backedge; `romper` y `continuar` transfieren el estado a los destinos del bucle.
- `aflyx check` ejecuta ahora lowering y verificación MIR antes de aceptar el programa.
- Añade pruebas de regresión para merge SSA de ramas y bucles con backedge, `romper` y `continuar`.

**Validación #406:** 81 pruebas unitarias de biblioteca superadas; todas las suites de integración, formato, Clippy estricto, build release, smoke CLI, artefacto Linux, diff whitespace y Android ARM64/Bionic cross-check correctos.

**Límites:** es un lowering inicial, no un backend. No genera código C ni ejecutables desde MIR; aún no representa memoria, ownership/borrowing/lifetimes, efectos/capacidades, excepciones, concurrencia ni UI-IR. Las llamadas MIR conservan el nombre de función, no el SymbolId; las instrucciones MIR aún no preservan spans de origen. No declarar MIR ni el compilador completos.


## Bloque 1.13 — Análisis relacional DBM sobre CFG e integración con intervalos

**Implementado y validado en GitHub Actions #425 sobre el SHA exacto `945c97fb532b0cd7ed1a6104d2051f6d4e7d4143`.**

- Añade análisis de flujo de datos DBM por función y bloque CFG, con estados de entrada/salida, predecesores y propagación por aristas.
- Refina comparaciones enteras de diferencia, incluyendo formas `x - y + c`, desigualdades estrictas/no estrictas y igualdades.
- Reconoce asignaciones afines `x = y + c` y constantes cuando puede demostrar que el resultado cabe en el tipo destino.
- Añade widening DBM que elimina restricciones que se debilitan, para convergencia en ciclos.
- Integra los estados DBM en el análisis de intervalos: refina cotas, combina pruebas de ambos dominios y detecta ramas contradictorias.
- Si los dominios discrepan, el análisis conserva ambas ramas; no permite que una contradicción entre aproximaciones se convierta en una prueba.
- Las transferencias afines se descartan cuando puede haber overflow entero; se conserva el comportamiento conservador de intervalos.

**Validación #425:** 86 pruebas unitarias, suites de integración, rustfmt, Clippy estricto, build release, smoke CLI, artefacto Linux, diff whitespace y Android ARM64/Bionic cross-check correctos.

**Límites:** la reducción actual fluye principalmente de DBM hacia intervalos; no es todavía un producto reducido simétrico con congruencias. Las autoasignaciones como `x = x + c` olvidan las relaciones de `x` en lugar de transformar su fila/columna. Las disequaciones no convexas y expresiones fuera de la forma de diferencias quedan sin refinar. No hay todavía octágonos, poliedros, SMT ni certificados.

## Bloque 1.14 — Congruencias conectadas al análisis combinado del CFG

**Implementado y validado en GitHub Actions #51699863996 sobre `aabb229570015ddb00237acce58e9c70bb3c66aa`.**

- El análisis de congruencias por CFG se ejecuta junto con DBM e intervalos.
- En cada bifurcación, el checker combina pruebas de los tres dominios. Una rama se poda solo cuando una prueba conservadora la demuestra imposible y no existe una prueba contradictoria.
- Si los dominios discrepan, se conserva el estado desconocido y no se poda ninguna rama.
- Los estados de congruencia también refinan intervalos cuando representan constantes exactas.
- Se añade una regresión de paridad con un bucle que incrementa de dos en dos: la rama impar queda inalcanzable según el análisis combinado.

**Límite:** no es todavía un producto reducido completo, ni octágonos/poliedros/SMT, ni contratos/VCs. La integración usa únicamente hechos demostrables por cada dominio.



## Bloque 1.14 — Análisis de congruencias y producto con intervalos

**Implementado y validado en GitHub Actions #450 sobre el SHA exacto `aabb229570015ddb00237acce58e9c70bb3c66aa`.**

- Añade análisis de congruencias por CFG con estados de entrada/salida y joins sobre rutas.
- La intersección de clases usa CRT generalizado; incompatibilidad representa bottom y overflow de cálculo ensancha a TOP.
- Transfiere constantes, copias, negación y operaciones enteras `+`, `-`, `*`; reconoce residuos de `%` cuando la clase permite determinarlos.
- Prueba igualdades con constantes y condiciones de divisibilidad como `x % 2 == 0`; refina ramas con meet cuando es representable.
- Integra el análisis en el flujo de intervalos: las congruencias exactas estrechan intervalos y las pruebas de residuo pueden descartar ramas.
- Si intervalos, DBM y congruencias discrepan, se conservan ambas ramas; no se fuerza una conclusión.
- Pruebas nuevas: contador de bucle que avanza de dos en dos, rama imposible tras multiplicación por dos e integración con el análisis de intervalos.

**Validación #450:** 92 pruebas unitarias, suites de integración, rustfmt, Clippy estricto, build release, smoke CLI, artefacto Linux, diff whitespace y Android ARM64/Bionic cross-check correctos.

**Límites:** el producto sigue siendo parcial: los tres análisis se ejecutan por separado y reducen principalmente el dominio de intervalos; no hay reducción simétrica completa entre DBM y congruencias. Las disequaciones no convexas y muchas condiciones aritméticas permanecen UNKNOWN. No sustituye SMT ni genera certificados.


## Bloque 1.15 — Autoactualizaciones relacionales y fallo conservador entre dominios

**Implementado y validado en GitHub Actions #458 sobre el SHA exacto `0186ad50d310366631fa8d0b968628e13637bd14`.**

- DBM ahora modela `x = x + c` desplazando la fila y la columna de la variable, preservando relaciones con otras variables y con el nodo cero.
- La transferencia solo conserva esa relación cuando las cotas actuales demuestran que el resultado cabe en el tipo; ante overflow posible, olvida la variable.
- Si intervalos, DBM y congruencias producen pruebas incompatibles, el análisis no aplica refinamientos de rama y propaga ambos caminos sin asumir la condición.
- Añade regresiones para autoactualización relacional segura y para el comportamiento conservador ante pruebas abstractas contradictorias.

**Validación #458:** 94 pruebas, rustfmt, Clippy estricto, build release, smoke CLI, artefacto Linux, diff whitespace y Android ARM64/Bionic cross-check correctos.

## Contratos — etapa sintáctica y de tipos

- **Implementado:** cláusulas `requiere` y `garantiza` al inicio del cuerpo de función; varias cláusulas se interpretan como conjunción.
- **Implementado:** expresiones deben producir `Booleano`; `resultado` está disponible solo en postcondiciones y usa el tipo de retorno inferido/declarado.
- **Implementado:** diagnóstico si una cláusula aparece después de comenzar el cuerpo.
- **Pendiente:** presencia obligatoria en todas las funciones (migración de código heredado), lowering a HIR/MIR, semántica de estado anterior, VCs, prueba de pre/postcondiciones, contraejemplos y fallback dinámico.
- **Garantía actual:** aceptar y tipar una cláusula no significa que el contrato esté probado ni que el compilador garantice su cumplimiento.


## Bloque 1.16 — Reducción simétrica DBM–congruencias

**Implementado y validado en GitHub Actions #465 sobre el SHA exacto `f368b3055e92ec719882acd83e485aa9d2bd27ae`.**

- Reduce DBM y congruencias hasta punto fijo en los estados de entrada/salida de bloques y antes de refinar aristas.
- Una igualdad DBM `x - y = c` transmite la clase de residuos de `y` a `x` y viceversa mediante suma/resta abstracta y CRT.
- Los valores constantes del DBM estrechan congruencias; las congruencias constantes añaden igualdades al DBM.
- Si la intersección de ambos dominios es incompatible, se desactivan ambos refinamientos y se conserva el análisis de intervalos, evitando conclusiones basadas en un producto inconsistente.
- Pruebas nuevas: propagación de paridad a través de una igualdad, detección de producto incompatible y descarte de una rama de paridad que requiere combinar DBM con congruencias.

**Validación #465:** 97 pruebas unitarias, suites de integración, rustfmt, Clippy estricto, build release, smoke CLI, artefacto Linux, diff whitespace y Android ARM64/Bionic cross-check correctos.

**Límites:** la reducción cubre igualdades y constantes; no transforma restricciones DBM no igualitarias en congruencias ni implementa octágonos/poliedros. Los análisis de cada dominio aún se ejecutan por separado y se reducen localmente en el análisis de intervalos.

## Validación de contratos (histórico; supersedido por bloques 1.17–1.22)

- Parser y semántica tipan las cláusulas `requiere`/`garantiza`; HIR preserva referencias y `resultado`.
- Los bloques 1.19–1.22 añaden lowering a contratos MIR, generación de VCs por rutas acíclicas y descarga proposicional conservadora.
- No se exige todavía su presencia en todas las funciones; no hay SMT aritmético general, invariantes de bucle ni prueba completa. Aceptar una cláusula no implica que esté demostrada.


## Bloque 1.17 — Contratos preservados y validados en HIR

**Implementado y validado en GitHub Actions #475 sobre el SHA exacto `84f103518b6373e4eb9c52859412ed62f67e7c0e`.**

- El resolvedor vincula referencias y llamadas de precondiciones/postcondiciones al ámbito de parámetros de la función.
- `resultado` se reconoce como referencia especial al valor de retorno, exclusivamente al resolver y bajar postcondiciones.
- `HirFunction` conserva precondiciones y postcondiciones como expresiones tipadas.
- HIR incorpora `HirExprKind::Result` y valida que las cláusulas sean booleanas, que `resultado` tenga el tipo de retorno y que no aparezca en precondiciones ni en el cuerpo ejecutable.
- La recolección de llamadas para la validación de efectos incluye también las expresiones de contrato.
- Se añaden pruebas de preservación de contratos y rechazo de referencias al resultado fuera de postcondiciones.

**Validación #475:** 357 pruebas unitarias y de integración, rustfmt, Clippy estricto, build release, smoke CLI, artefacto Linux, diff whitespace y Android ARM64/Bionic cross-check correctos.

**Límites:** los contratos aún no se bajan a MIR ni generan condiciones de verificación; no se prueban contra el cuerpo ni se comprueban automáticamente en llamadas. La etapa actual garantiza preservación, resolución y validación estructural/tipológica, no corrección matemática de las postcondiciones.


## Bloque 1.18 — Verificador conservador de contratos y CLI

**Implementado y validado en GitHub Actions #490 sobre el SHA exacto `07c930d715266c49db9e40676bcf798e2c3850fd`.**

- Añade `contracts::verify_contracts` con resultados explícitos `PROVEN`, `REFUTED`, `UNKNOWN` e `INVALID`.
- Verifica postcondiciones de funciones con un único retorno directo mediante sustitución de `resultado`, identidades estructurales y evaluación constante acotada al tipo entero.
- Comprueba precondiciones en llamadas con argumentos concretos; las llamadas condicionadas o con argumentos simbólicos permanecen UNKNOWN cuando no puede demostrarse la obligación.
- Añade `aflyx verify archivo.aflyx`: devuelve código 0 solo si todas las obligaciones están PROVEN, 1 ante REFUTED/INVALID y 2 ante UNKNOWN.
- Añade pruebas de postcondiciones demostradas/refutadas, precondiciones en llamadas y códigos de salida del CLI.

**Validación #490:** 364 pruebas unitarias y de integración, rustfmt, Clippy estricto, build release, smoke CLI, artefacto Linux, diff whitespace y Android ARM64/Bionic cross-check correctos.

**Límites:** no es todavía un generador general de VCs. No prueba cuerpos con ramas, bucles o retornos múltiples; no razona sobre desigualdades simbólicas como `x + 1 > x`; tampoco demuestra satisfacibilidad de precondiciones ni analiza completamente la alcanzabilidad de llamadas. Esas situaciones permanecen UNKNOWN, nunca PROVEN.

## Bloque 1.19 — Lowering de contratos a metadatos tipados de MIR

**Estado: implementado y validado en GitHub Actions #511 sobre el SHA exacto `ee559465f871a51d0cdb4f3c3d68a66d53632b40`.**

- `MirFunction` conserva las cláusulas `requiere` y `garantiza` como metadatos tipados de MIR.
- Las expresiones de contrato se convierten a una representación MIR propia: parámetros por índice de firma, referencia especial `resultado` y llamadas por nombre de función.
- El verificador MIR comprueba que cada cláusula sea Booleano, que los tipos de operandos sean compatibles, que los índices de parámetros y el tipo de `resultado` sean válidos, que las llamadas respeten sus firmas y que los literales enteros respeten el ancho declarado.
- `aflyx check` y `aflyx verify` pasan por el lowering/verificador MIR mediante el análisis compartido del programa.

**Validación #511:** Linux x86_64 pasó rustfmt, Clippy estricto, tests, release build, CLI smoke y diff whitespace; Android ARM64/Bionic cross-check también pasó. Esto no demuestra ejecución nativa dentro de Termux.

**Límites:** las cláusulas son metadatos tipados separados de las instrucciones SSA ejecutables. Todavía no se insertan checks en cada retorno ni se generan VCs por ruta; el verificador de contratos conserva su alcance conservador de retornos directos y argumentos concretos. No hay todavía pruebas generales de cuerpos con ramas/bucles, contraejemplos, certificados ni fallback runtime. Este bloque no implementa backend ni ejecución.

## Bloque 1.20 — Generación de VCs por rutas MIR (experimental)

**Estado: implementado y validado en GitHub Actions #532 sobre el SHA exacto `cfc95cedc439485526f8521d0dc0432e13747dbb`.**

- Nuevo módulo `mir::vc` que recorre el CFG por caminos acíclicos y genera una obligación por cada combinación de retorno alcanzable y postcondición.
- Las fórmulas conservan la condición de camino, las precondiciones y la sustitución de `resultado` por el valor SSA devuelto.
- Las operaciones MIR se representan como términos simbólicos tipados; las llamadas permanecen como términos opacos, sin asumir sus contratos.
- Los ciclos se informan como `LoopRequiresInvariant`; el límite de caminos se informa como incompleto. Ninguno se interpreta como probado.
- Pruebas cubren dos retornos de un diamante CFG, sustitución de `resultado`, propagación de argumentos SSA a parámetros de bloque en un join y rechazo conservador de una ruta con ciclo.
- Run #51711562233 (#520) sobre `1492447256e4985579b99d2fce532de78edfb258`: `cargo fmt --check` falló en tres patrones de formato y Clippy estricto detectó un import no usado. Tests, release build, CLI smoke, diff whitespace y Android ARM64/Bionic cross-check pasaron. Los tres cambios de formato y el import se corrigieron en `e8e73ff8614996eacf787a501202c52a4896e978`; no hay aún CI confirmado para ese SHA.
- Run #51711708862 (#523) detectó que `MirContract` era necesario en los tests aunque no en la biblioteca, además de un ajuste de formato del bloque `use`. El error estaba en la compilación de tests; Android cross-check pasó. Se movió la importación al módulo `tests` y se ajustó el orden/formato en `a0c46e1af207b700d28ccd0bda7dbc0b24fe94a3`. CI de ese SHA pendiente.
- Run #51711843235 (#527) falló solo en el orden rustfmt de dos imports del módulo de tests; Android cross-check pasó. Se reordenaron los imports en `90369566540a15d173eb74d8d452317d47f3ff2b`. Además se añadió un test de propagación SSA por argumentos de bloque en un join; ambos cambios esperan CI del SHA actual.
- Run #51711956308 (#532) PASS completo sobre `cfc95cedc439485526f8521d0dc0432e13747dbb`: rustfmt, Clippy estricto, tests, release build, CLI smoke, diff whitespace y Android ARM64/Bionic cross-check. Este run valida el generador VC y el test de join SSA, pero no añade solver ni integración CLI.

**Límites:** el generador aún no está conectado a `aflyx verify`, no simplifica ni descarga las fórmulas con SMT, no emite contraejemplos y no tiene invariantes de bucle. La generación de fórmulas no es una demostración. La integración solo se considerará validada después de CI sobre el SHA exacto y pruebas end-to-end del CLI.

## Bloque 1.21 — Exposición CLI de VCs MIR (pendiente de CI)

- Se añade `aflyx vc <archivo.aflyx>` para bajar HIR a MIR, generar obligaciones por rutas acíclicas y mostrar las fórmulas con spans, función, bloque de retorno y cláusula.
- La salida usa `VC GENERATED (not proven)` y termina indicando que no se ha demostrado ninguna obligación. Las rutas incompletas producen salida `INCOMPLETE` y código 2.
- Se añaden pruebas CLI para fórmulas generadas y funciones sin postcondiciones.
- Run #51712255116 (#541): rustfmt señaló tres expresiones (src/main.rs y tests/cli_vc.rs); Clippy detectó `items_after_test_module` porque Display estaba después del módulo tests. Tests, release build, CLI smoke, whitespace y Android cross-check pasaron. Se movió Display antes de tests y se aplicó el formato exacto de CI en commits a624b6c31ccb387e1f062c0cfde55a37af57de62, bf6a893b2e292afd802e870b0754d5c128448bff y 3aa01a0efa05dbc27c06200e5c7b818278d7b945. Falta CI del SHA reparado.
- Run #51712418190 (#546): rustfmt detectó únicamente una línea vacía final en src/mir/vc.rs; Clippy, tests, release build, CLI smoke, whitespace y Android cross-check pasaron. Se eliminó la línea sobrante en `d19bbf1c4e7c08c937045df58039ec8b2102c913`; falta CI sobre el SHA reparado.
- Run #51712532173 (#549) PASS completo sobre `20f9e77ddc451aa4d7c82edf1157ec910c6520ae`: rustfmt, Clippy estricto, tests (incluidos los dos tests CLI nuevos), release build, CLI smoke, diff whitespace y Android ARM64/Bionic cross-check.
- Este comando es un generador/inspector, no un verificador: no llama a SMT, no produce modelos ni certificados y no cambia el estado de `aflyx verify`.
- **Estado: implementado y validado en GitHub Actions #549 sobre el SHA exacto `20f9e77ddc451aa4d7c82edf1157ec910c6520ae`.**

## Bloque 1.22 — Descarga proposicional conservadora de VCs (pendiente de CI)

- Se añade una descarga proposicional de VCs MIR: comprueba la insatisfacibilidad de la negación de cada obligación con el solver Tseitin/DPLL existente.
- Las comparaciones aritméticas se tratan como átomos Booleanos independientes. Por ello, solo se acepta una tautología proposicional de la abstracción; no se atribuye razonamiento aritmético al SAT.
- Las llamadas opacas se rechazan para esta descarga porque su pureza/estabilidad no está demostrada. SAT de la negación y agotamiento de presupuesto devuelven `UNKNOWN`, nunca `REFUTED`.
- `aflyx verify` intenta descargar postcondiciones `UNKNOWN` por todas las rutas normales cuando el CFG es acíclico y todas las VCs son tautologías proposicionales. Si falta una ruta, hay ciclo, llamada opaca o fórmula no tautológica, se conserva `UNKNOWN`.
- Se añade una prueba CLI para una postcondición satisfecha en ambas ramas de un condicional.
- Run #51712894504 (#559): rustfmt señaló varios plegados de líneas en `src/mir/vc.rs`; Clippy estricto, tests, release build, CLI smoke, whitespace y Android cross-check pasaron. Se aplicó el formato exacto en `4e2c2d52c6d6980ee002b620d4003f28f12176d7`; CI de ese SHA pendiente.
- Run #51713028696 (#562) PASS completo sobre `3c5a7db292fa41930a33175637392082cf962505`: rustfmt, Clippy estricto, tests, release build, CLI smoke, diff whitespace y Android ARM64/Bionic cross-check. Incluye la descarga proposicional conservadora y la prueba CLI de ambas ramas.
- Run #51713108177 (#564) PASS completo sobre `5c146444d34649d45e06c6b53de48f481756e1ee`; fue una sincronización documental posterior a #562, sin cambios de código.
- Run #51713221707 (#566) PASS completo sobre `5a4785c114804114e18106aba4b7aba7daf2945c`; valida la documentación final del bloque 1.22 y todo el código previo.
- **Estado: implementado y validado en GitHub Actions #562 sobre el SHA exacto `3c5a7db292fa41930a33175637392082cf962505`.**

## Bloque 1.23 — Fundamentos matemáticos y ampliación léxica

- Se añade src/math.rs, exportado como aflyx::math: racionales exactos normalizados con operaciones checked; conjuntos finitos genéricos con unión/intersección/diferencia/pertenencia/subconjunto; divisibilidad entera; congruencia modular; cuantificadores forall/exists sobre dominios finitos.
- Los racionales no pasan a f64: si una operación excede la representación i128/u128, devuelve MathError::Overflow; la división por cero es explícita. Comparación exacta también falla explícitamente si el producto cruzado no cabe.
- Se amplía el lexer con tokens para potencia, desplazamientos, rangos, flecha de match, separador de ruta, operadores bitwise y notación matemática Unicode: cuantificadores, pertenencia, subconjuntos, unión/intersección, conectivos, implicación/equivalencia, desigualdad y operadores de multiplicación/división.
- Se añaden pruebas unitarias de operadores, Unicode, racionales, conjuntos, divisibilidad, congruencia y leyes de cuantificadores finitos.
- Límite importante: estos son fundamentos de biblioteca/lexer. Los nuevos tokens matemáticos todavía no están integrados como expresiones Aflyx en parser, AST, HIR, checker o MIR; los cuantificadores finitos no demuestran propiedades sobre dominios infinitos. No anunciar racionales, teoría de conjuntos ni lógica de primer orden como características disponibles en programas fuente.
- Estado: código añadido en commits 258bc33, 75564de, b3baad7, 357d534, 8ce112f, 577e30d, 0a79494, 4a47ea9, 5f918db, 5911aa4, e5b7a0a y ca4070a. Validado por GitHub Actions #51720949648 sobre el SHA exacto `408ca9ae151a88ade014c7eba933d368190c41e5`.

## Bloque 1.24 — Matemática avanzada, ciencia e IA

- Se amplía la matemática discreta en src/math.rs: GCD/LCM, factorial, coeficientes binomiales, primalidad determinista para u64 y potencias enteras checked; pruebas de overflow y resultados exactos.
- Se añade src/symbolic.rs: AST de expresiones escalares, constantes racionales exactas, simplificación conservadora, derivación simbólica (producto, cociente, potencia, sin/cos/exp/ln/sqrt) y evaluación f64 con errores explícitos de dominio/división por cero/variable ausente.
- Se añade src/units.rs: dimensiones SI de siete magnitudes base, álgebra dimensional checked, unidades de longitud/masa/tiempo/temperatura y derivación de fuerza/presión; suma/resta solo entre dimensiones compatibles.
- Se añade src/science.rs: tipos numéricos de metadatos (enteros, F16/BF16/F32/F64, C64/C128), tipos tensoriales con dimensiones dinámicas, inferencia de broadcasting, batch matmul, convolución NCHW, reducción, reshape, transpose, concatenación y softmax; propaga guardas explícitas cuando las dimensiones son dinámicas; reglas de acumulación low-precision; dual numbers forward-mode y aritmética compleja escalar.
- Se amplía el lexer: enteros hex/bin/oct, separadores validados, decimales/exponentes y diagnóstico de dígitos radix inválidos; floor division // y notación Unicode para sumas, productos, integrales, derivadas parciales, nabla, raíz, infinito, aproximación, equivalencia, proporcionalidad, productos tensoriales, espacios numéricos y divisibilidad.
- Parser y checker añaden potencia entera asociativa a derecha, división de piso, shifts y operadores bitwise. El checker evalúa constantes y reconoce literales radix/separadores.
- Documentación de alcance y roadmap: docs/08_SCIENTIFIC_COMPUTING_AND_AI.md, README, núcleo del lenguaje y criterios de aceptación.
- **Límite:** los módulos científicos son todavía primitivas internas/shape inference; no existe storage tensorial, kernel CPU/GPU, reverse-mode AD, entrenamiento de modelos, integración de Python/PyTorch/CUDA ni CAS completo. Los símbolos de cálculo y teoría de conjuntos aún no están todos integrados a AST/HIR/MIR. No declarar esas capacidades como disponibles en código fuente.
- **Estado:** código y documentación en commits desde d41c6a6 hasta ec7f5a3. Validado por GitHub Actions #51720949648 sobre el SHA exacto `408ca9ae151a88ade014c7eba933d368190c41e5`. El cross-check Android sigue sin demostrar ejecución nativa Termux/Bionic.


## Bloque 1.25 — Álgebra lineal densa inicial

**Estado: implementado y validado en GitHub Actions #51720949648 (SHA `408ca9ae151a88ade014c7eba933d368190c41e5`).**

- Matriz densa F64 con dimensiones comprobadas, acceso seguro y rechazo de valores no finitos.
- Suma, transposición y multiplicación matricial.
- Factorización LU con pivoteo parcial, determinante y solución de sistemas lineales cuadrados.
- QR por Gram–Schmidt modificado, limitado a matrices de rango completo y con tolerancia explícita.
- No equivale todavía a una biblioteca BLAS/LAPACK: faltan Householder, SVD, Cholesky, eigenvalores, matrices dispersas y benchmarks.


## Bloque 1.26 — Estadística y probabilidad básica

**Estado: implementado; pendiente de CI.**

- Acumuladores online Welford/Chan con control de muestras no finitas y overflow del contador.
- Media, varianza poblacional y muestral, desviación estándar, mínimo y máximo.
- Covarianza y correlación de Pearson online para pares de muestras.
- Distribuciones Bernoulli y Normal con PMF, entropía, PDF y CDF aproximada.
- No incluye aún PRNG, muestreo reproducible, inferencia estadística, tests de hipótesis, intervalos de confianza ni distribuciones multivariantes.


## Bloque 1.27 — Primitivas de optimización para IA

**Estado: implementado; pendiente de CI.**

- MSE, binary cross-entropy with logits, softmax y categorical cross-entropy.
- Gradientes analíticos para las pérdidas implementadas.
- Clipping por norma global con cálculo estable mediante `hypot`.
- SGD con momentum y Adam para parámetros F64; validación de dimensiones, hiperparámetros y finitud antes de confirmar cada actualización.
- No hay todavía backpropagation de redes, grafo de cómputo, batching, data loaders, schedulers ni entrenamiento end-to-end.


## Bloque 1.28 — Autodiferenciación reverse-mode escalar

**Estado: implementado; pendiente de CI.**

- Tape de cómputo escalar y nodos con referencias a operandos previos.
- Backward pass acumulando gradientes sobre DAGs con subexpresiones compartidas.
- Operaciones: suma, resta, producto, división, negación, exp, ln, tanh, ReLU y potencia real para bases positivas.
- Handles ligados al tape de origen; errores explícitos de dominio, valores no finitos y handles ajenos.
- No es todavía reverse-mode tensorial ni entrenamiento de redes neuronales end-to-end.


## Auditoría incremental del intérprete MIR — cambios posteriores al run #518036

En la rama se añadieron correcciones de runtime que siguen pendientes de validación:
- Producto Interval32 punto-cero × intervalo no acotado exacto, con decoración combinada y prueba de regresión; la prueba Interval64 contradictoria se normalizó para exigir el resultado exacto.
- Preflight del crecimiento de BigInt/Rational antes de multiplicaciones, potencias y shifts izquierdos; se evita que el límite de bits se compruebe únicamente después de la asignación.
- Nuevo error explícito NumericBitBudgetExceeded, diferenciado de errores de precisión.
- Commits relevantes: cff1ba4, 1732c7d, daaa8ed, d7780ec, bc9bc69.
- Estado: no compilado/no ejecutado/no validado en el HEAD actual. Las pruebas nuevas y las 11 regresiones anteriores deben pasar antes de considerar S1 estable.


## Auditoría S1 — ampliación runtime posterior al último run

Código auditado hasta el SHA 68a3f416857ef0ee721dc4e60ac727d830cc8213; no existe CI para este SHA. No existe un run de CI para este SHA; todos los commits incrementales usan [skip ci] para reservar una única validación final.

Cambios de implementación y pruebas añadidos desde la última auditoría:
- Matriz de coherencia clasificador↔runtime para conversiones entre los 25 dominios numéricos; corrección de conversiones explícitas de enteros, racionales y decimales a complejos.
- Conversiones float/decimal→Rational y float/decimal→Interval se clasifican como checked cuando NaN/Inf puede impedir la conversión; NaN→Interval y no finitos→Rational devuelven errores explícitos.
- Aritmética IEEE finita usa racionales exactos como intermediario para aplicar redondeo dirigido en add/sub/mul/div/rem/floor-div y potencias enteras acotadas. Potencia no entera con redondeo dirigido y redondeo complejo no implementado se rechazan explícitamente, no se ignoran.
- Se añadieron pruebas de redondeo dirigido F16/BF16/F32/F64, overflow/underflow, signed zero y flags de funciones trascendentales; el intérprete registra invalid, division-by-zero, overflow, underflow, inexact y subnormal donde se puede determinar.
- Prueba exhaustiva de las 65.536 combinaciones de suma I8 para checked/wrapping/saturating; pruebas de ejecución fuente→MIR de overflow y flags IEEE.
- Preflight de crecimiento BigInt/Rational y cota decimal de literales más ajustada; Interval32 cero×no acotado exacto.

Límites que impiden cerrar S1: no existe aún sintaxis fuente para seleccionar todos los campos NumericContract; operaciones complejas con redondeo dirigido y potencias flotantes no enteras con redondeo dirigido siguen explícitamente no soportadas; intervalos exp/ln/sin/cos conservan cotas amplias sound; backend Cranelift AOT no está integrado, Cargo.toml/Cargo.lock no incluyen Cranelift, no existen aflyx build/emit-obj ni ejecución ELF nativa. Estos cambios siguen sin compilarse ni ejecutarse en el SHA actual. No declarar S1 validada.


### Auditoría adicional — cuantización exacta (pendiente de validación)

- Quantized::quantize y checked_add/sub/mul/div/requantize ahora operan con Rational exacto derivado de los bits IEEE de las escalas f32; el redondeo y la saturación se calculan sobre el cociente racional, no sobre un f64 intermedio.
- dot_requantize conserva exactamente el producto de escalas y el acumulador i64 antes de la cuantización de salida.
- abs/negate cuantizados usan la representación racional exacta. Se añadió una regresión donde una contribución de escala muy pequeña debe mover un empate de 2.5 a 3; la implementación f64 anterior perdía ese término.
- No validado en CI ni localmente; requiere pruebas de regresión y Clippy sobre el SHA indicado.


### Auditoría cuantizada y presentación numérica

- `NumericValue::quantize_to` ya no convierte a F64 antes de cuantizar: consume `exact_real_rational`, conserva el valor exacto de enteros, racionales y decimales, y devuelve el indicador de saturación.
- `Quantized::quantize`, aritmética, requantización, abs/negate y dot requantize trabajan con racionales exactos; las escalas f32 se reconstruyen desde sus bits IEEE.
- El intérprete incluye una prueba fuente→MIR de suma cuantizada; la regresión directa verifica que un término pequeño no se pierda antes de redondear.
- La conversión numérica a cadena ya cubre complejos, intervalos y cuantizados, además de dominios escalares.
- Estado: código y pruebas añadidos, aún no compilados ni ejecutados en el SHA indicado. El gate de CI permanece pendiente.


### Auditoría de políticas de overflow

- `OverflowMode::Trap` ya no queda silenciosamente ignorado: se aplica a operaciones y conversiones de enteros fijos, cuantizados, IEEE float/complex y Decimal; para BigInt, Rational e intervalos se rechaza como política no aplicable.
- Las conversiones explícitas a Float/Complex/Decimal detectan overflow finito y devuelven `NumericRuntimeError::Overflow` bajo Trap; IEEE infinity/NaN de entrada no se confunde con overflow nuevo.
- Se añadieron pruebas para overflow de operación F64, overflow decimal, conversiones BigInt→F32/Decimal32/C64 y rechazo de Trap en Rational/Interval.
- El trap de overflow en funciones unarias trascendentales y la selección de políticas desde sintaxis Aflyx siguen pendientes.
- Estado: implementado con pruebas nuevas, sin ejecución local/CI en el SHA actual.


### Auditoría de traps de excepciones Decimal

- `NumericContract.trap_fp_exceptions` activa también traps Decimal para inexact y underflow, además de los traps estándar de invalid, division-by-zero y overflow del contexto decimal.
- Se añadió regresión de 1/3 Decimal64 con trap de inexactitud. La política completa de flags por fuente todavía requiere sintaxis de contrato; el runtime API ya aplica el campo.
- Pendiente de ejecución: no hay CI ni build local para el SHA 31901f2.


### Auditoría de matriz de operadores

- `NumericType::supports_binary_operator` define qué operadores admite cada dominio; semantic, lowering HIR y verificadores HIR/MIR usan la misma matriz.
- `%`, `//` y `**` ya no se restringen artificialmente a enteros: se admiten en float, Decimal y Rational según runtime; `**` también en Complex e Interval. Bitwise/shifts siguen limitados a enteros. Cuantizados admiten +, -, *, /, no potencia ni remainder.
- Se añadieron pruebas semánticas para operadores float y rechazo de operadores no soportados, más ejecución fuente→HIR→MIR de `%`, `//` y `**` en Real64, Rational y Decimal64.
- Estado: integrado en los cuatro niveles, pero sin build/CI del SHA 04ca6e8.


### Auditoría de conversiones a intervalos

- Las conversiones desde valores reales finitos fuera del rango de F64 ahora producen envolventes extendidas sound `[MAX, +∞]` o `[-∞, -MAX]`, en vez de un falso punto infinito.
- Añadidas regresiones con BigInt de 1001 dígitos en ambos signos. Se mantiene el redondeo hacia fuera para valores finitos representables y subnormales.
- Estado: código y prueba añadidos; pendientes compilación y ejecución en el SHA actual.


### Auditoría de división exacta y políticas de error

- `DivisionMode::Exact` se aplica ahora a divisiones Decimal y cuantizadas: se rechaza una requantización no exacta con `InexactDivision`; enteros y racionales mantienen su enforcement existente.
- `QuantizationResult` expone `inexact` además de `saturated`; la inexactitud se calcula antes del redondeo mediante el denominador racional exacto, no por comparación F64.
- `NumericContract` rechaza cotas absolutas/relativas sobre intervalos mientras no exista una semántica sound para ellas; evita aceptar una política que el runtime no puede evaluar.
- Los traps FP se admiten también cuando el tipo de resultado se convierte a Float/Complex/Decimal, no solo cuando la acumulación es FP.
- Pruebas nuevas para divisiones exactas Decimal/quantized, flags de cuantización y políticas de error no aplicables. Sin build/CI del SHA 36382f3.


### Cobertura de dominios avanzados y enforcement de políticas

- La prueba fuente→HIR→MIR→runtime cubre ahora multiplicación y potencia compleja, potencia intervalar, operaciones `%`/`//`/`**` en float, Rational y Decimal, y suma cuantizada.
- `trap_fp_exceptions` y `OverflowMode::Trap` se rechazan cuando la combinación acumulación→resultado no permite aplicar esas señales sin ocultarlas; no se acepta una política que el runtime no pueda cumplir.
- Estado: pruebas y validadores añadidos; pendientes compilación, ejecución y CI para el SHA 68a3f41.
