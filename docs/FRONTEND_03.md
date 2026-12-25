# Aflyx Program Frontend 0.3

## Implementado

### Lexer y parser
- Lexer UTF-8 con spans en bytes y diagnósticos recuperables.
- Identificadores, enteros, literales de texto, escapes, operadores, puntuación, comentarios y tokens de layout.
- Literales decimales tokenizados pero rechazados por semántica hasta definir su ADR de representación, precisión y overflow.
- Parser Pratt con precedencia aritmética, comparativa, lógica `y/o`, operadores unarios y llamadas anidadas.
- Profundidad máxima de expresiones: 256; profundidad máxima de bloques: 128. Los excesos producen diagnósticos y recuperación en vez de recursión ilimitada.
- Corpus determinista de 512 fuentes malformadas, más pruebas de profundidad extrema, spans UTF-8 y recuperación.
- Declaraciones de módulo, funciones, parámetros tipados, retorno opcional y efectos `necesita`/`falla`.
- Bloques indentados, `principal`, `let`, `var`, asignación, retorno, condicionales, bucles y control de bucles.

### Semántica y análisis
- Resolución léxica con SymbolId estable, ámbitos de función/principal/ramas/bucles, shadowing y diagnósticos de referencias inválidas.
- Tipos Unidad, Booleano, enteros con signo, Natural sin signo y Texto/Cadena; inferencia de retorno privado por punto fijo.
- Aritmética entera del mismo tipo, concatenación `Texto + Texto`, comparaciones compatibles y validación de rangos de literales.
- Evaluación constante comprobada para enteros, booleanos y texto; la concatenación constante se limita a 1 MiB para mantener el análisis acotado.
- Checker de efectos entre funciones: capacidades requeridas y fallos posibles se propagan por llamadas, argumentos, condiciones, ramas y bucles.
- CFG con validación estructural, reachability y dominadores.
- Dataflow por SymbolId: liveness, reaching definitions e inicialización definida sensible a ramas, bucles y alcance.
- Análisis de intervalos por CFG con refinamiento de condiciones, widening, aristas factibles y diagnósticos de división/módulo por cero demostrables.
- HIR tipada y estructural con verificador independiente de tipos, firmas, identidad/nombres de símbolos, unicidad por ámbito, shadowing anidado, parámetros inmutables, retornos, control de bucles, nombres de efectos y propagación de capacidades/fallos.
- `aflyx check` integra resolución, semántica, efectos, inicialización definida, intervalos, lowering/verificación HIR y CFG.
- CLI con comandos `check` y `expr`, diagnósticos con fragmentos de fuente y dispatch exhaustivo sin ramas inalcanzables.
- El compilador y la CLI prohíben código Rust `unsafe`.

## Límites actuales

- `para` y `coincidir` no están implementados.
- `requiere`/`garantiza` se parsean y tipan como Booleano; `resultado` tiene el tipo de retorno en postcondiciones. Aún no se bajan a MIR, no generan VCs y no se demuestran. No confundirlos con efectos `necesita`/`falla`.
- No hay MIR/SSA, backend C, runtime ni generación de ejecutables Aflyx.
- No hay ownership/borrowing/lifetimes, genéricos, tipos algebraicos, structs, enums ni traits.
- La declaración de módulo existe, pero no hay carga de módulos, imports ni sistema de paquetes ejecutable.
- No hay concurrencia/async, optimizador, UI-IR ni IDE/debugger.
- Los tipos decimales siguen bloqueados hasta aprobar su ADR.
- Android CI valida compilación cruzada ARM64/Bionic; no demuestra ejecución nativa dentro de Termux.
- No se afirma conformidad completa con Aflyx v6.

## Validación de la implementación actual

GitHub Actions #348 validó el código en SHA `d573a595d63ffc01688c6305e18842ad8905df7f`: 294 pruebas, formato, Clippy con warnings como errores, build release, smoke CLI, artefacto Linux, diff whitespace y compilación cruzada Android ARM64/Bionic correctos. Las actualizaciones posteriores de documentación se vuelven a validar en su SHA correspondiente.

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
