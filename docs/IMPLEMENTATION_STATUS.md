# Aflyx implementation status

## Implemented

### Project and compiler core
- Rust library and binary package.
- Offline-compatible dependency baseline with no external crate dependencies currently declared.
- Lexer with UTF-8 byte spans and recoverable diagnostics.
- Identifiers, decimal numeric literals, strings and escape sequences.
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
- let and var declarations.
- Variable assignment.
- retornar statements.
- CLI commands: check and expr.

### Semantic analysis
- Function signature collection before body analysis.
- Basic type representation and inference.
- Name resolution for parameters and local bindings.
- Unknown-name, duplicate-declaration and unknown-type diagnostics.
- Function-call validation, argument count and argument types.
- Arithmetic, comparison and unary operand validation.
- let immutability and var reassignment type checks.
- Return validation, including rejection outside functions.
- Missing-return detection for typed functions.
- Sequential unreachable-statement detection.
- Unreachable code is still analyzed for diagnostics, using an isolated scope so declarations there do not leak into reachable code.

## Verification

The latest test run reported by the project owner:
- compiler_core: 11 passed.
- program_frontend: 10 passed.
- semantic: 27 passed.
- Total: 48 passed, 0 failed.

Re-run `cargo fmt --check` and `cargo test --offline` after changes to verify the current working tree.

## Not implemented

- Conditional statements and branch-sensitive flow analysis.
- Loops, break and continue.
- Nested lexical scopes and complete scope resolution.
- Complete module loading and import resolution.
- Rich type system, generics, structs, enums and traits.
- Ownership, borrowing and lifetime analysis.
- HIR, MIR and control-flow graph.
- Code generation and executable backend.
- Runtime, standard library and package manager.
- UI-IR, UI runtime and platform renderers.
- IDE, debugger and complete developer tooling.
- Formal verification of compiler correctness.

## Safety and guarantees

No memory-safety, formal-verification, sandboxing or generated-program safety guarantee is claimed beyond what has actually been implemented and tested. Rust's memory-safety properties do not by themselves prove the correctness or safety of Aflyx programs or compiler behavior.

## Development principle

Implementation status must reflect executable code and reproducible tests. Planned features must remain explicitly marked as not implemented until code, regression tests and documentation support the claim.

## Bloque 0.4 — Condicionales `si/sino`

**Estado:** implementado y validado localmente.
**Fecha:** 2026-12-24.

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

### Límites pendientes
- `sino si` no está implementado como forma directa.
- No existen todavía bucles ni análisis general de flujo de control.
- No hay todavía CFG ni análisis de flujo de datos entre iteraciones.
- La cobertura de errores sintácticos de condicionales necesita ampliarse.

## Bloque 0.5 — Bucles mientras

**Estado:** implementado; 65 pruebas superadas localmente.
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

Límites:
- No existen todavía `romper` (`break`) ni `continuar` (`continue`).
- No hay análisis de terminación ni detección de bucles infinitos.
- No hay CFG ni análisis de flujo de datos completo.
- No se infiere que una condición constante haga retornar al bucle.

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
