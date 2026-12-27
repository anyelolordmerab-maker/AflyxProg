# Aflyx v6 — Plan de ejecución detallado B00–B23

**Propósito:** descomponer el roadmap maestro en trabajo ejecutable, dependencias, entregables y gates verificables.
**Autoridad de estado:** `docs/ROADMAP_MASTER.md` es la única fuente de verdad para estados, orden vigente y evidencia de integración. Este documento define el alcance de ejecución; no mantiene porcentajes ni duplica estados.
**Estado de este documento:** propuesta de planificación para revisión. No declara características implementadas.
**Regla de evidencia:** una idea estudiada no es una decisión; una decisión documentada no es código; código sin integración no es una feature; tests sin validación del SHA exacto no cierran un bloque.

## 1. Reglas de ejecución

1. Trabajar en ramas GitHub y PR; no modificar directamente `main`.
2. Antes de cada bloque, explicar su propósito, alternativas, decisiones, riesgos y relación con el compilador.
3. Auditar el código y los documentos reales de la rama base antes de diseñar cambios.
4. Consultar especificaciones primarias, implementaciones de referencia y defectos conocidos. Registrar fuentes, versión/fecha y límites.
5. Agrupar cambios coherentes; evitar PR diminutas y ejecuciones CI repetidas. Ejecutar preflight completo y solicitar una única validación consolidada por etapa cuando sea viable.
6. Nunca cambiar tests para ocultar un defecto ni rebajar gates para conseguir verde.
7. No cerrar una etapa si quedan requisitos obligatorios sin implementar, integrar o probar.
8. No afirmar compatibilidad Android por una compilación cruzada: el gate Termux/Bionic nativo es independiente.
9. Toda decisión arquitectónica irreversible o con alternativas sustanciales requiere ADR con opciones, consecuencias y plan de migración.
10. Mantener el núcleo pequeño. Ciencia, IA, UI, multimedia y proveedores de aceleración se cargan/enlazan por uso; no deben penalizar un CLI sencillo.

## 2. Evidencia y estados

### 2.1 Clases de evidencia

- **Normativo:** especificación oficial, estándar publicado o ABI documentada.
- **Implementación de referencia:** código fuente de un compilador/runtime relevante; demuestra una estrategia, no su corrección universal.
- **Demostrado:** prueba reproducible, teorema, suite o experimento independiente con método y límites declarados.
- **Reportado:** afirmación, benchmark o resultado publicado por el propio proyecto y aún no reproducido independientemente.
- **Propuesto:** diseño objetivo de Aflyx sin implementación.
- **Experimental:** código conectado o aislado con límites conocidos.

### 2.2 Gate común de cierre

Cada subbloque define sus pruebas específicas y además debe cumplir, cuando aplique:

- especificación semántica y diagnósticos;
- integración completa desde fuente hasta IR/runtime/backend relevante;
- pruebas positivas, negativas, límites, regresiones y entradas adversariales;
- property-based, fuzzing, diferencial o model checking según el riesgo;
- invariantes verificables antes y después de cada transformación;
- benchmark reproducible si se reclama rendimiento;
- validación de todos los targets declarados para la feature;
- revisión de dependencias, licencias, supply chain y superficie insegura;
- CI verde sobre un único SHA final, con comandos y artefactos registrados;
- documentación actualizada y límites restantes explícitos.

Un resultado `UNKNOWN` nunca se interpreta como éxito ni permite retirar una comprobación runtime.

## 3. Dependencias de alto nivel

```text
B00 Gobierno y arquitectura
 ├─ B01 Frontend/gramática ──┐
 ├─ B02 Tipos/semántica ─────┼─ B03 CFG/dataflow ─ B04 HIR/módulos
 │                           └─ B05 MIR/SSA/verificador
 ├─ B15 Ownership/memoria ───────┐
 ├─ B16 Efectos/errores ──────────┼─ B08 Runtime general
 └─ B06 Checker/contratos ────────┘
                  B04 + B05 + B06 + B08
                               │
                 B09 Backend + B10 Toolchain
                               │
                 B11 Stdlib + B12 Paquetes + B13 Calidad
                               │
       ┌───────────────┬───────┴────────┬──────────────┐
       B14 Optimización B17 Concurrencia B18 Ciencia/IA B19 UI/media
                               │
                   B20 IDE/debug/profiling
                               │
                   B21 Targets y portabilidad
                               │
                   B22 Self-hosting → B23 Madurez
```

