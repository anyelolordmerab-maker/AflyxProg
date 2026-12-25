# Aflyx v6 — contrato de HIR, THIR, MIR, LIR y backend

**Propiedad:** Aflyx.
**Estado:** diseño normativo y criterios de aceptación; implementación parcial descrita por separado en `docs/13_IR_ARCHITECTURE.md` y `docs/11_NATIVE_CODEGEN.md`.
**Base auditada:** `work/b09-foundation`, HEAD `db2cee4e23ff74a36a489b607d53d83e9bf0fd20`.

## 1. Investigación comparativa y decisiones

### Rust compiler

Rust usa HIR después de expansión y resolución; THIR después de type checking, plenamente tipada y más desazucarada; MIR como CFG para borrow checking, análisis de flujo, optimizaciones y evaluación. THIR es temporal por body y se libera cuando ya no se necesita, controlando el pico de memoria. El compilador también usa queries para invalidación e incrementalidad.

### Swift SIL / OSSA

SIL conserva semántica de Swift en SSA, dispone de estados raw/canonical y mantiene invariantes de ownership en OSSA durante etapas donde son comprobables. Las transformaciones obligatorias verifican errores de flujo antes de la optimización opcional.

### LLVM / MLIR

LLVM IR tiene un verifier de well-formedness y se recomienda verificar antes de optimizaciones. GlobalISel divide traducción, legalización, selección y selección de register bank; los estados de cada pase permiten imponer invariantes. MLIR define operaciones, tipos y atributos mediante dialectos y usa conversion patterns/type converters para legalizar entre representaciones.

### Go

Go mantiene una representación interna del compilador separada de su AST de parsing y transforma el programa hacia SSA mediante fases específicas. Esto refuerza que una IR de backend no debe ser un alias del AST ni una copia superficial de otra IR.

### Fuentes primarias

- Rust compiler overview: https://rustc-dev-guide.rust-lang.org/overview.html
- Rust HIR: https://rustc-dev-guide.rust-lang.org/hir.html
- Rust THIR: https://rustc-dev-guide.rust-lang.org/thir.html
- Rust MIR: https://rustc-dev-guide.rust-lang.org/mir.html
- Rust incremental queries: https://rustc-dev-guide.rust-lang.org/queries/incremental-compilation-in-detail.html
- Swift SIL: https://github.com/swiftlang/swift/blob/main/docs/SIL/SIL.md
- Swift compiler architecture: https://www.swift.org/documentation/swift-compiler/
- LLVM verifier: https://llvm.org/docs/Passes.html
- LLVM GlobalISel: https://www.llvm.org/docs/GlobalISel/Pipeline.html
- LLVM instruction selection: https://www.llvm.org/docs/GlobalISel/InstructionSelect.html
- MLIR LangRef: https://mlir.llvm.org/docs/LangRef/
- MLIR dialect conversion: https://mlir.llvm.org/docs/DialectConversion/
- MLIR canonicalization: https://mlir.llvm.org/docs/Canonicalization/
- Go compiler pipeline: https://go.dev/src/cmd/compile/README

## 2. Pipeline Aflyx objetivo

```text
Source → tokens → AST
       → resolution + type/effect/contract analysis
       → HIR (semantic, source-oriented, resolved)
       → THIR (optional, per-body, typed + explicitly desugared)
       → MIR (CFG + SSA + places + memory + ownership + effects)
       → MIR verifier + dataflow analyses
       → verified MIR optimizations (pre/post verifier)
       → LIR (target-neutral primitive operations)
       → target legalization
       → Machine IR (target opcodes + register constraints)
       → allocation + spills/reloads + frame lowering
       → object + relocations + linker/runtime + debug/unwind
```

Las capas no se duplican por moda. Cada una debe resolver una responsabilidad distinta y eliminar ambigüedad para la siguiente.

## 3. HIR — semántica de alto nivel

### Responsabilidad
Representar declaraciones, módulos, símbolos resueltos, tipos, efectos, contratos y control estructurado, conservando relación con el código fuente. No debe convertirse en CFG ni contener decisiones de ISA.

