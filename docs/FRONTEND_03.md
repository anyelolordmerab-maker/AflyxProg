# Aflyx Program Frontend 0.3

## Implemented

### Lexical and expression frontend
- Lexer with UTF-8 byte spans and recoverable diagnostics.
- Identifiers, decimal numbers, strings and escape sequences.
- Operators, punctuation, comments and newline tokens.
- Layout processing with Indent and Dedent tokens.
- Space-based indentation; tabs and inconsistent indentation are diagnosed.
- Pratt expression parser with arithmetic, comparison, logical `y`/`o` and unary operators.
- Boolean literals `verdadero` and `falso`.
- Function calls, nested calls, arguments and parenthesized expressions.
- Expression spans adjusted to their absolute source positions.

### Program syntax
- Module declaration syntax.
- Function declarations with typed parameters.
- Optional declared return type.
- Function effect clauses: necesita capabilities and falla possible errors.
- Principal block.
- Indented blocks.
- let and var declarations with expression initializers.
- Typed mutable declarations without an initializer: `var name: Type`.
- Variable assignment.
- retornar with optional expression.
- CLI commands: check and expr.

### Semantic analysis
- Function signatures registered before body analysis.
- Function calls, name resolution and argument-count validation.
- Parameter and variable bindings.
- Duplicate declaration diagnostics.
- Basic type inference and compatibility checks.
- Validation of arithmetic and comparison operands.
- Immutable let and mutable var assignment rules.
- Return validation inside and outside functions.
- Missing-return checks for typed functions.
- Sequential unreachable-statement diagnostics.
- Semantic analysis of unreachable statements without allowing their declarations to affect reachable scope.

## Current limitations

- `si`, `sino si`, `sino`, `mientras`, `romper` and `continuar` are implemented; `para` and `coincidir` are not.
- CFG lowering, predecessors, reachability and dominators are implemented. Name-based and SymbolId-keyed data-flow passes are implemented. Definite-initialization diagnostics cover reads, assignments, branch intersections, loop exits and shadowed locals.
- Branch and loop bodies use isolated scopes, but arbitrary nested lexical blocks and complete scope-resolution rules are not implemented.
- Decimal literals are tokenized but rejected by semantic analysis until decimal types and operations are defined.
- Current semantic types include Entero8/16/32/64/128, Natural (unsigned 128-bit), Cadena/Texto and Booleano; Unknown remains an internal recovery type, not a final language feature.
- Function-to-function capability and failure-effect checking is implemented; explicit grants on principal, intrinsic effects and runtime enforcement remain pending.
- No structs, enums, traits, generics or ownership/borrow checking.
- Module declaration syntax exists, but module loading and import resolution are not implemented.
- No HIR, MIR, code generation or runtime.
- No claim of complete Aflyx language conformance.

This frontend is an evolving implementation slice, not the complete Aflyx v6 specification.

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

- Evaluación conservadora de literales, operadores unarios y binarios.
- Operaciones enteras comprobadas; overflow y división/modulo por cero producen resultado desconocido.
- Selección de flujo de ramas constantes `si`/`sino si`/`sino`.
- Análisis semántico de todas las ramas, incluso las no seleccionadas.
- `mientras falso` no aporta flujo del cuerpo.
- `mientras verdadero` solo puede salir mediante `romper`; los retornos se propagan y los bucles sin salida no caen al final.
- Las llamadas y variables no se consideran constantes.