El grafo es una guía de precedencias, no obliga a terminar cada bloque en orden numérico estricto. Se permiten trabajos paralelos si sus interfaces están especificadas y no crean ramas incompatibles. La secuencia de integración y el estado real los gobierna `ROADMAP_MASTER.md`.

## 4. Fase 0 — Gobierno, investigación y arquitectura (B00)

### B00.1 — Estudio comparativo y requisitos
- **Objetivo:** convertir las referencias en requisitos medibles, no en una lista de características copiadas.
- **Referencias obligatorias:** Rattle, Blood, Rust, Go, Zig, Swift, Kotlin, C, C++, Java, C#, Python, JavaScript/TypeScript, Haskell, OCaml, Julia, Fortran, Ada/SPARK y Erlang/Elixir; añadir referencias específicas por dominio cuando proceda.
- **Entregables:** matriz por dominio; fuentes primarias; versión/fecha; modelo de memoria/tipos/efectos/concurrencia/IR/runtime/tooling; fortalezas; costes; límites conocidos; decisión de adoptar/adaptar/rechazar; ADR para decisiones de alto impacto.
- **Aceptación:** cada decisión crítica tiene al menos dos alternativas reales, evidencia, impacto en B01–B23, coste de implementación y riesgos de interoperabilidad/portabilidad.
- **No aceptar:** ranking global de lenguajes, benchmarks sin metodología o afirmaciones de superioridad general.

### B00.2 — Semántica y arquitectura del compilador
- Definir límites de confianza, semántica observable, modelo de errores, overflow, concurrencia, memoria y ABI.
- Especificar fronteras AST/HIR/THIR (si se justifica)/MIR/LIR/Machine IR y contratos de cada transición.
- Definir invariantes verificables, formatos de serialización/versionado y estabilidad de diagnósticos.
- Aceptación: diagramas y ADR coherentes; ningún backend externo filtra sus tipos internos al modelo semántico Aflyx.

### B00.3 — Gobierno documental y releases
- Mantener una sola fuente de estados; enlazar especificaciones especializadas sin duplicar estados.
- Versionar gramática, especificación, ABI, runtime y formato de paquetes.
- Aceptación: trazabilidad requisito → diseño → código → test → CI/SHA → release.

## 5. Fase 1 — Lenguaje y frontend profesional (B01–B05)

### B01 — Lexer, parser, AST, diagnósticos y gramática

**Dependencias:** B00.2. **Consumidores:** B02, B04, B10, B20.

#### B01.1 — Investigación, alcance y diseño normativo
- Comparar gramáticas explícitas, layout/indentación, precedencia, asociatividad, expresiones, declaraciones, módulos, macros/comptime y recuperación.
- Estudiar Unicode UAX #31, UAX #29, UAX #15 y UTS #39: identificadores, normalización, graphemes, columnas, scripts mezclados y confusables.
- Definir la gramática completa versionada, palabras reservadas, compatibilidad futura, sintaxis de contratos/efectos y política de errores.
- Evaluar sintaxis española actual frente a alternativas; preservar compatibilidad deliberadamente, no por accidente.
- **Entregables:** EBNF/PEG normativa, tabla de tokens, tabla de precedencia, ADR de sintaxis y corpus de ejemplos válidos/invalidos.
- **Aceptación:** toda construcción del lenguaje tiene producción gramatical, semántica asociada y decisión explícita de soporte.

#### B01.2 — Modelo de fuente y Unicode
- Source files, FileId, spans en bytes, traducción a scalar/UTF-16, CRLF, EOF y archivos múltiples.
- Identificadores Unicode según política versionada; normalización y detección de confusables/mixed-script.
- Columnas visuales, grapheme clusters, tabulaciones y diagnósticos sin panic.
- **Aceptación:** pruebas de Unicode adversarial, offsets en límites UTF-8, CRLF/LF, archivos vacíos y fuentes corruptas.