### Invariantes
- Toda referencia válida apunta a `SymbolId` estable dentro de una sesión/unidad de compilación.
- Los símbolos declaran kind, módulo, scope, visibilidad, tipo/firma y span de declaración.
- Cada expresión tiene tipo resuelto o un nodo de error explícito; `Unknown` nunca puede pasar como tipo válido.
- No hay nombres ambiguos ni imports sin resolver.
- Efectos y contratos están normalizados, tipados y asociados a la función/expresión correcta.
- Las construcciones desazucaradas conservan source mapping y la intención semántica necesaria para diagnósticos.
- Los IDs no dependen de direcciones de memoria ni orden no determinista.

### Evolución requerida
- Modelo de tipos canónico compartido en `src/types.rs`; `SemanticModel` publica firmas y tipos de declaraciones por SymbolId. Extender TypeckResults a expresiones/bodies y MIR sin redefinir identidad source-level.
- Tipos compuestos/nominales, ADTs, structs/enums, genéricos, interfaces/traits, funciones, closures y referencias conforme se definan sus reglas.
- Sistema de módulos, imports, visibilidad, interfaces y resolución de ciclos.
- Contextos de inferencia/coerción explícitos, con error type distinto de tipo desconocido.
- Interning/arenas sólo tras benchmark; preservar spans y evitar clones excesivos.

### Aceptación
- HIR verifier independiente de los supuestos del lowerer: símbolos, scope, visibilidad, tipos, firmas, contratos, efectos, módulos, flujo y spans.
- Cero `Unknown`/error types en HIR aceptada por MIR/codegen.
- Pruebas positivas y negativas por cada regla de tipo/visibilidad/efecto/contrato.
- Round-trip de source maps y diagnósticos sobre cada nodo.
- Determinismo entre ejecuciones.
- Benchmarks de memoria y tiempo en programas pequeños, medianos y grandes.

La implementación y la decisión de frontera están registradas en [`docs/19_CANONICAL_TYPES_AND_THIR.md`](19_CANONICAL_TYPES_AND_THIR.md).

## 4. THIR — etapa opcional, justificada por complejidad

### Decisión
THIR no es requisito inmediato para el subconjunto actual. HIR→MIR directo es correcto mientras la semántica se pueda expresar de forma clara, totalmente tipada y sin desazucarado complejo.

Crear THIR cuando al menos una familia de features requiera una representación ejecutable, completamente tipada y explícita que, si se implementa en HIR, contamine su rol o haga frágil MIR:
- pattern matching y exhaustividad;
- coerciones implícitas complejas;
- métodos, overloads y operadores sobrecargados;
- autoderef/autoref;
- closures/capturas;
- async/await, suspensión y cancelación;
- scopes de destrucción/drop;
- constructs con evaluación condicional o desazucarados no triviales.

### Contrato
- Una THIR por body/owner cuando se necesita; no duplicar todo el crate innecesariamente.
- Tipos completamente resueltos; no `Unknown`.
- Autoref/autoderef, dispatch de métodos, coerciones y temporales explicitados.
- Orden de evaluación, short-circuit, moves, borrows y scopes de destrucción explícitos.
- Cada nodo tiene source origin y mapping hacia HIR.
- THIR es temporal y liberable; su coste de memoria se mide.
- THIR verifier comprueba tipos, categorías de valor, captures, exhaustividad y scopes.

### Aceptación
- Ningún lowering de THIR cambia observablemente la semántica del programa.
- Tests diferenciales HIR evaluator/semantic model vs THIR→MIR para el subset aplicable.
- Patrones no exhaustivos o coerciones ilegales generan diagnósticos precisos.
- Medición de memoria pico y tiempo por body.
- Si no mejora claridad/corrección o no es necesaria, no se introduce.

## 5. MIR — IR semántica de control, memoria y ownership

### Responsabilidad
Representar de manera explícita el comportamiento ejecutable del lenguaje, independiente de ISA, para verificación, análisis de flujo, contratos, optimizaciones y lowering.

