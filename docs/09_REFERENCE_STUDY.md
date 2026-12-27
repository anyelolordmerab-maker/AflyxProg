# Estudio de fuentes técnicas y ejemplos de lenguajes

> **Decisión de dirección (2026-12-27):** las dos referencias históricas que antes aparecían como inspiración de contratos y efectos quedan excluidas permanentemente del diseño, la implementación, la comparación y los criterios de aceptación de Aflyx. Las menciones antiguas que permanezcan en el historial de este documento son archivo histórico, no recomendaciones vigentes. Las decisiones futuras se fundamentarán en especificaciones públicas y proyectos maduros, especialmente Rust, Swift, Go, Zig, LLVM/MLIR, SPARK y CompCert, según el subsistema y sin atribuirles equivalencia automática.

**Alcance:** investigación documental para Aflyx v6. Esta matriz separa referencias primarias, ideas adoptables y límites. No convierte ejemplos ajenos en sintaxis normativa de Aflyx ni afirma que las capacidades estén implementadas.

## Reglas para usar las referencias

1. La semántica de Aflyx se define en su especificación maestra y ADR; una referencia externa informa el diseño, no lo sustituye.
2. Adoptar patrones pequeños y comprobables, no copiar compiladores ni asumir que dos lenguajes tienen la misma semántica.
3. Los ejemplos siguientes son esquemas adaptados para explicar una idea. No se presentan como código Aflyx válido.
4. Una prueba estática solo puede eliminar un check dinámico cuando la aproximación es sound y la evidencia es suficiente. `UNKNOWN` nunca equivale a `PROVEN`.
5. La compilación cruzada Android no demuestra ejecución nativa Termux/Bionic. El target debe probarse dentro del entorno real.

## Fuentes por bloque del roadmap