#### B01.3 — Lexer completo y acotado
- Identificadores, números, cadenas/raw strings, bytes, comentarios, escapes, operadores y literales.
- Límites configurables de tokens, bytes por token, nesting y diagnósticos.
- Recuperación tras tokens inválidos sin pérdida de sincronización.
- **Aceptación:** golden tests, fuzzing prolongado, invariantes de progreso y memoria acotada.

#### B01.4 — Parser y AST completos
- Expresiones, patrones, declaraciones, tipos, funciones, módulos, bloques, control, atributos y contratos.
- Precedencia/asociatividad formal; parser recuperable con múltiples errores.
- AST versionado, spans completos y ausencia de aceptación silenciosa de sintaxis no soportada.
- **Aceptación:** corpus positivo/negativo, tests de ambigüedad y ninguna entrada de usuario provoca panic o loop infinito.

#### B01.5 — Diagnósticos profesionales
- Códigos estables, severidad, etiquetas primarias/secundarias, notas, ayuda y fix-its con aplicabilidad.
- Orden/deduplicación deterministas, rendering terminal/JSON y localización de fuentes.
- **Aceptación:** snapshots estables, tests de etiquetas/fix-its y API lista para LSP.

#### B01.6 — Formatter y estilo
- Formatter canónico, comentarios/doc comments, preservación de regiones cuando se requiera.
- Idempotencia parse→format→parse y format(format(x)) = format(x).
- **Aceptación:** corpus completo, estabilidad de diffs y no pérdida de comentarios/semántica.

#### B01.7 — Corpus de conformidad y hardening
- Corpus de referencia, parser differential, fuzzing, minimización de casos y regresiones.
- **Aceptación:** seeds y crashes históricos cubiertos; presupuestos de tiempo/memoria documentados.

#### B01.8 — Cierre B01
- Requiere B01.1–B01.7 integrados, documentación normativa y CI consolidada en el SHA final.
- No se cierra B01 por tener lexer/parser funcionales solo para un subconjunto.

### B02 — Tipos, resolución y semántica estática

**Dependencias:** B01. **Consumidores:** B03–B08, B14–B19.

- **B02.1 Símbolos y scopes:** SymbolId estable, shadowing, namespaces, imports, visibilidad, resolución determinista.
- **B02.2 Tipos canónicos:** interning, identidad nominal/estructural, primitivas, tuplas, arrays, slices, structs, enums y funciones.
- **B02.3 Inferencia:** variables de tipo, unificación, occurs check, generalización/instanciación y límites de inferencia.
- **B02.4 Genéricos y restricciones:** traits/protocolos, bounds, coherencia, orphan rules (si aplica), especialización controlada.
- **B02.5 Coerciones y conversiones:** matriz explícita, numeric literals, never/bottom, subtyping/refinements si se aprueban.
- **B02.6 Pattern matching:** exhaustividad, unreachable patterns, bindings y lowering definido.
- **B02.7 Errores de tipos:** ErrorType separado de InferVar/Unknown; recuperación sin cascadas ni aceptación accidental.
- **Aceptación:** soundness del type checker respecto a la semántica definida, tests compile-pass/fail, inferencia determinista, límites de complejidad y ausencia de tipos desconocidos en THIR/MIR validada.

### B03 — CFG y análisis de flujo
- Construcción de CFG desde AST/HIR con terminadores explícitos y aristas correctas.
- Dominadores/postdominadores, alcanzabilidad, loops, liveness, reaching definitions e inicialización definida.
- Análisis sensible a identidad de símbolo, scopes, shadowing, ramas y salidas tempranas.
- Futuros análisis: alias, escape, nullability/refinement, invariantes de bucle y coste.
- **Aceptación:** comparación contra intérprete/oráculo en corpus, tests de CFG adversarial y convergencia demostrada de análisis iterativos.

### B04 — HIR, módulos y lowering semántico
- HIR tipada, nodos estables, tipos canónicos, spans y procedencia.
- Desugaring explícito y documentado; imports, módulos, interfaces y resolución reproducible.
- THIR solo si una frontera tipada normalizada reduce complejidad verificable (patterns, coerciones, closures, async).
- **Aceptación:** ningún nodo inválido/Unknown cruza la frontera; lowering conserva tipos, efectos, contratos y diagnósticos.