### Núcleo obligatorio
1. CFG con IDs de bloque estables, predecessor/successor verificables y terminadores completos.
2. SSA por block arguments/phi, dominancia y uso-def.
3. Tipos canónicos e invariantes de cada operación.
4. Place/projection model para locals, deref, field, index, subslice y aggregates.
5. Operaciones de memoria explícitas: storage live/dead, load/store, address semantics si aplican.
6. Move/copy/borrow/end-borrow/drop y reglas de aliasing/ownership.
7. Estado de inicialización y liveness de variables.
8. Calls con destinos normal/error, efectos, capacidades y propagación estructurada.
9. Contratos y NumericContract conservados sin pérdida.
10. Operaciones para ADTs, pattern switches, atomics/volatile/intrinsics cuando el lenguaje los soporte.
11. Debug/source mapping y metadata de scopes.
12. Estado async/coroutine si Aflyx lo adopta.

### Verificador
- IDs únicos, bloques existentes, entry válida, terminadores válidos.
- Definiciones SSA únicas; cada uso está definido y dominado.
- Block args coinciden en número y tipo en cada arista.
- Tipos de operaciones, llamadas, returns y contratos correctos.
- Place projections válidas y tipos de memoria compatibles.
- No uso antes de inicialización; moves no duplicados; borrows sin conflictos.
- Drops correctos en todos los exits y edges de error/cancelación.
- Efectos/capacidades no se pierden al cruzar calls/edges.
- Semántica numérica exacta: overflow, rounding, precisión, traps y unidades.
- Verificador no debe panic con IR malformada; devuelve errores estructurados.

### Aceptación
- Mutational/property testing de MIR malformada: cero panic.
- Corpus de cada variante de instrucción/terminador/place/borrow/drop.
- Dominancia y CFG comprobados por implementación independiente en tests.
- Análisis de inicialización y ownership probado con casos positivos y negativos, incluidos loops y múltiples exits.
- Cada pass declara preconditions, postconditions y preserved analyses; verifier antes/después en modo estricto.
- Intérprete MIR como oráculo semántico; pruebas diferenciales tras cada optimización.
- No permitir codegen si verifier falla o hay tipos/efectos desconocidos.

## 6. LIR — IR neutral de target, no espejo de MIR

### Responsabilidad
Convertir semántica MIR verificada a un conjunto pequeño y explícito de operaciones primitivas, sin codificar todavía una ISA. Debe ser lo bastante bajo para seleccionar instrucciones de forma determinista y lo bastante neutral para varios targets.

### Decisión arquitectónica
Separar tres niveles:
- **Aflyx LIR:** operaciones primitivas tipadas, layout lógico, memory operations, calls abstractas, traps, atomics cuando proceda y helpers semánticos.
- **Legalized LIR:** toda operación tiene lowering válido para el target declarado; dominios no nativos se expanden o llaman a helpers con ABI versionada.
- **Machine IR:** instrucciones target-specific, virtual registers/classes, fixed-register constraints, implicit uses/defs, call clobbers, frame indices, relocations y debug locations.

No hacer que la LIR sea una copia de `MirOperation` con otros nombres. No usar operadores `String`; utilizar enums/opcodes tipados y firmas explícitas.

### Invariantes
- Provenance desde MIR verificada; origen/source spans y contratos ligados a instrucciones o metadata auditables.
- Cada opcode define operandos, resultado, tipos admitidos, efectos, traps, overflow, rounding y reglas de memoria.
- No hay tipos abstractos sin representación legalizable.
- Legalization informa operaciones no soportadas, no las cambia silenciosamente.
- LIR verifier propio; no depender sólo de convertir de vuelta a MIR para validar.
- No perder contratos, capacidades, NumericContract, unidades/dimensiones, precisión ni errores.
- El target no se infiere del host.

### Aceptación
- Tabla exhaustiva opcode × tipos × targets × reglas numéricas.
- Verificador propio que comprueba aridad, tipos, IDs, dominancia/CFG, efectos y legalidad por etapa.
- Cada conversión MIR→LIR tiene pruebas de equivalencia semántica.
- Legalizer produce cero opcodes ilegales o falla con diagnóstico estructurado.
- Serialización textual de debug estable para golden tests; no prometer formato binario estable sin versionarlo.
- Fuzzing y mutation testing de IR.
- Benchmarks de tamaño y velocidad de LIR y legalizer.

## 7. Pass manager y canonicalización