| Bloque | Elementos que se deben diseñar | Fuentes estudiadas y uso |
|---|---|---|
| 1. Frontend | Gramática, lexer/parser, spans, recuperación, diagnósticos | [Go specification](https://go.dev/ref/spec) aporta una gramática EBNF explícita; [Python Tutorial](https://docs.python.org/3.12/tutorial/) sirve de referencia de legibilidad y scripting; [Zig language reference](https://ziglang.org/documentation/) destaca sintaxis pequeña y control visible. Adoptar gramática versionada, spans en bytes y recuperación; no copiar la sintaxis de esos lenguajes. |
| 2. Semántica y tipos | Resolución, scopes, tipos, conversiones, enums, pattern matching | [Rust Reference](https://doc.rust-lang.org/reference/), [Kotlin type system](https://kotlinlang.org/spec/type-system.html), [Haskell 2010 Report](https://haskell.foundation/haskell-2010-revised-report/introduction.html) y [OCaml variants/pattern matching](https://ocaml.org/docs/basic-data-types). Ejemplos: nulabilidad explícita de Kotlin (`String?`), tipos algebraicos y clases de tipos de Haskell, y `match` exhaustivo de OCaml. Aflyx debe mantener conversiones peligrosas explícitas y no tratar `Unknown` como comodín. |
| 3. CFG y dataflow | CFG, dominadores, liveness, reaching definitions, inicialización | [LLVM Language Reference](https://www.llvm.org/docs/LangRef.html) define una IR basada en SSA; [Rust compiler guide: borrow check](https://rustc-dev-guide.rust-lang.org/borrow_check.html) explica análisis de datos y regiones sobre MIR/CFG; [Cousot & Cousot](https://www.di.ens.fr/~cousot/COUSOTpapers/POPL77.shtml) fundamentan la interpretación abstracta y la aproximación de puntos fijos. |
| 4. HIR y módulos | IR independiente, resolución modular, visibilidad, importaciones | [Go Modules Reference](https://go.dev/ref/mod), [Swift Package Manager](https://www.swift.org/documentation/package-manager/) y [OCaml Modules](https://ocaml.org/docs/modules) muestran separación entre paquete, módulo, target y namespace. Mantener HIR independiente del backend y resolver dependencias con versiones reproducibles. |
| 5. MIR, SSA y verificador | Tipos explícitos, bloques, terminadores, valores SSA, dominancia y verificación | [LLVM Language Reference](https://www.llvm.org/docs/LangRef.html) documenta SSA; [Rattle README](https://github.com/anthropics/rattle/blob/main/rattle/README.md) explica contratos y obligaciones sobre MIR; [Rust MIR borrow-check guide](https://rustc-dev-guide.rust-lang.org/borrow_check.html) muestra por qué la MIR facilita análisis posteriores. Aflyx usa su propia MIR; no es LLVM IR ni la MIR de Rust. |
| 6. Checker y matemáticas | Intervalos, congruencias, DBM, SAT/SMT, contratos, VCs, certificados | [Cousot & Cousot](https://www.di.ens.fr/~cousot/COUSOTpapers/POPL77.shtml) para análisis abstracto; [Difference Bound Matrices AFP](https://isa-afp.org/browser_info/current/AFP/Difference_Bound_Matrices/document.pdf) para DBM; [SMT-LIB 2.7](https://smt-lib.org/language.shtml) para teorías y formato; [Programming Z3](https://z3prover.github.io/papers/programmingz3) y [Z3 difference logic](https://microsoft.github.io/z3guide/docs/optimization/advancedtopics/) para solvers; [Rattle/AnTT](https://github.com/anthropics/rattle) y [SPARK proof manual](https://docs.adacore.com/sparkdocs-docs/Proof_Manual.htm) para contratos y pruebas. |
| 7. Ownership, borrowing, efectos | Moves, préstamos, lifetimes, aliasing, capacidades y errores | [Rust Book: references and borrowing](https://doc.rust-lang.org/book/ch04-02-references-and-borrowing.html) y [rustc borrow checker](https://rustc-dev-guide.rust-lang.org/borrow_check.html); [Blood language guide](https://github.com/anomalyco/blood/blob/dev/docs/guide/language.md) para `needs`/`fails`, value semantics y ownership; [Go memory model](https://go.dev/ref/mem) para sincronización y data races. Los efectos actuales de Aflyx son declarativos, no permisos del SO ni enforcement runtime. |
| 8. Backend C y runtime | Lowering MIR→C, ABI, overflow, memoria, errores y FFI | [CompCert](https://compcert.org/doc/) aporta un caso de backend C con semántica y pruebas de preservación; [Android NDK ABIs](https://developer.android.com/ndk/guides/abis) define ABI compatibles; [POSIX pthread_create](https://fog.misty.com/perry/osp/susv4-2018/functions/pthread_create.html) y [pthread_join](https://mirror.doc.mel.vin/posix/functions/pthread_join.html) son referencias para el runtime de hilos, si se elige pthreads. El backend Aflyx debe evitar UB de C y propagar códigos de salida/errores. |
| 9. Optimizador | Pases MIR, análisis, preservación semántica, O0/O1/O2/O3/Os/Oz | [LLVM New Pass Manager](https://llvm.org/docs/WritingAnLLVMNewPMPass.html) explica organización de análisis y transformaciones; [CompCert](https://compcert.org/doc/) ofrece un estándar de rigor para preservación semántica. Cada pase Aflyx debe tener pre/postcondiciones, pruebas diferenciales y benchmarks. |
| 10. Biblioteca, módulos y paquetes | API estándar, dependencias, versionado, tests y reproducibilidad | [Go Modules](https://go.dev/ref/mod), [Swift Package Manager](https://www.swift.org/documentation/package-manager/) y [Python Tutorial](https://docs.python.org/3.12/tutorial/) orientan organización, importaciones y ergonomía. El gestor Aflyx debe soportar lockfile, resolución offline y procedencia verificable. |
| 11. Concurrencia y async | Tareas estructuradas, cancelación, join, errores, canales y memoria | [Swift Concurrency](https://docs.swift.org/swift-book/LanguageGuide/Concurrency.html) y [TaskGroup](https://developer.apple.com/documentation/swift/taskgroup) explican aislamiento y grupos de tareas; [Go memory model](https://go.dev/ref/mem) especifica sincronización; [Blood](https://github.com/anomalyco/blood) aporta tareas limitadas por scope. Definir primero modelo de memoria y ownership; no prometer data-race freedom por usar async. |
| 12. UI-IR, gráficos e IDE | UI declarativa, eventos, accesibilidad, TUI/web/native y multimedia | [WAI-ARIA 1.2](https://www.w3.org/TR/wai-aria/) define roles/estados/propiedades; [ARIA APG](https://www.w3.org/WAI/ARIA/apg/) ofrece patrones de teclado y widgets. La IR debe ser independiente del renderer; accesibilidad no se resuelve solo añadiendo atributos. |
| 13. Targets | Linux, Android ARM64/Bionic, Windows y portabilidad | [Android NDK ABI guide](https://developer.android.com/ndk/guides/abis) define `arm64-v8a`; [CompCert](https://compcert.org/doc/) sirve como referencia de backend multiplaforma. CI cross-check y ejecución real son gates separados; Termux nativo requiere pruebas dentro de Termux, sin proot/glibc sustituto. Windows 10 offline y Windows 7 experimental mantienen criterios separados. |
| 14. Auto-hospedaje | Bootstrap, compilador donante, reproducibilidad y confianza | [Rattle bootstrap](https://github.com/anthropics/rattle/blob/main/rattle/README.md) describe bootstrap por etapas y explicita la base de confianza. Aflyx debe compilar una primera versión con el compilador Rust donante, recompilar con Aflyx y comparar artefactos; igualdad binaria es un gate de reproducibilidad, no una prueba automática de corrección semántica. |

## Actualización de investigación — 25-12-2026

### Rattle (Anthropic)

La documentación pública vigente califica Rattle como research preview, no mantenida y no abierta a contribuciones. El repositorio advierte que no ha sido auditado para despliegue o verificación de código no confiable. Su lenguaje/stdlib siguen incompletos y el target publicado es x86-64 Linux.

Su novedad central es la cadena de confianza: semántica formal de MIR; contratos convertidos a proof obligations sobre MIR; AnTT verifica pruebas; backend(s) con teoremas de preservación hasta el ejecutable bajo un modelo formal de x86/Linux. La fuente→MIR permanece confiada, y el modelo de hardware/OS también tiene hipótesis de correspondencia con el mundo real. El bootstrap usa AnTT para crear un compilador inicial, luego el compilador se auto-reconstruye y compara builds O3 byte a byte.

**Lección Aflyx:** especificar formalmente MIR; definir un intérprete de referencia; generar VCs; comprobar las pruebas con un kernel pequeño; demostrar preservación en cada lowering/optimización/backend; documentar la base de confianza. No afirmar "verificado end-to-end" si el frontend, runtime, ABI, linker o target no están dentro del teorema.

### Blood (Anomaly)

La release más reciente observada es 0.0.23, publicada el 25-12-2026 a las 08:48 UTC. Blood sigue siendo pre-alpha y puede romper compatibilidad antes de 1.0. El compilador es self-hosted y su mapa de código separa frontend/resolución, tipos/derives/comptime, ownership/CFG/BIR verification, codegen/emit/LLVM/asm/link, store/query/codec y driver/diagnostics/lint/LSP/runner.

La guía vigente describe needs/fails, contratos requires/ensures, borrowing y ownership mediante análisis de orígenes de vistas sin sintaxis de lifetimes, tipos lineales, tareas estructuradas, cancelación, canales, locks y atomics. También promueve tests basados en propiedades, model checking e incrementalidad: comprobar solo unidades afectadas y seleccionar tests según dependencias. La release 0.0.23 añade CLI estilizada, pases de rewrite idempotentes, correcciones de codegen (miscompiles de loops, ARM64 SIMD checked-int overflow, wasm32 f16 SIMD FMA, retornos borrow-free y promoción de views), hardening de cache/deps y mejoras de editor/debugger. Windows x86-64 pasó cold-bootstrap pero continúa experimental; la release mantiene advertencias pre-alpha y paquetes crypto/TLS sin auditoría.

**Lección Aflyx:** ownership/borrow checker por orígenes; efectos como parte de las firmas; test providers reemplazables; model checking finito; store de compilación incremental con invalidación correcta; codegen separado de LLVM y ensamblador; self-hosting por etapas. No copiar sin más su sintaxis o decisiones de memoria.

### Diferencia estratégica

Rattle concentra innovación en corrección demostrable del compilador y sus binarios; Blood en velocidad de iteración, ownership, efectos, concurrencia y self-hosting. Aflyx debe unir ambas líneas sobre un lenguaje generalista con núcleo ligero, matemática/ciencia/IA y UI de primera clase, pero priorizando primero un compilador y runtime utilizables.

Fuentes primarias: Rattle repository https://github.com/anthropics/rattle ; Rattle language README https://github.com/anthropics/rattle/blob/main/rattle/README.md ; Rattle bootstrap https://github.com/anthropics/rattle/blob/main/rattle/bootstrap/README.md ; Blood repository https://github.com/anomalyco/blood ; Blood 0.0.23 release https://github.com/anomalyco/blood/releases/tag/v0.0.23 ; Blood compiler pipeline https://github.com/anomalyco/blood/blob/dev/compiler/README.md ; Blood language guide https://github.com/anomalyco/blood/blob/dev/docs/guide/language.md ; Blood ownership guide https://github.com/anomalyco/blood/blob/dev/docs/guide/ownership.md.

## Ejemplos de diseño tomados de los lenguajes citados

Los fragmentos son ilustrativos y no forman parte de la gramática actual de Aflyx.

### Rattle: contratos y obligaciones

Rattle documenta funciones con `requires` y `ensures`; por ejemplo, un acceso indexado expresa como precondición que el índice sea menor que la longitud. El compilador convierte contratos en obligaciones sobre MIR. La lección para Aflyx es separar el contrato de la prueba: aceptar una cláusula no demuestra que sea cierta. Rattle se presenta como research preview y advierte que no debe usarse en producción; su propio README describe límites en frontend, bootstrap y modelo de confianza.

Referencia: [Rattle](https://github.com/anthropics/rattle), [AnTT README](https://github.com/anthropics/rattle/blob/main/antt/README.md).

### Blood: efectos declarados y tareas acotadas

El patrón de firma de Blood declara servicios y errores (`needs`/`fails`); su guía también muestra tareas cuya vida queda limitada por un ámbito. Aflyx ya tiene cláusulas declarativas `necesita`/`falla`, pero aún no conecta esas declaraciones con permisos del host, sustitución de servicios ni concurrencia. Blood está en etapa temprana y su documentación/API puede cambiar.

Referencia: [Blood language guide](https://github.com/anomalyco/blood/blob/dev/docs/guide/language.md), [Blood repository](https://github.com/anomalyco/blood).

### Rust: préstamos explícitos

Patrón ilustrativo:
```rust
fn consultar(texto: &String) -> usize { texto.len() }
fn modificar(texto: &mut String) { texto.push('!'); }
```
La distinción entre `&T` y `&mut T` inspira préstamos compartidos y exclusivos. No se debe implementar ownership solo con una comprobación textual: Rust realiza análisis de movimientos, préstamos y regiones sobre MIR.

Referencia: [Rust Book](https://doc.rust-lang.org/book/ch04-02-references-and-borrowing.html).

### Kotlin: nulabilidad como parte del tipo

Patrón ilustrativo:
```kotlin
val etiqueta: String? = obtenerEtiqueta()
val longitud: Int? = etiqueta?.length
```
El tipo nullable hace visible la posibilidad de ausencia; el safe-call evita desreferenciar null. Aflyx puede adoptar tipos `Opcion<T>` y narrowing por flujo, pero no copiar operadores sin fijar semántica.

Referencia: [Kotlin null safety](https://kotlinlang.org/docs/null-safety.html).

### Haskell y OCaml: tipos algebraicos y pattern matching

Patrón ilustrativo:
```text
Resultado<T, E> = Ok(T) | Error(E)
coincidir resultado:
    Ok(valor) => usar(valor)
    Error(error) => informar(error)
```
Haskell aporta tipos algebraicos y polimorfismo; OCaml muestra variantes y advertencias por patrones no exhaustivos. Aflyx debe verificar exhaustividad antes de optimizar ramas.

Referencias: [Haskell 2010 Report](https://haskell.foundation/haskell-2010-revised-report/introduction.html), [OCaml pattern matching](https://ocaml.org/docs/basic-data-types).

### Swift y Go: concurrencia

Swift `TaskGroup` modela tareas hijas dentro de un scope; Go define qué sincronización hace visibles escrituras entre goroutines. Aflyx debe combinar la estructura de tareas con reglas de memoria, cancelación y errores; `pthread_join` por sí solo no define la semántica de async.

Referencias: [Swift Concurrency](https://docs.swift.org/swift-book/LanguageGuide/Concurrency.html), [Go memory model](https://go.dev/ref/mem).

### Zig y Python: control explícito y productividad

Zig hace explícito el allocator en APIs que reservan memoria; Python muestra la ergonomía de scripting y una biblioteca extensa. Aflyx debe buscar APIs productivas sin esconder capacidades/efectos ni hacer implícita la propiedad de memoria.

Referencias: [Zig language reference](https://ziglang.org/documentation/), [Python Tutorial](https://docs.python.org/3.12/tutorial/).

### Ada/SPARK, Lean y Julia: verificación y numerics

SPARK usa contratos Pre/Post y prueba obligaciones por subprograma; Lean reduce los teoremas a términos comprobados por un kernel pequeño; Julia destaca la estabilidad de tipos para rendimiento numérico. Aflyx debe separar prueba formal, análisis conservador y tests, y medir estabilidad/precisión antes de optimizar cálculos.

Referencias: [SPARK](https://www.adacore.com/languages/spark), [Lean Reference](https://lean-lang.org/doc/reference/latest/), [Julia performance tips](https://github.com/JuliaLang/julia/blob/master/doc/src/manual/performance-tips.md), [Fortran standards](https://www.intel.com/content/www/us/en/docs/fortran-compiler/developer-guide-reference/2026-0/fortran-language-standards.html).

## Límites de la investigación

- Las páginas de Rattle/AnTT advierten que son research preview, con huecos conocidos y una base de confianza todavía en evolución. No deben presentarse como una garantía de seguridad lista para producción.
- Blood es un lenguaje en etapa temprana; sus ideas de efectos, ownership y concurrencia son referencias de diseño, no pruebas de que Aflyx pueda copiarlas sin un modelo formal.
- SMT-LIB especifica una interfaz/lenguaje de teorías; Z3 es un solver, no un kernel independiente de confianza. Aflyx debe validar certificados si desea una base de confianza pequeña.
- CompCert demuestra que un compilador C puede verificarse formalmente bajo una semántica definida; no demuestra que cualquier backend que emita C sea correcto.
- El documento no reemplaza el estudio de estándares completos (ISO C, IEEE 754, ABI de cada target) antes de cerrar las fases correspondientes.

## Investigación adicional para contratos, ownership y optimización

Esta revisión incorpora trabajos primarios y documentación normativa. Las referencias orientan decisiones concretas; no se atribuye a Aflyx ninguna garantía que aún no haya demostrado.

### Contratos y generación de obligaciones

- **Why3 — VC generation:** [Why3 1.8.2, capítulo 8](https://why3.org/doc/vcgen.html) define para una función la obligación `forall x, Pre => WP(body, Post)`. La regla práctica para Aflyx es generar una obligación por retorno/ruta, preservar las condiciones de camino y sustituir el valor especial de resultado por el valor SSA devuelto. Las rutas que atraviesan ciclos necesitan invariantes; no se deben cerrar por un límite de desenrollado.
- **Decisión Aflyx:** separar generación de VCs de su descarga. El generador produce fórmulas tipadas y cobertura explícita; un solver posterior devuelve PROVEN, REFUTED o UNKNOWN. Ausencia de contraejemplo no equivale a prueba si el solver agotó recursos o la codificación fue incompleta.

### Preservación semántica y optimización

- **CompCert:** [documentación formal de CompCert](https://compcert.org/doc/) y su [teorema de semantic preservation](https://compcert.org/man/manual001.html) hacen explícito que compilar correctamente significa preservar comportamientos observables, no solo producir ensamblador que compila. Aflyx debe especificar primero overflow, división, evaluación y errores antes de implementar pases que los reordenen.
- **Alive2:** [Lopes et al., PLDI 2021](https://doi.org/10.1145/3453483.3454030) presenta validación de transformaciones LLVM con límites de recursos y desenrollado acotado; los autores reportaron 47 errores nuevos en LLVM. [Repositorio Alive2](https://github.com/AliveToolkit/alive2) incluye ejecución simbólica, refinamiento y abstracción SMT. Adoptar la estrategia de translation validation por pase: comparar MIR antes/después, registrar límites y tratar los casos fuera del alcance como UNKNOWN, nunca como equivalencia probada.

### Ownership, aliasing y memoria

- **Stacked Borrows:** [Jung et al., POPL 2020](https://doi.org/10.1145/3371109) presenta un modelo operacional de aliasing para referencias Rust, con formalización mecanizada y evaluación sobre código real. La enseñanza para Aflyx es que un préstamo mutable exclusivo necesita reglas operacionales precisas y relación con accesos/aliasing; no basta con rechazar dos préstamos sintácticamente.
- **Rustonomicon — referencias y aliasing:** [References](https://doc.rust-lang.org/stable/nomicon/references.html) explica las reglas básicas, pero advierte que el modelo completo de aliasing de Rust no está totalmente especificado allí. Aflyx no debe copiar afirmaciones simplificadas como si fueran una especificación formal completa.

### IR, memoria y comportamiento indefinido

- **LLVM Language Reference:** [LLVM LangRef](https://www.llvm.org/docs/LangRef.html) distingue poison, undef, freeze y las reglas de memoria/concurrencia. Aflyx debe definir sus propios valores inválidos, overflow y comportamiento observable; mapearlos sin más a undef o poison puede habilitar transformaciones incorrectas.

### Consecuencias de ingeniería

1. Cerrar una semántica operacional de enteros y errores antes del backend C.
2. Generar VCs por ruta de retorno; los ciclos quedan pendientes hasta implementar invariantes y reglas de WP.
3. Separar generación, simplificación, solving y emisión de diagnósticos; almacenar la procedencia/span de cada obligación.
4. Validar cada pase de optimización de forma diferencial y registrar las transformaciones que quedaron fuera del límite.
5. Definir ownership y aliasing antes de permitir reordenamiento de memoria o noalias.
6. Mantener el runtime C libre de supuestos sobre overflow firmado o comportamiento indefinido que no estén autorizados por la semántica Aflyx.

### Auditoría de las referencias Rattle y Blood

- **Rattle (Anthropic):** [repositorio oficial](https://github.com/anthropics/rattle) y [guía del compilador](https://github.com/anthropics/rattle/blob/main/rattle/README.md). El proyecto documenta contratos escritos en AnTT, obligaciones generadas sobre MIR y un backend verificado para x86-64 Linux. También declara que el frontend de source a MIR sigue siendo parte confiada, que la superficie del lenguaje no tiene semántica definida actualmente y que el proyecto es un research preview no mantenido/no auditado para producción. Aflyx adopta la separación entre MIR, obligaciones y backend; no afirma reproducir su prueba de corrección ni su kernel.
- **Blood (Anomaly):** [repositorio oficial](https://github.com/anomalyco/blood) y [README de diseño/estado](https://github.com/anomalyco/blood/blob/dev/README.md). El proyecto explora efectos tipados, ownership, concurrencia estructurada, compilación incremental y self-hosting. Su propio estado advierte que es pre-alpha, que el checker de ownership tiene huecos conocidos y que no existe compatibilidad estable antes de 1.0; sus garantías y benchmarks son afirmaciones del proyecto, no evidencia independiente de que Aflyx pueda copiarlos directamente.
- **Desambiguación:** existe otro proyecto independiente llamado Blood (`jkindrix/blood`). Las referencias de Aflyx a typed effects/value semantics apuntan a `anomalyco/blood`; no mezclar sus especificaciones, repositorios ni resultados.

**Decisión:** usar Rattle como estudio de arquitectura de pruebas MIR y backend formal, y Blood como estudio de efectos/ownership/concurrencia/incrementalidad. Ninguno se toma como estándar normativo de Aflyx. Las decisiones de Aflyx deben tener semántica propia, pruebas reproducibles y límites documentados.


## Addendum de auditoría de Blood — 25-12-2026 11:27 UTC-05:00

La release oficial v0.0.23 se publicó el 25-12-2026 a las 08:48:55 UTC desde el commit `f3fc22cb0beab5bef698feaf274a7d472deb61af`. La release confirma:

- CLI estilizada con fallback sin color para CI/pipes/JSON.
- Cinco pases nativos de `blood rewrite --pass`, idempotentes: namespace-semicolon, explicit-visibility, bare-match-variant, callable-type y attribute-syntax.
- Correcciones de miscompiles de bucles, overflow checked SIMD en ARM64 con LLVM antiguo, F16 SIMD FMA en wasm32, símbolos move-twin, retornos borrow-free y promoción de views.
- Hardening de cache (creación exclusiva y rechazo de symlinks), dependencias Git y rpaths.
- Debugging de breakpoints VS Code, LSP Neovim y mejoras de paquetes estándar.
- Archivos de release Linux x86_64, Linux ARM64 y macOS ARM64; Windows x86_64 sigue experimental, aunque su cold-bootstrap pasó en la validación de esa release.
- Advertencia explícita: pre-alpha, sin compatibilidad garantizada antes de 1.0; paquetes criptográficos/TLS citados en la release no auditados.

El HEAD de la rama `dev` consultado a las 11:26 UTC-05:00 era `3dd401a69019420de91e490d64d5d17b6e423f24`. Ese commit no añade una característica de lenguaje: corrige selección de suites de tests descendientes cuando cambian layouts o firmas/necesidades del runtime. Es evidencia de que Blood sigue mejorando la cobertura de CI incremental, no de que la release v0.0.23 contenga ese cambio.

Fuentes primarias consultadas: [release v0.0.23](https://github.com/anomalyco/blood/releases/tag/v0.0.23), [compiler pipeline](https://github.com/anomalyco/blood/blob/dev/compiler/README.md), [language guide](https://github.com/anomalyco/blood/blob/dev/docs/guide/language.md), [ownership guide](https://github.com/anomalyco/blood/blob/dev/docs/guide/ownership.md), [dev commit 3dd401a](https://github.com/anomalyco/blood/commit/3dd401a69019420de91e490d64d5d17b6e423f24).

Para Aflyx, copiar la disciplina y no el alcance de la release: cada rewrite debe ser idempotente y probado; cambios de layout/runtime deben seleccionar todas las suites consumidoras; el store incremental debe invalidar dependencias transitivas; y las correcciones de codegen deben incluir pruebas diferenciales específicas por target.


## Estudio técnico ampliado para B09 (2026-12-25)

Esta sección registra las conclusiones de la investigación comparativa aplicada al backend nativo de Aflyx. Las referencias sirven como precedentes de diseño; no son prueba de que Aflyx implemente esas capacidades.

### Rattle
Repositorio: https://github.com/anthropics/rattle
Adoptar MIR con semántica explícita, contratos requires/ensures, obligaciones de prueba, verificador separado y pruebas de preservación entre IR. No asumir que el proyecto sea un compilador general de producción, que cubra múltiples ISAs ni que todo su TCB tenga verificación formal.

### Blood
Repositorio: https://github.com/anomalyco/blood
Adoptar separación de frontend, resolución/tipos, CFG/ownership, IR, codegen, runtime y linking; considerar incrementalidad y efectos como capas explícitas. Su ruta de codegen documentada usa LLVM, por lo que no demuestra un backend de máquina propio.

### rustc
Documentación: https://rustc-dev-guide.rust-lang.org/
Adoptar MIR como frontera estable entre semántica y codegen, proveedores de backend intercambiables, monomorfización antes de codegen y bootstrap por etapas. rustc usa LLVM por defecto y no debe presentarse como ejemplo de backend propio completo.

### Zig
Documentación: https://ziglang.org/documentation/
Adoptar madurez declarada por target, evolución gradual de backends por ISA y control explícito de toolchain/ABI. El soporte de un target no se debe extrapolar a todos los targets.

### Go
Documentación: https://go.dev/src/cmd/compile/
Adoptar pipeline SSA, lowering específico por arquitectura, asignación de registros, frames y generación de objetos/instrucciones por target.

### Swift
Documentación: https://www.swift.org/documentation/
Adoptar SIL como IR semántica de alto nivel y conservar información útil para optimización/diagnósticos antes de lowering a LLVM. No confundir IR semántica propia con backend de máquina propio.

### CPython
Documentación: https://docs.python.org/3/library/dis.html
Útil como referencia de CFG, bytecode, inspección y ejecución portable. No es precedente de backend AOT nativo de máquina.

### mrustc
Repositorio: https://github.com/thepowersgang/mrustc
Útil como ejemplo histórico de bootstrap que emite C como representación intermedia y delega optimización/codegen a GCC. Es un puente de compilación, no backend de máquina propio ni escrito en Rust.

### Decisiones derivadas para Aflyx

1. MIR verificada es la frontera semántica; ninguna IR posterior puede descartar contratos, efectos, spans o políticas numéricas.
2. LIR y TargetSpec son propiedad de Aflyx y no exponen tipos internos de Cranelift/LLVM.
3. Un proveedor temporal acelera AOT y permite pruebas diferenciales, pero el cierre de B09 exige selección y emisión propias.
4. Implementar primero subconjuntos explícitos de AArch64 (Android/Termux) y x86_64 (Linux); rechazar operaciones no soportadas.
5. Usar linker externo mediante driver seguro; no escribir linker propio prematuramente.
6. No optimizar antes de preservar semántica; O0 y corrección preceden a B14.
7. Entero128, BigInt, Decimal, racionales, cuantizados, intervalos y floats no se pueden tratar como si todos fueran operaciones escalares nativas de una instrucción. Legalizar o usar helpers con ABI documentada.
8. Android requiere NDK/sysroot/API y Bionic reales. `cargo check --target aarch64-linux-android` es solo cross-check del compilador, no ejecución de binarios Aflyx en Termux.
9. `object` puede ayudar a serializar/inspeccionar objetos, pero no sustituye selección ni emisión de instrucciones.


## Investigación de arquitectura de IR — 25-12-2026

### Referencias primarias verificadas

- **Rust Compiler Development Guide — overview:** https://rustc-dev-guide.rust-lang.org/overview.html. Documenta AST→HIR para desazucarado y resolución, type checking sobre HIR, THIR tipada/desazucarada para patrones y MIR como CFG tipada para borrow checking, análisis de flujo y optimizaciones antes de monomorfización.
- **Rust Compiler Development Guide — borrow checking:** https://rustc-dev-guide.rust-lang.org/borrow_check.html. El checker trabaja sobre MIR porque el CFG desazucarado simplifica movimientos, inicialización, préstamos y regiones no léxicas.
- **LLVM Language Reference:** https://www.llvm.org/docs/LangRef.html. Define SSA/PHI, reglas precisas de operaciones, data layout, poison/undef, memoria, atributos y metadatos. La lección es que una IR profesional necesita semántica formal y restricciones precisas, no solo una lista de operaciones.
- **Swift SIL:** https://github.com/swiftlang/swift/blob/main/docs/SIL/SIL.md. SIL es SSA de alto nivel, conserva semántica Swift y tiene Ownership SSA (OSSA), con invariantes de ownership verificables antes de bajar a SSA simple.
- **Go compiler pipeline:** https://go.dev/src/cmd/compile/README. Separa parsing, type checking, IR de compilador y middle-end SSA; el SSA es una representación de menor nivel para optimización y codegen, con lowering explícito.
- **MLIR Language Reference y Dialect Conversion:** https://mlir.llvm.org/docs/LangRef/ y https://mlir.llvm.org/docs/DialectConversion/. IR multinivel con dialectos tipados y conversiones con objetivos legales; full conversion exige que no sobrevivan operaciones ilegales. Canonicalization es infraestructura de transformación reutilizable.

### Decisiones derivadas para Aflyx

1. HIR no debe ser un AST renombrado: debe mantener identidad de símbolos, tipos resueltos, efectos/contratos y spans, y desazucarar construcciones fuente sin borrar información útil de diagnóstico.
2. MIR debe ser un CFG tipado con SSA, pero el SSA de valores no reemplaza el modelo de memoria. Ownership exige Places/Projections, moves, borrows/loans, storage lifetime y drops explícitos o una representación equivalente.
3. LIR debe ser realmente más baja que MIR. Una conversión 1:1 de enums y CFG no basta: requiere operaciones primitivas tipadas, legalización explícita, memoria/layout y reglas de lowering que no dependan de nombres de operadores fuente.
4. Cada IR requiere invariantes documentadas, verificador independiente, dumps estables, source locations y pruebas de preservación por transformación.
5. THIR es útil cuando el lenguaje incorpora pattern matching, coerciones, closures, async o construcciones que necesitan una forma completamente tipada/desazucarada antes de MIR; no se agrega como una capa vacía.
6. La IR de máquina posterior a selección debe separarse de LIR neutral: virtual/physical registers, register classes, fixed constraints, frame indices, call clobbers, relocations y debug locations pertenecen a la capa de backend.

Estas referencias son diseños de proyectos reales, no estándares normativos universales. Aflyx adopta las responsabilidades y los principios verificables, no copia la semántica de Rust, Swift, Go, LLVM o MLIR.