### B05 — MIR/SSA y verificador
- MIR con CFG, bloques, terminadores, block parameters/SSA, tipos, memoria, efectos, traps y spans.
- Place/projection, move paths, préstamos, drops/storage, calls, unwind/error paths y atomics cuando ownership/runtime lo exijan.
- Verificador independiente y fail-closed; invariantes estructurales y semánticos.
- Intérprete de referencia para subconjunto definido.
- **Aceptación:** verifier adversarial, pruebas negativas de IR malformada y equivalencia del intérprete con la semántica de referencia.

## 6. Fase 2 — Verificación, memoria y runtime (B06–B08, B15–B16)

### B06 — Checker matemático y contratos
- **B06.1 Contratos:** requires/ensures/invariants con contexto formal de parámetros/resultado y reglas de efectos.
- **B06.2 VCs:** generación por función/bloque, condiciones de llamadas, overflow, índices, divisiones y refinamientos.
- **B06.3 Análisis abstracto:** constantes, intervalos, congruencias, DBM, nullability, bit-vectors y dominios combinados con soundness declarada.
- **B06.4 Solvers:** SAT/SMT por interfaz; teorías soportadas, presupuestos, timeouts y procedencia de resultados.
- **B06.5 Pruebas y certificados:** kernel pequeño de verificación, certificados independientes y contraejemplos reproducibles.
- **B06.6 Terminación e invariantes:** invariantes de bucle y terminación solo donde el motor pueda justificarlo.
- **Aceptación:** cada resultado clasificado PROVEN/REFUTED/UNKNOWN/ERROR; ningún timeout se presenta como prueba.

### B15 — Ownership, borrowing y seguridad de memoria
- Modelo de valores: move/copy/clone y destrucción determinista.
- Borrowing compartido/exclusivo, loans, regiones inferidas, escape analysis y reborrow.
- Reglas de aliasing, interior mutability, pinning si async lo requiere y FFI.
- Recursos/RAII y garantías frente a use-after-free, double-free, dangling references y data races seguras.
- Unsafe/FFI confinados a fronteras explícitas, pequeñas, auditables y con contratos.
- **Aceptación:** pruebas compile-fail exhaustivas, model checking de casos críticos, Miri-like interpreter/validator si procede y auditoría de todas las fronteras inseguras.

### B16 — Efectos, capacidades y errores
- Firmas con capacidades `necesita`, errores `falla`, efectos observables y mutación.
- Servicios inyectables/sustituibles (filesystem, clock, random, network, process, GPU) sin permisos globales implícitos.
- Errores algebraicos y propagación explícita; panics/traps diferenciados.
- Efectos en closures, genéricos, async y FFI; subtipado/row-polymorphism solo tras ADR.
- **Aceptación:** checker impide llamadas no autorizadas por el contexto; pruebas usan proveedores falsos deterministas; errores no se pierden en boundaries.

### B08 — Runtime general y memoria
- Allocators, arenas, stack/heap, destrucción, recursos, strings, colecciones y handles.
- ABI interna versionada, startup/shutdown, panic/error policy, argv/env y streams.
- Runtime mínimo independiente de glibc; adaptación por plataforma detrás de interfaces.
- GC no es modelo universal ni requisito predeterminado; si se ofrece, será subsistema aislado con tipos/ABI y coste explícitos.
- **Aceptación:** pruebas de leaks/recursos, stress, fault injection, ABI y ejecución real en Linux y Android/Bionic.

## 7. Fase 3 — Código nativo, CLI, calidad y ecosistema base (B09–B13)

### B09 — Backend nativo Aflyx
- Separar LIR neutral, Machine IR legalizable y encoder por target.
- ABI AArch64/Linux/Android y x86-64 System V: clases de argumentos, FP/SIMD, agregados, retornos, stack alignment, variadics/FFI según alcance.
- Register allocation con liveness CFG, splitting/eviction, spills/reloads y restricciones.
- Selección/legalización, scheduling si aporta, frames, relocations, ELF/COFF/Mach-O y debug/unwind info.
- Linker externo mediante interfaz toolchain; no acoplar semántica a C/Cranelift/LLVM.
- Cranelift temporal y diferencial; backend propio final en Rust.
- **Aceptación:** programas no triviales con calls/branches/data/relocations, tests ABI, differential testing, disassembly/object validation y ejecución nativa; Bionic real como gate independiente.