- Cada pase tiene nombre, versión, input stage, output stage, required analyses, preserved analyses, invalidation y verifier hooks.
- Los pases deben ser deterministas.
- Canonicalización debe tener límite de iteraciones/rewrite count y detectar ciclos/no convergencia.
- La canonicalización es best-effort; no se confunde con verificación.
- El optimizador debe mantener la semántica observacional y contratos.
- Cada pase dispone de tests unitarios y tests de pipeline; se serializan snapshots antes/después.
- En desarrollo, verificar después de cada pase; en release, los pases críticos mantienen verificaciones de frontera.

## 8. B09 — integración y aceptación

B09 continúa en paralelo con IR, pero el backend consume sólo una frontera estable. No introducir en encoder directamente nodos HIR/MIR de alto nivel.

### B09.1 Target description, data layout y ABI
- Descriptor versionado por triple, OS, endianness, pointer width, scalar layout, alignment, stack alignment, calling conventions, registers, CPU features, object format, relocation model y platform API.
- Android AArch64 fija Bionic, API level y toolchain NDK/LLD.
- Tests de layouts y ABI con fixtures C/Rust de referencia por target.

### B09.2 LIR neutral
- Migrar desde espejo de MIR a operaciones primitivas tipadas; mantener semántica numérica/efectos.
- Verificador LIR propio y legalizer independiente.
- No marcar terminado mientras LIR sólo renombre MIR.

### B09.3 Instruction selection
- Patrones declarativos o tablas tipadas; cada patrón tiene precondiciones, outputs, clobbers, constraints y costo.
- Falla cerrada ante opcode/type no soportado.
- Diferential tests contra MIR interpreter y assembler/disassembler de referencia.

### B09.4 Register allocation
- Liveness por CFG, register classes, fixed constraints, caller/callee-saved, call clobbers.
- Spilling real con reload/store, eviction/splitting y resolución de parallel copies.
- Verificación de asignación y machine liveness después de cada etapa.
- Stress tests de alta presión, loops, calls, block params y registros reservados.

### B09.5 Stack frames
- Data layout por target, locals, spills, outgoing args, alignment, red zone si aplica, frame pointer policy y callee-saved.
- Prologue/epilogue correcto en todos los exits normales y excepcionales soportados.
- Stack maps/unwind integrados con B09.8.

### B09.6 Calls, returns, relocations y object writer
- Clasificación de argumentos/resultados según ABI, direct/indirect calls, variadic policy, symbol visibility, relocations y ELF writer.
- Objetos inspeccionados con herramientas independientes y relocations validadas por linker real.
- Llamadas entre funciones Aflyx y ABI C cuando esté declarado.

### B09.7 Runtime linking, sysroot y linker driver
- Runtime ABI versionada, startup/entrypoint, helpers y libraries.
- Invocar linker con argumentos directos, sin shell string; entorno y sysroot controlados.
- Reproducibilidad y diagnóstico claro ante toolchain faltante.

### B09.8 Debug info y stack traces
- Source line tables, variable locations, scopes, unwind y trap mapping.
- Validar con debugger real, backtrace y fixtures que fallen deliberadamente.

### Cierre B09
B09 sólo cierra cuando los ocho subbloques pasan sus gates sobre SHA exacto; se generan, enlazan y ejecutan programas reales en Linux x86_64 y Android ARM64/Bionic; se valida con herramientas externas, pruebas diferenciales, fuzzing, debug/unwind y CI. Un objeto ET_REL leaf no satisface este criterio.

## 9. Criterios transversales de nivel profesional

- **Correctness:** verificadores independientes y pruebas negativas.
- **Semantic preservation:** intérprete/reference execution y differential testing.
- **Robustness:** fuzzing, property tests, límites y cero panics.
- **Observability:** dumps estables por etapa y diagnósticos trazables.
- **Performance:** benchmarks reproducibles por etapa, memoria pico y escalabilidad.
- **Incrementality:** queries puras, dependencias explícitas, invalidación transitiva y cache keys versionadas.
- **Portability:** target descriptor explícito; CI Linux y Android Bionic.
- **Security:** core Rust safe, parser/IR defensivos y no trust en artefactos externos.
- **Maintainability:** módulos por responsabilidad, enums tipados, docs y tests junto a cada feature.
- **Compatibility:** versionar IR serializada, runtime ABI y object metadata.