### B10 — CLI y toolchain
- `new/check/build/run/test/fmt/verify/emit/explain`, configuración por target y perfiles reproducibles.
- Códigos de salida, argv/env, stdin/out/err, señales y diagnósticos estables.
- Build graph, caché incremental y comandos offline.
- **Aceptación:** instalación limpia, proyectos reproducibles y smoke tests end-to-end en cada target soportado.

### B11 — Biblioteca estándar
- Core/prelude, texto/Unicode, bytes, colecciones, filesystem, procesos, tiempo, random, sync, networking, formatos, test API.
- APIs por módulos y capacidades; implementaciones por target sin contaminar núcleo.
- **Aceptación:** documentación, tests, semver/compatibilidad y programas reales compilados solo con APIs públicas.

### B12 — Módulos, paquetes y dependencias
- Manifest, lockfile, resolución semántica, registries, caché, vendoring y offline.
- Integridad criptográfica, firmas/procedencia y políticas de licencias.
- Build reproducible, feature flags y targets.
- **Aceptación:** resolución idéntica en entornos limpios y supply-chain auditable.

### B13 — Calidad y validación continua
- Unit/integration/compile-fail/golden/property/fuzz/differential/model tests.
- Corpus compartido de bugs; reducción automática y regresiones.
- Benchmarks separados: compile-time, runtime, memoria, tamaño y consumo.
- **Aceptación:** gates obligatorios en SHA único, matrices de targets pertinentes y publicación de metodología/artefactos.

## 8. Fase 4 — Optimización y concurrencia (B14, B17)

### B14 — Optimizador
- O0 como baseline semántico; O1 local; O2 global; O3 loops/inlining/vectorización; Os/Oz tamaño; PGO opcional.
- Pases con precondiciones/postcondiciones, análisis requeridos e invalidación correcta.
- No mover/eliminar traps, I/O, sync, drops ni efectos sin prueba.
- Verificación después de cada pase y differential testing contra O0/intérprete.
- **Aceptación:** cada pase tiene pruebas de preservación y benchmarks reproducibles por target.

### B17 — Concurrencia, async y distribución
- Tareas estructuradas, scopes, join, cancelación, deadlines y propagación de fallos.
- Modelo de memoria formal; atomics, mutexes, channels y actores.
- Supervisión y aislamiento inspirados en OTP donde sea útil; no reinicio automático de estado arbitrario.
- Async interoperable con UI/network/runtime; backpressure y shutdown.
- **Aceptación:** stress, race detection/model checking, cancelación, deadlocks, fairness documentada y ejecución Android/Linux.

## 9. Fase 5 — Ciencia, IA, UI y multimedia (B18–B19)

### B18 — Matemática, ciencia e IA
- **B18.1 Tipos numéricos:** enteros fijos/arbitrarios, racionales, decimales, IEEE, complejos, intervalos, duales, simbólicos y cuantizados.
- **B18.2 Dimensiones/unidades:** álgebra dimensional, unidades afines, conversiones y constantes versionadas.
- **B18.3 Matemática discreta/álgebra:** lógica, teoría de números, combinatoria, grafos, álgebra lineal y simbólica.
- **B18.4 Cálculo/análisis:** derivadas, integrales, ODE/PDE, Fourier/Laplace, diferenciabilidad y tolerancias.
- **B18.5 Numérico/física:** estabilidad, condicionamiento, error certificado, simulación y modelos con hipótesis/dominio de validez.
- **B18.6 Estadística/optimización:** probabilidad, inferencia, Monte Carlo y optimización.
- **B18.7 Tensores/AD:** shape/dtype/layout/strides/device, JVP/VJP, forward/reverse, aliasing y memoria.
- **B18.8 IA/entrenamiento:** datasets, batching, pérdidas, optimizadores, métricas, validación, reproducibilidad y checkpoints.
- **B18.9 Aceleración:** CPU/SIMD primero; GPU mediante proveedores opcionales (CUDA/ROCm/Metal/Vulkan/WebGPU) con fallback CPU.
- **Aceptación:** integración desde código Aflyx hasta runtime/kernel, tests numéricos de referencia, análisis de estabilidad/error, benchmarks y hardware/targets reales. No basta con tipos declarativos o shape inference.

### B19 — UI/UX, gráficos y multimedia
- UI-IR independiente del renderer; estado/eventos, layout, estilos/temas, navegación y accesibilidad.
- TUI como target inicial útil; renderers nativos/web separados.
- 2D/3D, imagen, audio, vídeo, shaders y pipeline de recursos como módulos.
- Integración con concurrencia/cancelación y modelo de capacidades.
- **Aceptación:** aplicaciones reales, test de interacción, accesibilidad, determinismo razonable y validación por plataforma.

## 10. Fase 6 — Herramientas, portabilidad y madurez (B20–B23)

### B20 — IDE, LSP, debugger y profiler
- LSP con diagnósticos, navegación, completion, hover, rename/refactor y semantic tokens.
- Debug info, breakpoints, stack traces, variables y source maps.
- Profiler CPU/memoria/async y explicación de optimizaciones.
- TUI `aide` como interfaz integrada; editor externo sigue soportado.
- **Aceptación:** flujos de desarrollo completos en repos grandes, estabilidad de protocolo y tests automatizados.

### B21 — Targets y portabilidad
- Prioridad: Linux x86-64 y Android ARM64/Bionic nativo.
- Después: Linux ARM64, Windows x86-64/ARM64, macOS x86-64/ARM64, WebAssembly; iOS/embedded tras toolchain y runtime específicos.
- Cada target define ABI, linker, runtime, sysroot, libc/API baseline, features y limitaciones.
- No asumir glibc, POSIX, pthreads, shell, filesystem o GPU universales.
- **Aceptación:** build/link/run real, suite de conformidad, FFI y pruebas de distribución por target. Cross-compilation se registra por separado.

### B22 — Self-hosting y bootstrap
- Compilador donante Rust genera compiler Aflyx 0; compiler 0 recompila compiler 1; comparar y explicar diferencias.
- Bootstrap reproducible por etapas, trust base documentada y tests de equivalencia.
- No confundir igualdad binaria con demostración de corrección.
- **Aceptación:** bootstrap limpio, reproducible y soportado en targets declarados.

### B23 — Ecosistema y madurez
- Versionado semántico, compatibilidad, releases, docs, registry, firmas, CVE/security response y governance.
- Auditorías de runtime/FFI/crypto/deps; política de deprecación y soporte.
- Ejemplos y paquetes reales; documentación de migración.
- **Aceptación:** release estable con matriz de soporte, proceso de seguridad y ecosistema mantenible.

## 11. Matriz de referencias por decisiones

| Área | Referencias principales | Preguntas que Aflyx debe resolver |
|---|---|---|
| Verificación y MIR | Rattle, Ada/SPARK, CompCert, Rust MIR | ¿Qué semántica se formaliza? ¿Qué queda en la base de confianza? ¿Cómo se validan lowering y backend? |
| Efectos y servicios | Blood, Koka, Effekt, OCaml | ¿Efectos algebraicos, capabilities o ambos? ¿Cómo se inyectan servicios y se testean? |
| Memoria | Rust, Zig, Swift ARC, C++ | ¿Move/copy/borrow, regiones, ciclos y FFI? ¿Cómo se mantiene ergonomía sin GC obligatorio? |
| Tipos | Haskell, OCaml, Rust, Swift, Kotlin, TypeScript | ¿Nominal/structural? ¿Traits/protocols? ¿Inferencia y coherencia? |
| Concurrencia | Blood, Go, Swift, Erlang/Elixir | ¿Structured concurrency, actors, supervisors, modelo de memoria y cancelación? |
| Sistemas/backend | C, C++, Rust, Zig, LLVM, Cranelift | ¿ABI, codegen propio, SIMD, relocations, linking y portabilidad? |
| Ciencia | Julia, Fortran, Python/NumPy, MATLAB | ¿Especialización, arrays, BLAS/LAPACK, precisión y reproducibilidad? |
| IA/GPU | Python/PyTorch, JAX, Julia, CUDA, MLIR | ¿AD, tensor IR, dispatch, device memory y ecosistema interoperable? |
| Web | JavaScript/TypeScript, WebAssembly, Rust, Go | ¿Interop JS, WASM ABI, GC refs, async y tooling? |
| UI | SwiftUI, Kotlin Compose, Flutter, web standards | ¿UI-IR, renderer, accesibilidad, estado y targets? |
| Distribución | Go modules, Cargo, SwiftPM, npm, Maven | ¿Lockfile, registry, offline, firmas, licencias y reproducibilidad? |
| Robustez | Ada/SPARK, Erlang/OTP, Rust | ¿Qué propiedades se garantizan estáticamente y cuáles por runtime/supervisión? |

## 12. Secuencia inicial de trabajo

1. Auditar el estado real de PR, ramas, documentación y CI; no inferir integración por el estado closed.
2. Consolidar B00.1: referencias primarias y matriz comparativa con decisiones propuestas.
3. Actualizar especificación maestra y ADRs, sin marcar como implementado ningún objetivo.
4. Cerrar el diseño B01.1 y obtener aprobación de decisiones de sintaxis/Unicode/diagnósticos.
5. Implementar B01 como bloque integrado, conservando las capacidades validadas que existan.
6. Implementar B02 con tipos canónicos, unificación e inferencia; integrar con HIR y tests compile-fail.
7. Completar B03–B05 para que el flujo de programa fuente tenga IR tipada verificable.
8. Integrar B06/B15/B16/B08 sobre una semántica coherente de contratos, memoria y efectos.
9. Completar B09/B10 para compilar y ejecutar programas reales en Linux y Android/Bionic.
10. Consolidar B11–B13; después optimización, concurrencia, ciencia/IA, UI y tooling.
11. Avanzar a targets adicionales y self-hosting solo con gates previos estables.

El orden puede ajustarse por evidencia técnica, pero cualquier cambio de dependencia o prioridad debe documentarse en ADR y reflejarse en `ROADMAP_MASTER.md`.

## 13. No objetivos y prohibiciones

- No implementar un lenguaje entero dentro del lexer/parser.
- No introducir palabras reservadas para cada biblioteca o disciplina.
- No acoplar el lenguaje a LLVM, Cranelift, C, glibc o un único sistema operativo.
- No adoptar GC como requisito universal.
- No declarar un backend completo por emitir unos pocos objetos leaf.
- No declarar formal verification end-to-end si frontend, runtime, ABI o hardware quedan fuera de la prueba.
- No llamar IA a un conjunto de tipos tensoriales sin runtime, kernels y flujo de entrenamiento/inferencia.
- No llamar multiplataforma a una compilación cruzada sin ejecución real.
- No cerrar bloques por documentación, scaffolding, benchmarks aislados o tests triviales.

## 14. Trazabilidad

Cada PR de bloque debe enlazar:
- requisitos y secciones de este plan;
- ADR aplicables;
- especificaciones primarias estudiadas;
- archivos/capas modificados;
- tests nuevos y antiguos ejecutados;
- comandos de preflight;
- SHA exacto y resultados CI;
- limitaciones conocidas y trabajo que permanece abierto.

El roadmap maestro mantiene el estado vigente; este plan aporta el desglose de trabajo y sus criterios técnicos.


## B01.1 — cierre de diseño normativo (2026-12-27)

**Estado:** CERRADO como especificación y decisiones de lenguaje. Documento normativo: [docs/20_B01_1_LANGUAGE_DESIGN.md](20_B01_1_LANGUAGE_DESIGN.md).

El subbloque fija:
- vocabulario español y bloques híbridos de llaves/indentación con AST común;
- perfil Unicode XID, NFC y seguridad UTS #39 versionada;
- codificación, spans, comentarios, whitespace y catálogo de tokens;
- literales numéricos, texto y bytes;
- gramática de referencia, precedencia y asociatividad;
- contrato de AST, recuperación, límites y diagnósticos;
- evolución por edición y matriz de trazabilidad.

B01.1 no entrega lexer/parser/AST completos. B01.2–B01.8 deben implementar y validar los requisitos; el bloque B01 sigue PARCIAL.
