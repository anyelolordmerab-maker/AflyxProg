# Aflyx — Roadmap maestro único

> **Actualización verificada 2026-12-27:** PR #16 sigue abierta y sin fusionar. HEAD validado: `df384aa8a50fb0bf55327d793bb3cf4c36f0f4f8`. CI #1032 (`52132836795`) terminó SUCCESS: 780 tests, rustfmt, Clippy estricto, compilación de todos los test targets, release, CLI smoke, build/link/run nativo Linux x86-64 y cross-check Android ARM64/Bionic. La validación ELF usa readelf/objdump; el objeto x86-64 de native_call mide 516 bytes de texto en el snapshot. Se prueban calls locales, edge stubs, ciclos con spills y critical edges; AArch64 se genera/inspecciona, pero todavía no se ejecuta en Termux/Bionic. [PR #16](https://github.com/anyelolordmerab-maker/AflyxProg/pull/16) · [CI #1032](https://github.com/anyelolordmerab-maker/AflyxProg/actions/runs/52132836795).

> **Referencias obligatorias de diseño:** Rattle y Blood forman parte permanente del estudio comparativo de Aflyx, junto con Rust, Go, Zig, Swift, LLVM/MLIR, SPARK, CompCert y otras fuentes pertinentes. Sus ideas se investigan y contrastan por subsistema; no se copian sin definir semántica Aflyx ni se presentan sus garantías como propias. Las limitaciones, estado de madurez y targets de cada referencia deben documentarse con fuentes actuales.

**Versión:** 2.3
**Fecha de auditoría:** 2026-12-27 (PR #16: Typeck/MIR/LIR y primera legalización de casts enteros)
**Rama base:** `main`
**SHA de main:** `20c2652b30e810e2b7f692aad1cce797ca53539d`
**Merge S1:** PR #11 fusionada en `970697ebeb88bdfa9623f194c593f28a6afbc483`.
**Evidencia S1:** CI #880 SUCCESS en PR head `2ea6f739a1fe7d356e61d33afe1387291d9598b6`; tree del PR head y del merge idéntico (`c78cca97221ba698ed2d692739c2df059d65a534`). CI post-merge #881 SUCCESS en main. https://github.com/anyelolordmerab-maker/AflyxProg/actions/runs/51835409238
**S1:** CERRADA e integrada. 680 tests; Rustfmt, Clippy estricto, compilación de test targets, release, CLI smoke, diff y Android ARM64/Bionic cross-check SUCCESS. El cross-check Android valida el compilador, no ejecución nativa de programas Aflyx.
**Rama base B09:** `work/b09-professional`.
**Rama activa de trabajo:** `work/typeck-verifier-hardening` (PR #16 abierta; continuar en esta PR hasta completar el bloque).
**Estado global:** EN DESARROLLO. Aflyx todavía no es un lenguaje de uso general funcional de extremo a extremo.
**Autoridad:** este documento es la única fuente de verdad para alcance, orden, criterios de cierre y estado de bloques.

**Gramática del subset implementado:** [docs/02_LANGUAGE_GRAMMAR.md](02_LANGUAGE_GRAMMAR.md).
**Tipos canónicos y THIR:** [docs/19_CANONICAL_TYPES_AND_THIR.md](19_CANONICAL_TYPES_AND_THIR.md).

**Auditoría comparativa vigente:** [docs/16_COMPILER_COMPETITIVENESS_AUDIT.md](16_COMPILER_COMPETITIVENESS_AUDIT.md) registra la comparación externa de lexer, parser, semántica, HIR/THIR/MIR/LIR y B09. Sus dictámenes son auditoría estática; no sustituyen la validación del SHA por Rust/CI.

> Regla innegociable: especificado ≠ implementado ≠ validado ≠ disponible. Los snapshots históricos se conservan, pero los estados pendientes anteriores al merge de S1 quedan supersedidos por esta cabecera y la sección 13. Ningún CI de un SHA anterior valida cambios posteriores.

---

## 0. Objetivo final y definición de éxito

Aflyx será un lenguaje generalista, multiparadigma, legible, seguro por defecto, eficiente, verificable y multiplataforma. Debe cubrir primero las tareas normales que cualquier lenguaje debe poder realizar y, después, ofrecer capacidades diferenciales en verificación, sistemas numéricos/científicos, IA, UI/UX y multimedia.

### 0.1 Producto final

Un usuario debe poder, sin herramientas privadas ni pasos manuales ocultos:

1. instalar el compilador y comprobar su versión;
2. crear un proyecto reproducible;
3. escribir código fuente Aflyx;
4. formatearlo y obtener diagnósticos útiles;
5. comprobar tipos, nombres, efectos, contratos y seguridad;
6. compilar a un ejecutable nativo;
7. enlazar bibliotecas propias y externas;
8. ejecutar el programa y propagar correctamente argumentos, salida y código de salida;
9. crear, importar, probar, documentar, empaquetar y distribuir módulos;
10. depurar y perfilar programas;
11. reutilizar una biblioteca estándar estable;
12. ejecutar el mismo programa con semántica definida en los targets declarados.

### 0.2 Principios no negociables

- Compilador inicial escrito en Rust.
- Semántica, AST, HIR, MIR, análisis y optimizaciones pertenecen a Aflyx.
- HIR y MIR no se sustituyen por el generador de código.
- El backend consume MIR verificada; nunca genera directamente desde AST.
- La arquitectura de codegen, su ABI, sus reglas de lowering y su integración con runtime son propias de Aflyx.
- Se permite un backend externo temporal (Cranelift) como puente AOT y referencia diferencial. No será la semántica ni el diseño definitivo de Aflyx.
- Objetivo de madurez: backend de máquina propio en Rust, con selección de instrucciones, asignación de registros, frames, ABI, relocaciones y emisión de objetos implementados y probados por Aflyx.
- No reimplementar un linker en la primera etapa: usar LLD/linker del target mediante una interfaz de toolchain estable.
- Código seguro sin punteros crudos ni gestión manual de memoria; cualquier frontera insegura futura debe quedar explícita, mínima y auditada.
- Android ARM64/Bionic nativo es target obligatorio. Proot/glibc no cuenta como sustituto.
- GitHub es fuente de verdad. Termux es target de compatibilidad/ejecución nativa; no se exige ejecutar Actions desde el teléfono.
- Los resultados UNKNOWN/DESCONOCIDO nunca autorizan quitar checks, asumir corrección o realizar optimizaciones no demostradas.

### 0.3 Estados oficiales

| Estado | Significado |
|---|---|
| NO INICIADO | No hay implementación integrada. |
| ESPECIFICADO | Diseño y alcance están documentados; no implica código. |
| PARCIAL | Hay código, pero falta parte del alcance funcional o integración. |
| EXPERIMENTAL | Existe un prototipo conectado o aislado, con límites relevantes. |
| IMPLEMENTADO | Alcance del subbloque está completo en código y tiene pruebas pertinentes. |
| VALIDADO | Implementado y todos los gates pertinentes pasan en el SHA indicado. |
| BLOQUEADO | No puede cerrarse hasta resolver una dependencia o defecto concreto. |
| CERRADO | Cumple todos los criterios, tiene evidencia reproducible y no quedan límites obligatorios abiertos. |

Un bloque solo se cierra cuando todos sus subbloques obligatorios están CERRADOS. No se usa un porcentaje estimado para ocultar un gate pendiente.

---

## 1. Arquitectura y pipeline definitivos

```text
archivo .aflyx
  → lexer con spans
  → parser recuperable
  → AST
  → resolución de módulos, nombres y símbolos
  → tipos, flujo, efectos, ownership y contratos
  → CFG / análisis de datos
  → HIR tipada
  → MIR tipada + CFG explícito + SSA
  → verificador MIR
  → VCs / análisis matemático
  → optimizador Aflyx sobre MIR
  → MIR optimizada y re-verificada
  → LIR propia y neutral respecto al target
  → backend Aflyx del target
  → objeto nativo ELF/COFF/Mach-O según target
  → linker del target + runtime Aflyx
  → ejecutable, biblioteca o artefacto solicitado
```

**HIR** conserva estructura de alto nivel y significado semántico útil para diagnósticos y transformaciones. **MIR** expresa flujo de control, valores, operaciones, efectos y contratos en forma explícita para análisis, verificación y optimización. **LIR** prepara operaciones para el target. **Codegen** convierte LIR en instrucciones y objetos de máquina. Ninguna de estas capas reemplaza a las anteriores.

### 1.1 Backend propio: decisión

El producto final tendrá backend propio de Aflyx. El plan de implementación es incremental:

1. backend Aflyx AOT con interfaz propia y Cranelift como proveedor temporal;
2. definir LIR y modelo de instrucciones Aflyx sin filtrar tipos internos de Cranelift;
3. implementar backend AArch64 propio y probarlo diferencialmente contra Cranelift;
4. implementar x86-64 propio;
5. retirar Cranelift del camino de producción cuando los backends Aflyx cumplan paridad, estabilidad y rendimiento;
6. conservar Cranelift/LLVM como referencias opcionales de pruebas si aportan valor.

El primer hito de ejecutables nativos puede usar Cranelift AOT; eso no se debe presentar como backend de máquina propio terminado. El hito de backend propio exige emitir instrucciones y objetos sin delegar la selección/emisión de instrucciones a Cranelift o LLVM.

---

## 2. Estado real auditado por bloques

Los estados siguientes describen el código y la evidencia vigentes. S1 quedó cerrada e integrada en `970697ebeb88bdfa9623f194c593f28a6afbc483`; CI #880 validó el HEAD de PR #11 y CI #881 validó el merge en `main`. La rama `work/b09-foundation` es posterior y no queda validada por esos runs.

| ID | Bloque | Estado real | Resultado pendiente para cierre |
|---|---|---|---|
| B00 | Arquitectura y especificación | PARCIAL | Resolver contradicciones históricas y mantener este roadmap como única fuente de alcance/estado. |
| B01 | Lexer, parser y AST | PARCIAL | SourceMap configurable, lexer XID/NFC, CST lossless/estructural, proyección gramatical AST, recuperación de delimitadores, adaptadores FileId, UTS #39 consultivo y formatter conservador ya incorporados; siguen abiertos el parser/CST completo independiente del AST, migración total de diagnósticos, cobertura golden/fuzz exhaustiva y aceptación integrada. Estado detallado: [docs/21_B01_IMPLEMENTATION_STATUS.md](21_B01_IMPLEMENTATION_STATUS.md); investigación: [docs/22_B01_FRONTEND_RESEARCH_AND_EXECUTION.md](22_B01_FRONTEND_RESEARCH_AND_EXECUTION.md). |
| B02 | Símbolos, scopes y tipos | PARCIAL | Tipos algebraicos, genéricos, traits, inferencia y reglas de coerción completas. |
| B03 | CFG y análisis de flujo | PARCIAL | Integrar y validar todos los análisis; no confundirlo con ownership. |
| B04 | HIR y módulos | PARCIAL | Módulos ejecutables, imports, interfaces y resolución reproducible. |
| B05 | MIR/SSA y verificador | PARCIAL (base S1 validada) | Ownership/memoria/efectos avanzados y garantías estructurales completas. |
| B06 | Checker matemático/contratos | EXPERIMENTAL | Aritmética sound, invariantes de bucle, contraejemplos y certificados/kernel de confianza según niveles. |
| B07 | S1 numérica y runtime | VALIDADO / CERRADO | S1.01–S1.13 y S1.18 cerrados en merge `970697e`; 680 tests y CI #880/#881 verdes en Linux y Android ARM64/Bionic. AOT/ABI/backend permanecen en B09. |
| B08 | Runtime general y memoria | PARCIAL | Ownership, borrowing, lifetimes, destrucción, colecciones y recursos. |
| B09 | Backend AOT y codegen | PARCIAL / EXPERIMENTAL | TargetSpec, LIR verificada, selección y encoder x86-64/AArch64 para subset entero/bool; ABI escalar GPR/stack, calls locales, frames, spills/reloads, block params con edge stubs y parallel copies cycle-safe, ELF64 ET_REL, Clang linker driver y ejecución Linux. CI #1032 valida 780 tests, critical-edge tests y smoke SSA/loop; el objeto x86-64 se inspecciona con readelf/objdump. Pendientes: ABI general, relocations externas, runtime, linker Aflyx, ejecución Termux/Bionic, DWARF/unwind y pruebas diferenciales completas. |
| B10 | CLI/toolchain | PARCIAL | `check/run/verify/vc` y `obj` experimental; faltan build/link/run nativo, test/fmt/clean y target/config completos. |
| B11 | Biblioteca estándar | NO INICIADO como biblioteca de producto | I/O, archivos, procesos, colecciones, texto, errores, tiempo, filesystem y test API estables. |
| B12 | Módulos, paquetes y dependencias | NO INICIADO | Gestor de paquetes, lockfile, resolución, caché y distribución. |
| B13 | Tests, fuzzing y calidad | PARCIAL | Suite completa, property tests, fuzz, diferencial, regresiones y CI verde sobre HEAD final. |
| B14 | Optimizador | NO INICIADO como optimizador de producto | Pases MIR O1/O2/O3/Os/Oz, preservación semántica y benchmarks. |
| B15 | Ownership y seguridad | NO INICIADO como sistema completo | Borrow checker, lifetimes, aliasing, FFI segura y ausencia de data races seguras. |
| B16 | Efectos y errores | PARCIAL | Efectos completos, capacidades, propagación y errores de librería/runtime. |
| B17 | Concurrencia y async | NO INICIADO como runtime completo | Tareas estructuradas, cancelación, canales, sincronización y modelo de memoria. |
| B18 | Matemática/ciencia/IA | EXPERIMENTAL por módulos | Integración fuente, storage/runtime, kernels, AD tensorial y ecosistema. |
| B19 | UI/UX, gráficos y multimedia | ESPECIFICADO / PARCIAL por prototipos | UI-IR, runtime, renderers, accesibilidad y tooling. |
| B20 | IDE, LSP y debugger | NO INICIADO como producto | `aide` TUI, LSP, debugger, profiler y experiencia integrada. |
| B21 | Targets multiplataforma | PARCIAL | Linux y Android ejecutables reales; luego Windows/macOS/iOS/Web según gates. |
| B22 | Auto-hospedaje | NO INICIADO | Compilador Aflyx escrito en Aflyx y bootstrap reproducible. |
| B23 | Ecosistema y madurez | NO INICIADO | Documentación, estabilidad, versionado, seguridad de cadena de suministro y comunidad. |

### 2.3 Estado por subbloque (auditoría de código, no promesa)

| Bloque | Subbloque | Estado real | Evidencia / límite |
|---|---|---|---|
| B01.1 | Diseño normativo | CERRADO DOCUMENTALMENTE | Especificación maestra, decisiones arquitectónicas y gramática normativa enlazadas; cualquier divergencia del parser debe resolverse contra esta autoridad. |
| B01.2 | Modelo de fuentes, spans y Unicode | PARCIAL | SourceMap/FileId/FileSpan, coordenadas byte/scalar/UTF-16/grapheme/display, SourceMapConfig y tablas Unicode 18.0.0 uniformes con aserciones de compilación. |
| B01.3 | Lexer y tokens | PARCIAL | XID/NFC, límites, warnings UTS #39, mappings raw/cooked de strings y NFC/source-grapheme; faltan mappings de transformaciones numéricas y fixtures exhaustivos. |
| B01.4 | CST, parser y AST | PARCIAL | CST lossless/estructural, proyección gramatical del AST actual, módulos/funciones/tipos/efectos/contratos/cláusulas numéricas/ramas/sentencias/expresiones y nodos Error. Falta CST gramatical independiente del AST y completar recuperación contra todo el corpus normativo. |
| B01.5 | Diagnósticos | PARCIAL | SourceDiagnostic/FileId, severidad, labels, ayuda, códigos E0101–E0105/SEC0001–SEC0006 y categorías LEX/LAY/PAR; los emisores lexer/parser/layout ya transportan códigos en el diagnóstico desde su fase de origen; quedan emisores legacy ajenos al frontend y completar asignación explícita de código en cada callsite. |
| B01.6 | Formatter | PARCIAL | Formatter token-aware, comentarios/literales conservados, espacios/operadores/indentación/line endings y pruebas de idempotencia; falta impresión por nodo CST y corpus de estilo completo. |
| B01.7 | Hardening y corpus | PARCIAL | Corpus deterministas CST (512), parser (512) y formatter (256), límites de profundidad/diagnósticos y preservación lossless; se añadió un target cargo-fuzz aislado con seeds; faltan campañas ejecutadas/reproducibles, property testing dedicado y golden snapshots por producción. |
| B01.8 | Integración y aceptación | PARCIAL | FrontendService unificado con un único lexing por buffer, parser sobre `SyntaxDocument::parser_tokens`, diagnósticos FileId y CLI check/expr/format conectado; falta integrar compilador/IDE, cerrar B01.2–B01.7 y ejecutar una sola validación consolidada sobre SHA inmutable. |
| B02 | Resolución de nombres/SymbolId/scopes | PARCIAL | Migración principal a `SymbolId` integrada y validada en PR #15/CI #950 y CI #951; quedan módulos, namespaces, visibilidad avanzada y genéricos. `dataflow::analyze` conserva una API name-keyed histórica; el pipeline usa variantes por símbolo. |
| B02 | Tipos primitivos y numéricos | PARCIAL (S1 numérica validada) | Tipos algebraicos, genéricos, traits, inferencia y reglas de coerción completas. |
| B02 | Struct/enum/traits/generics/closures | NO INICIADO | No existe soporte completo integrado. |
| B02 | Inferencia y conversiones | PARCIAL | Inferencia local y matriz numérica en desarrollo; faltan reglas completas. |
| B03 | CFG, dominadores y alcanzabilidad | PARCIAL | Implementados en subconjunto actual; no constituyen prueba formal. |
| B03 | Liveness/reaching definitions | PARCIAL | Módulo dataflow existente; integración y cobertura total pendientes. |
| B03 | Inicialización definida y aristas factibles | PARCIAL | Análisis con SymbolId presente; validación integral pendiente. |
| B03 | Invariantes/terminación de bucles | NO INICIADO | No hay análisis completo de invariantes ni prueba de terminación. |
| B04 | HIR y lowering tipado | PARCIAL | Lowering y verificador existentes; módulos ejecutables incompletos. |
| B05 | MIR/CFG/SSA | PARCIAL (base S1 validada) | IR y verificador S1 validados; memoria/ownership/efectos avanzados y ampliaciones posteriores pendientes. |
| B05 | Verificador MIR adversarial | PARCIAL | Invariantes estructurales; falta cubrir memoria/ownership/efectos completos. |
| B15 | Ownership y moves | NO INICIADO | Sin borrow checker de producto. |
| B15 | Borrowing, lifetimes y escape | NO INICIADO | Sin garantías de vida/aliasing. |
| B15 | Destrucción/RAII/recursos | NO INICIADO | Runtime general incompleto. |
| B15 | FFI segura y frontera unsafe | NO INICIADO | ABI/ownership aún sin implementar. |
| B06 | requiere/garantiza parseados y tipados | PARCIAL | Se preservan en HIR/MIR; obligatoriedad y prueba general no existen. |
| B06 | Generación de VCs | EXPERIMENTAL | Rutas acíclicas y abstracción limitada. |
| B06 | SAT proposicional | PARCIAL | Solver SAT básico; no es SMT aritmético. |
| B06 | DBM y congruencias | EXPERIMENTAL | Análisis integrados parcialmente; soundness/cobertura en validación. |
| B06 | SMT aritmético/certificados/kernel | NO INICIADO | No hay solver aritmético completo ni kernel de certificados. |
| B07 | Runtime numérico e intérprete MIR | VALIDADO en alcance S1 | 680 tests pasan en CI #880/#881; runtime general y garantías fuera del alcance S1 siguen pendientes. |
| B07 | Contratos numéricos desde sintaxis fuente | VALIDADO en alcance S1 | Contratos/políticas S1 integrados y probados; teorías avanzadas del checker permanecen parciales. |
| B09 | Backend AOT y runtime ABI | PARCIAL | ELF64 ET_REL y ejecutable Linux x86-64 para subset escalar; ABI local integer/bool con stack args y edge-copy lowering; sin relocations externas, runtime ABI general ni ejecución Android/Bionic. |
| B08 | Runtime general, I/O y procesos | NO INICIADO | No hay stdlib de producto para programas generales. |
| B10 | CLI check/vc/verify/run | PARCIAL | check/verify/vc y run con intérprete MIR experimental; obj/build generan ELF para el subset y build enlaza/ejecuta smoke Linux; runtime/argv/env/I/O y target Android ejecutable pendientes. |
| B10 | CLI obj | EXPERIMENTAL | `aflyx obj` genera ELF64 ET_REL sólo para funciones leaf; build/link/fmt/test/new siguen pendientes. |
| B11 | Core/prelude/colecciones/texto/archivos | NO INICIADO como stdlib de producto | No hay API estándar estable y completa. |
| B12 | Módulos/paquetes/lockfile/registry | NO INICIADO | Sin gestor reproducible de paquetes. |
| B13 | Tests unitarios/integración | PARCIAL | 680 tests validados en CI #880/#881; fuzz/property/diferencial como gates integrales siguen pendientes. |
| B13 | Property/fuzz/diferencial/compile-fail | NO INICIADO como gate integral | No existe corpus completo y automatizado. |
| B06 | Checker matemático avanzado | EXPERIMENTAL | VCs/DBM/congruencias parciales; UNKNOWN conservador. |
| B14 | Optimizador MIR | NO INICIADO | No hay pases de producto con preservación probada. |
| B16 | Efectos necesita/falla | PARCIAL | Efectos declarativos y chequeo básico; capacidades de runtime pendientes. |
| B17 | Concurrencia/async | NO INICIADO | Sin runtime de tareas estructuradas. |
| B18 | Matemática/ciencia/IA | EXPERIMENTAL | Módulos Rust internos; no equivale a integración fuente/runtime tensorial. |
| B19 | UI/gráficos/multimedia | ESPECIFICADO / PARCIAL | Requisitos documentados; UI-IR y renderers no cerrados. |
| B20 | IDE/LSP/debugger/profiler | NO INICIADO como producto | No hay aide usable. |
| B21 | Linux x86_64 | PARCIAL | Release compiler/CLI smoke y ELF leaf experimental; no genera ejecutables Aflyx generales. |
| B21 | Android ARM64/Bionic | PARCIAL | Cross-check del compilador y generación ELF leaf AArch64 experimental; no prueba ejecución nativa Termux. |
| B21 | Windows/macOS/Web/iOS | NO INICIADO | Sin toolchain/runtime/ejecución validados. |
| B22 | Auto-hospedaje/bootstrap | NO INICIADO | El compilador sigue escrito en Rust. |
| B23 | Releases/compatibilidad/seguridad supply-chain | NO INICIADO | Sin producto estable ni proceso de release. |
| B18 | Unidades/dimensiones y análisis dimensional | ESPECIFICADO / NO IMPLEMENTADO | Arquitectura documentada; sin tipos/unidades integrados en frontend. |
| B18 | Simbólica/CAS y álgebra | NO INICIADO | Sin motor simbólico integrado. |
| B18 | Física, métodos numéricos y tolerancias | PARCIAL en runtime interno | Sin biblioteca pública Aflyx ni contratos científicos end-to-end. |
| B18 | Tensores, autodiferenciación y entrenamiento IA | NO INICIADO como lenguaje/runtime | Sin tensor IR, autograd ni pipeline de entrenamiento integrado. |
| B18 | GPU/CUDA y aceleradores | NO INICIADO | Sin backend GPU Aflyx ni runtime de dispatch. |
| B19 | UI declarativa, estado y eventos | ESPECIFICADO / NO IMPLEMENTADO | Sin UI-IR ejecutable ni runtime de eventos. |
| B19 | Layout, accesibilidad y temas | NO INICIADO | Sin toolkit estable. |
| B19 | 2D/3D, imagen, audio y vídeo | NO INICIADO | Sin renderers ni pipeline multimedia. |
| B20 | LSP, navegación y refactor | NO INICIADO como producto | No hay servidor LSP usable. |
| B20 | Debugger, profiler y trazas | NO INICIADO | Sin integración runtime/IDE. |
| B23 | Registry, firma y supply-chain | NO INICIADO | Sin registry, firma de paquetes ni política de vulnerabilidades. |



### Auditoría de madurez de HIR, MIR y LIR

La evaluación técnica y las brechas de diseño están desarrolladas en [docs/13_IR_ARCHITECTURE.md](13_IR_ARCHITECTURE.md). Conclusión vigente: HIR y MIR son bases funcionales para el subconjunto actual, pero todavía no cubren la semántica general de Aflyx; la LIR actual es una traducción casi isomórfica de MIR y aún no es una IR low-level suficientemente diferenciada para un backend general.

- B04/HIR: tipos algebraicos, genéricos, módulos, nodos estables/internados y lowering completo pendientes.
- B05/MIR: place/projection, moves, borrowing/loans, drops/storage, memoria agregada, calls con control de errores/unwind y operaciones atómicas pendientes; no afirmar borrow checker.
- B09/LIR: ya existe LirProgram::verify mediante adaptador exhaustivo al verificador MIR; sigue pendiente reemplazar operadores textuales por opcodes tipados/legalizables, definir memoria/layout/calls/control explícitos y separar LIR neutral de machine IR.
- THIR no se añadirá por imitación: su arquitectura/aceptación está en `docs/19_CANONICAL_TYPES_AND_THIR.md`; se incorporará cuando pattern matching exhaustivo, coerciones, closures, async o desugaring complejo necesiten una frontera tipada intermedia verificable.

### 2.1 Frontend, semántica e IR

- Lexer/parser: existen archivos y gramática funcional para un subconjunto del lenguaje; faltan construcciones de la especificación final. Los tokens matemáticos reconocidos no implican que tengan gramática o semántica fuente.
- Símbolos y semántica: resolución léxica/SymbolId, tipos canónicos y primer `TypeckResults` por body desde HIR con verifier independiente; la migración principal del checker, inferencia de retornos, efectos y propiedad de parámetros CFG a `SymbolId` está integrada y validada en PR #15/CI #950/#951. Siguen faltando IDs de expresión almacenados en HIR, emisión directa de resultados Typeck, ajustes/coerciones, estados de tipo Error/Infer/Dynamic y tipos compuestos.
- CFG/dataflow: CFG, dominadores, liveness, reaching definitions e inicialización definida existen parcialmente; no prueban ownership ni ausencia de data races.
- HIR: lowering y verificador estructural/semántico existen; resolución y ejecución integral de módulos faltan.
- MIR/SSA: MIR tipada, lowering HIR→MIR, CFG explícito, parámetros de bloque SSA y verificador existen en el alcance S1 validado; el intérprete MIR pasa CI #880/#881, pero no equivale a AOT. LIR posterior incorpora verify semántico antes de selección.
- CLI: `check`, `vc`, `verify` y `run` tienen alcance parcial/experimental. `run` actual usa intérprete MIR; no es prueba de compilación nativa. `obj` emite ELF64 ET_REL para un subconjunto leaf experimental; `build`, enlace, runtime y `emit-obj` general siguen pendientes.

### 2.2 Checker y verificación

Existe análisis de intervalos, DBM/cotas de diferencias, congruencias y SAT proposicional; hay generación de VCs y descarga conservadora para casos proposicionales. No equivale a SMT aritmético completo, prueba formal general ni kernel de confianza.

Estados de resultado obligatorios: PROBADO, REFUTADO, DESCONOCIDO y ERROR. Los ciclos sin invariantes, las llamadas opacas y teorías no soportadas permanecen DESCONOCIDO. Ninguna optimización puede usar DESCONOCIDO como prueba.

---

## 3. S1 — fundamentos numéricos, contratos y ejecución

**Estado actual: VALIDADO / CERRADA en merge `970697ebeb88bdfa9623f194c593f28a6afbc483` (CI #880 y #881 SUCCESS; 680 tests).**
**Evidencia:** todos los gates S1 de formato, Clippy estricto, compilación de test targets, suite completa, release, CLI smoke, diff y cross-check Android ARM64/Bionic pasan sobre el mismo SHA. AOT, ABI nativa y backend de máquina siguen fuera del alcance S1 y pertenecen a B09.

### 3.1 Alcance obligatorio de S1

S1 incluye todo el camino numérico de Aflyx: literal fuente → tipo → contrato → HIR → MIR → runtime → salida observable. No basta con tener tipos declarados o operaciones en Rust aisladas.

| Subbloque | Alcance que debe quedar completo | Estado actual |
|---|---|---|
| S1.01 Catálogo numérico | Una única fuente de verdad de tipos, rangos, promociones, operadores y conversiones consumida por frontend, HIR, MIR y runtime; el backend la consumirá en B09. | VALIDADO — CI #880/#881 |
| S1.02 Enteros fijos | I8/16/32/64/128 y U8/16/32/64/128; límites, signedness, checked/wrapping/saturating/trap, división, shifts, bitwise, conversiones. | VALIDADO — CI #880/#881 |
| S1.03 BigInt | Precisión arbitraria, parseo radix, operaciones, límites de recursos, conversiones y errores. | VALIDADO — CI #880/#881 |
| S1.04 Racionales | Numerador/denominador arbitrarios normalizados, operaciones exactas, potencias, comparación, redondeos y conversión. El HEAD contiene una sola definición pública Rational en src/numeric_runtime.rs; no hay módulo racional paralelo. | VALIDADO — CI #880/#881 |
| S1.05 Decimal32/64 | Formatos acotados, precisión/exponente, rounding modes, contexto, flags, traps, parseo y conformidad. | VALIDADO — CI #880/#881 |
| S1.06 IEEE F16/BF16/F32/F64 | Representación exacta, NaN/Inf, signed zero, subnormales, operaciones, conversión, redondeo y flags. | VALIDADO — CI #880/#881 |
| S1.07 Complejos C64/C128 | Operaciones, funciones elementales, ramas, singularidades, conversiones y casos no finitos; acumulación ampliada en funciones trascendentes. | VALIDADO — CI #880/#881 |
| S1.08 Intervalos | Extremos abiertos/cerrados, vacío, infinito, decoraciones, outward rounding, constructores fuente y contención comprobada con racionales exactos. ln usa una cota deliberadamente amplia porque libm no garantiza redondeo correcto. | VALIDADO — CI #880/#881 |
| S1.09 Cuantizados | QInt4/QInt8/QUInt8, escala, zero-point, saturación, acumulación i64, requantización exacta y dot product. | VALIDADO — CI #880/#881 |
| S1.10 Promociones/conversiones | Matriz tipo×tipo completa; exacta/checked/rounded/lossy; NaN/Inf, overflow, subnormales y rechazos explícitos. | VALIDADO — CI #880/#881 |
| S1.11 Contratos | Sintaxis fuente para overflow, división, redondeo, precisión, finitud, rangos, traps y cotas de error; las políticas no aplicables y los result_type incompatibles fallan explícitamente. | VALIDADO — CI #880/#881 |
| S1.12 Operadores | Matriz tipo×operador integrada de forma coherente en semantic, HIR, MIR e intérprete; backend se integra en B09. | VALIDADO — CI #880/#881 |
| S1.13 Runtime MIR | Ejecutar funciones, llamadas, CFG/SSA y contratos con límites de pasos, profundidad, bits numéricos agregados y memoria estimada. | VALIDADO — CI #880/#881 |
| S1.14 Runtime ABI | ABI versionada para helpers usados por AOT. No es requisito del intérprete MIR de S1; se define junto al backend y codegen en B09. | DIFERIDO A B09; FUERA DEL GATE S1 |
| S1.15 Codegen AOT | Fuera de S1; pertenece a B09. MIR verificada→LIR→objeto→linker→ejecutable. | PARCIAL/EXPERIMENTAL en B09; sin ejecutable general |
| S1.16 Backend propio | Fuera de S1; pertenece a B09. Modelo de instrucciones, selección, registros, stack/frame, ABI, relocations y emisión ELF por Aflyx. | PARCIAL en B09.1–B09.6; sin ABI general/linker |
| S1.17 Diferencial | Fuera de S1; pertenece a B09/B13. Comparación intérprete MIR↔ejecutable nativo. | NO INICIADO |
| S1.18 Validación | Unit/property/fuzz, pipeline fuente→MIR, CI Linux y cross-check Android del compilador/intérprete. La ejecución nativa de programas pertenece a B09/B21. | VALIDADO — CI #880/#881 |

### 3.2 Definición exacta de terminado S1

S1 solo se declara CERRADA cuando se cumplen todos estos gates:

1. Cada dominio anunciado tiene representación, constructores fuente, operadores permitidos, conversiones, errores y reglas documentadas.
2. La matriz de conversión se prueba para todas las parejas admitidas y rechaza explícitamente las no admitidas.
3. No existe política de NumericContract que se acepte pero se ignore. Las políticas no aplicables producen error.
4. Sintaxis Aflyx permite declarar/seleccionar las políticas obligatorias; no basta con API Rust interna.
5. Decimal32/64 pasa vectores de conformidad de formato y flags.
6. IEEE pasa vectores de redondeo, overflow/underflow, signed zero, NaN/Inf y subnormales.
7. Intervalos demuestran inclusión outward; una cota amplia puede ser sound, pero no se llama precisa ni certificada sin prueba.
8. Cuantizados pasan pruebas de escalas, zero-points, overflow, acumulación, saturación y requantización contra referencia independiente.
9. Checker y contratos conservan soundness; UNKNOWN no elimina checks.
10. El pipeline fuente→AST→símbolos/semántica→HIR→MIR→intérprete ejecuta todo el corpus numérico con valores, errores y flags esperados.
11. La matriz tipo×operador se aplica de forma coherente en semantic, HIR, MIR e intérprete; cada combinación admitida y rechazada tiene pruebas.
12. El verificador MIR rechaza operaciones mal tipadas, contratos ausentes/incompatibles y valores fuera de las invariantes antes de ejecutar.
13. Unit, integración, compile-fail, property y fuzz pertinentes pasan; las pruebas diferenciales numéricas usan referencias independientes.
14. El intérprete respeta límites de pasos, profundidad, bits numéricos agregados y memoria estimada; documenta qué memoria se contabiliza y propaga errores/flags sin pérdida.
15. Formato, Clippy estricto, tests completos, release build, CLI smoke, diff check y CI pasan sobre el SHA final.
16. Se documentan precisión, límites, algoritmos, garantías y casos no soportados. La ejecución de binarios nativos, equivalencia nativa y backend de máquina se cierran en B09/B13/B21, no se usan para fingir que S1 está terminada.

### 3.3 Orden determinista para cerrar S1

- S1-A: aplicar formato exacto, corregir Clippy y errores de compilación sin cambiar semántica.
- S1-B: ejecutar la suite completa; clasificar y corregir cada fallo. Prohibido borrar, ignorar o rebajar tests para conseguir verde.
- S1-C: cerrar operaciones, conversiones, límites y errores dominio por dominio; añadir pruebas de propiedades y referencias independientes.
- S1-D: terminar sintaxis fuente para políticas NumericContract y demostrar que cada política se aplica.
- S1-E: validar el intérprete MIR y fijar un corpus dorado reproducible.
- S1-F: cerrar la integración del intérprete MIR: contratos, errores, flags Decimal/IEEE, presupuestos de pasos/profundidad/bits/memoria y trazabilidad de spans.
- S1-G: construir corpus dorado de cada dominio, operador, conversión y política; agregar vectores de referencia independiente.
- S1-H: ejecutar property/fuzz y differential tests entre implementaciones de referencia cuando existan; documentar límites conservadores.
- S1-I: verificar compatibilidad del subsistema numérico con Linux y Android ARM64/Bionic a nivel de compilación del compilador/intérprete; no afirmar ejecución nativa de programas Aflyx.
- S1-J: revisar diff, documentación y regresiones históricas #830/#838/#864/#865; lanzar una única validación integral sobre el SHA candidato.
- S1-K: registrar SHA, toolchain, targets, conteos y resultados. Cualquier gate S1 abierto mantiene S1 abierta.
- S1-L: después de cerrar S1, iniciar B09 AOT como bloque independiente y obligatorio para el MVP compilado; no mezclar codegen con el cierre numérico.

El backend final de Aflyx es propio y escrito en Rust. Cranelift puede usarse temporalmente para obtener una primera ruta AOT y como referencia diferencial, pero no cuenta como backend Aflyx terminado. La generación de código máquina se implementa en B09, con su propio gate de cierre; no forma parte del cierre de S1 numérica.

---

### 3.4 Auditoría técnica por dominio numérico

Estado del candidato validado `work/congruence-analysis` en `a351de9` (CI #876 SUCCESS):

- **Enteros fijos:** I8–I128/U8–U128, rangos, overflow checked/wrapping/saturating, división, shifts y bitwise; pruebas de límites y comparación diferencial contra BigInt.
- **BigInt:** aritmética arbitraria, literales radix, preflight y presupuesto de bits para limitar crecimiento y consumo.
- **Racionales:** una única definición pública Rational en src/numeric_runtime.rs; operaciones exactas y normalizadas. La auditoría del árbol no encontró un segundo módulo/representación racional.
- **Decimal32/64:** contextos diferenciados (Decimal64 precisión 16), redondeo, flags, traps y pruebas de potencias, floor/remainder y conversiones.
- **IEEE binary16/32/64 y BF16:** formatos, conversión, directed rounding, NaN/Inf, signed zero, subnormales y flags; corpus dorado y pruebas de empates.
- **Complejos:** C64/C128, operaciones y funciones elementales; el lowering de trascendentes respeta acumulacion más amplia y tiene una prueba que distingue C64 de C128.
- **Intervalos:** Interval32/64 con extremos abiertos/cerrados, vacío, infinito y decoraciones; constructores fuente de dos o cuatro argumentos; aritmética outward con pruebas contra racionales exactos. ln conserva soundness con una cota amplia (-∞,+∞) porque libm no promete redondeo correcto; no se presenta como cota precisa.
- **Cuantizados:** QInt4/QInt8/QUInt8, scale/zero-point por tensor, validación de metadatos, acumulación i64, dot product y requantización racional exacta con saturación explícita.
- **Conversiones:** clasificador central de conversiones y pruebas de concordancia entre clasificación y runtime; las conversiones no admitidas fallan explícitamente.
- **NumericContract:** overflow, rounding, division, acumulación, rango entero, cotas de error, escala/zero-point de salida, finitud y traps. No se aceptan fallbacks silenciosos; result_type incompatible y cotas no demostrables producen error explícito.
- **Operadores:** matriz tipo×operador probada contra la implementación runtime; operaciones no admitidas se rechazan.
- **Intérprete MIR:** funciones, llamadas, CFG/SSA, errores y contratos con límites de pasos, profundidad y presupuesto numérico; no equivale a AOT.
- **Runtime ABI:** no existe todavía una ABI estable para helpers nativos. Se difiere a B09, junto con codegen AOT; no bloquea el gate del intérprete MIR de S1.
- **Codegen:** no hay AOT funcional ni backend propio. MIR→LIR→ELF y ejecución nativa se cierran en B09/B13/B21.

### 3.5 Evidencia CI y estado del candidato

- **CI final S1:** [run #876 — SUCCESS](https://github.com/anyelolordmerab-maker/AflyxProg/actions/runs/51834727939), SHA exacto `a351de9ac42d0725dc743b03888350385ebcd02f`.
- **Linux x86_64:** `cargo fmt --all -- --check`, Clippy `-D warnings`, compilación de todos los test targets, suite completa, release build, CLI smoke (`--version` y `check examples/hello.aflyx`), artefacto y `git diff --check`: SUCCESS.
- **Suite:** 680 tests en total; 365 tests de biblioteca y 315 tests de integración/CLI/propiedades, 0 fallos.
- **Android ARM64/Bionic:** `cargo check --target aarch64-linux-android --locked`: SUCCESS. Esto demuestra compilación cruzada del compilador/intérprete; no demuestra ejecución nativa de programas Aflyx en Termux.
- Los runs #869–#875 fueron validaciones intermedias que identificaron y corrigieron formato, un accessor de cuantización, el presupuesto de memoria, la API del lowering en el test de fuzz, los contratos de expresiones de postcondición, fixtures con nombres reservados y casts redundantes. No son la evidencia final; #876 valida el SHA definitivo indicado.
- Los runs #864–#868 y #838 quedan como historial de depuración/regresión. El resultado verde #876 sobreescribe cualquier estado pendiente de esos snapshots.
- El workflow ejecutó gates independientes sin `[skip ci]`; el resultado final cubre el mismo SHA en Linux y Android.
- **Estado:** S1.01–S1.13 y S1.18 VALIDADO/CERRADO. S1.14–S1.17 continúan diferidos a B09/B13/B21 según su alcance explícito.

#### Regresiones históricas que permanecen en el corpus

- **#830:** 11 fallos unitarios, 2 fallos de contratos y 1 fallo semántico. Incluyeron overflow/rango, literales radix, ramas/loops MIR, Decimal, intervalos, cuantización y precisión de acumulación. Se conservan como regresiones históricas, no como afirmación de fallos actuales.
- Los dos fallos de contratos de #830 usaban y, reservado como operador lógico; los fixtures actuales usan z. La prueba semántica esperaba dos diagnósticos y obtuvo uno; el estado posterior queda cubierto por el CI verde #868.
- **#864:** Decimal64 heredaba precisión 7 en vez de 16; el test de rangos negativos y el test diferencial U8 estaban mal planteados. No se cambió el runtime para satisfacer expectativas incorrectas.
- **#865:** -5 - (-2) debía dar -3 en el fixture original, pero tras el cambio de operandos a -5 - 2 la expectativa correcta era -7; el test U8 debía comprobar overflow contra BigInt.

## 4. Bloques de lenguaje necesarios para que Aflyx sea un lenguaje funcional

Estos bloques no son extras: sin ellos Aflyx puede ser un prototipo de compilador, pero no un lenguaje generalista utilizable.

### B01 — Frontend y gramática completa
Subbloques:
- lexer con Unicode, spans, comentarios, escapes, literales y errores recuperables;
- parser con precedencia, asociatividad, recuperación y múltiples diagnósticos;
- AST completo y versionado;
- formatter canónico y parser/formatter idempotentes;
- corpus de sintaxis válida, inválida y adversarial.
Cierre: gramática publicada, sin panic por entrada de usuario, diagnósticos estables y round-trip formatter.

### B02 — Tipos y semántica
Subbloques:
- tipos primitivos y numéricos;
- arrays, slices, strings, bytes y colecciones;
- tuplas, structs, enums/variantes y pattern matching;
- funciones, closures y funciones de orden superior;
- genéricos, traits/interfaces y restricciones;
- inferencia local, conversiones explícitas y aliases;
- módulos, visibilidad y reglas de inicialización.
Cierre: cada construcción tiene semántica, errores estáticos, lowering y tests fuente→runtime.

### B03 — Control de flujo y análisis
Subbloques:
- ramas, loops, break/continue, return;
- pattern matching exhaustivo;
- CFG, dominadores, liveness, reaching definitions;
- inicialización definida, unreachable y retornos;
- propagación de constantes y hechos de flujo.
Cierre: todos los caminos tienen retorno correcto y análisis coherentes con MIR.

### B04 — HIR y resolución de módulos
Subbloques:
- HIR tipada, procedencia de fuente y lowering de construcciones semánticas;
- resolución de módulos, imports, visibilidad e interfaces.
Cierre: módulos reproducibles y HIR coherente con la semántica y los tipos resueltos.

### B05 — MIR/SSA y verificador
Subbloques:
- MIR tipada con CFG explícito, SSA y parámetros de bloque;
- operaciones de memoria, llamadas, errores, efectos y procedencia;
- verificador de tipos, dominancia, terminadores, valores e invariantes;
- serialización/debug dump versionado para tests.
Cierre: toda MIR aceptada satisface invariantes; MIR inválida se rechaza antes de ejecutar o codegen.

### B15 — Memoria, ownership y seguridad
Subbloques:
- modelo de valores, copia/move y destrucción;
- ownership y borrowing compartido/mutable;
- lifetimes y análisis de escape;
- colecciones y slices seguros;
- RAII/destructores y recursos;
- atomics y modelo de memoria;
- FFI con contratos de ownership/ABI;
- frontera unsafe explícita, aislada y auditada si se necesita.
Cierre: tests compile-fail de use-after-free, double-free, aliasing mutable y data races; garantías limitadas a código safe.

### B16 — Errores, efectos y capacidades
Subbloques:
- Option/Result y errores algebraicos;
- propagación de errores y conversión;
- panic/trap claramente separado;
- efectos `necesita` y errores `falla`;
- capacidades Fs/Net/Clock/Process/etc.;
- pureza, mutación y efectos de llamadas;
- contratos de intrínsecas y FFI.
Cierre: efectos comprobados en toda llamada; no hay permisos implícitos o errores silenciosos.

### B08 — Runtime general
Subbloques:
- strings/bytes y memoria;
- allocator y recursos;
- colecciones;
- I/O, archivos, stdin/stdout/stderr;
- argumentos de proceso, entorno y exit codes;
- filesystem, tiempo, aleatoriedad y procesos;
- panic/error reporting;
- ABI estable y helpers numéricos.
Cierre: programas de ejemplo reales pueden ejecutarse sin depender de un intérprete experimental.

### B09 — Backend AOT y linker

**Estado global:** PARCIAL / EXPERIMENTAL. PR #16 implementa selección y emisión propia x86-64/AArch64 para un subset escalar, ABI GPR/stack, calls locales, spills, block params/parallel copies, ELF64, Clang linker driver y ejecución Linux x86-64. CI #1025 valida el SHA indicado arriba; no demuestra ABI general ni ejecución Android.

Subbloques canónicos (ocho):

1. **Target description, data layout y ABI.** Arquitectura, OS, triple, formato de objeto, endianness, tamaños/alineaciones, calling convention, registros y CPU features. Targets iniciales: x86_64-unknown-linux-gnu / System V AMD64 / ELF64 y aarch64-linux-android / AAPCS64 / ELF64 con API level explícito.
2. **LIR neutral.** IR propia, independiente del target y de proveedores externos; conserva tipos, CFG, parámetros SSA, operaciones numéricas, NumericContract, contratos y spans. Solo acepta MIR verificada y tiene validación estructural propia.
3. **Selección de instrucciones.** Legalización explícita y selección por ISA. Debe preservar overflow, precisión, redondeo, traps y efectos; lo no soportado se rechaza o usa helpers ABI documentados.
4. **Asignación de registros.** Liveness/interference, registros reservados, caller/callee-saved, presión, spill/reload y restricciones de llamadas.
5. **Stack frames, prólogo y epílogo.** Layout de locales/spills/argumentos, alineación, preservación de registros, stack pointer y unwind.
6. **Llamadas, retornos, relocations y object writer.** ABI de argumentos/retornos, símbolos, secciones, relocations, ELF relocatable y codificación de bytes de máquina. El backend propio no delega selección ni emisión a LLVM/Cranelift.
7. **Runtime linking, sysroot y linker driver.** ABI Aflyx versionada, helpers, startup/entrypoint, sysroot y bibliotecas por target; invocación segura del linker externo (LLD/toolchain del target) sin concatenación de shell. Android usa NDK/Bionic, nunca glibc/proot como sustituto.
8. **Debug info y stack traces.** Source maps, líneas/columnas, símbolos, unwind y correspondencia PC→función/fuente; inspección externa y pruebas de fallos reales.

**Lecciones investigadas:** Rattle aporta MIR semántica, obligaciones de prueba y preservación por lowering; Blood separa frontend, ownership/BIR, codegen y linking, aunque su codegen documentado utiliza LLVM; rustc separa MIR y proveedores de codegen y usa bootstrap por etapas; Zig muestra evolución gradual de backends propios por ISA; Go documenta lowering SSA, selección, asignación de registros y emisión específica; Swift conserva semántica en SIL antes de codegen LLVM; CPython sirve como referencia de CFG/bytecode, no como backend AOT; mrustc es un puente bootstrap que emite C y delega codegen a GCC, no un backend de máquina propio. Adoptar principios, no copiar implementaciones ni sobreafirmar garantías.

**Estrategia Aflyx:** TargetSpec y LIR propias; proveedor AOT temporal encapsulado (Cranelift) para referencia ejecutable/diferencial; backend Aflyx AArch64 y x86_64 por subconjuntos explícitos; retirar Cranelift del camino de producción al lograr paridad. LLD/linker del target sigue externo. AArch64 se prioriza por Android/Termux; Linux x86_64 es target de integración.

**Criterios de cierre B09:** ocho subbloques implementados y probados; MIR inválida nunca llega a codegen; LIR/TargetSpec propios; AArch64 y x86_64 seleccionan y codifican instrucciones sin Cranelift/LLVM; allocator, frames, ABI, relocations y ELF validados por herramientas independientes; runtime ABI y linker driver reproducibles y seguros; debug info/stack traces utilizables; corpus diferencial MIR interpreter↔backend sin discrepancias no resueltas en el subconjunto declarado; ejecución real Linux x86_64 y Termux Android ARM64/Bionic; pruebas adversariales/fuzz y gates verdes sobre el SHA exacto. Cross-check Android no sustituye ejecución Termux. Lo no soportado debe fallar explícitamente.

### B10 — Toolchain y CLI
Subbloques:
- `aflyx new`, `check`, `build`, `run`, `test`, `fmt`, `doc`, `clean`;
- perfiles debug/release y flags;
- targets, configuración y toolchain detection;
- caché incremental;
- salida de diagnósticos estructurada;
- códigos de salida y señales correctos.
Cierre: flujos documentados funcionan de principio a fin en proyecto limpio.

### B11 — Biblioteca estándar
Subbloques mínimos:
- core/prelude;
- texto, Unicode y bytes;
- colecciones y algoritmos;
- archivos y streams;
- I/O y procesos;
- errores, resultados y opciones;
- tiempo, reloj y aleatoriedad;
- rutas/filesystem;
- sincronización y tareas;
- test/assert/benchmark.
Cierre: no depender de escribir wrappers ad hoc para tareas comunes.

### B12 — Paquetes y módulos
Subbloques:
- imports locales y públicos;
- resolución de módulos/ciclos;
- paquetes y manifiesto;
- lockfile reproducible;
- versionado semántico;
- registry y fuentes privadas/locales;
- checksum, firma y auditoría de dependencias;
- build graph y caché.
Cierre: crear, importar, versionar y distribuir librerías reproduciblemente.

### B13 — Testing, debugging y tooling
Subbloques:
- unit/integration/golden tests;
- property-based y fuzzing;
- compile-fail tests;
- debugger y stack traces;
- profiler CPU/memoria;
- formatter;
- LSP y editor support;
- docs generator.
Cierre: ciclo profesional de desarrollo y depuración.

---

## 5. Bloques diferenciales y avanzados

Estos bloques hacen a Aflyx más capaz, pero no deben bloquear la primera versión funcional del lenguaje.

### B06 — Checker matemático estilo Rattle (extensión avanzada)
- contratos requiere/garantiza/invariantes;
- refinamientos;
- VCs por caminos;
- aritmética de enteros, bitvectors, rangos, congruencias y floats con teorías explícitas;
- integración SMT opcional;
- contraejemplos;
- certificados y kernel de confianza como etapa superior;
- optimizaciones justificadas por pruebas.
Cierre por niveles: análisis sound básico; luego SMT; luego certificados/kernel. No afirmar prueba formal completa antes del último nivel.

### B14 — Optimizador Aflyx
- O1: CFG, constantes, SCCP, DCE, copy propagation y CSE local.
- O2: GVN, rangos, alias/escape, LICM y eliminación exclusiva de checks PROVEN.
- O3: inlining, especialización, vectorización y optimizaciones guiadas por perfil.
- Os/Oz: tamaño; PGO y caché incremental.
- Mantener perfiles O0/O1/O2/O3/Os/Oz explícitos y reproducibles.
- Eliminar trabajo redundante entre etapas antes de introducir pases costosos; reutilizar artefactos tipados dentro de una misma sesión.
- Medir por separado tiempo de lexer/parser, resolución, semántica, HIR, MIR/verificación, VCs, codegen, linking y ejecución.
- Toda transformación conserva contratos, efectos, spans relevantes y NumericContract; UNKNOWN nunca autoriza eliminar comprobaciones.
- Optimizar código generado por target y dominio, sin degradar exactitud matemática, overflow, redondeo, traps ni límites de recursos.
Cierre: pruebas de preservación/diferencial O0 vs optimizado, benchmarks reproducibles por fase y workload, mediciones de compilación fría/caliente e incrementalidad, y ausencia de regresiones funcionales o de seguridad.

### B17 — Concurrencia y async
- tareas estructuradas y scope;
- async/await y executor;
- cancelación y propagación de fallos;
- canales tipados;
- locks/RWLocks/atomics;
- Send/Sync o propiedades equivalentes;
- modelo de memoria y ausencia de data races en safe.
Cierre: tests deterministas, stress, cancelación, deadlocks documentados y validación de memoria.

### B18.1 — Matemática, ciencia y unidades
- aritmética exacta, conjuntos, lógica y teoría de números;
- álgebra lineal y tensores;
- cálculo numérico y simbólico;
- probabilidad, estadística y optimización;
- unidades/dimensiones SI y contratos de precisión;
- ODE/PDE, simulación y métodos científicos.
Cierre: integración de sintaxis, tipos, runtime, tests de referencia y documentación; los módulos Rust aislados no cuentan como características fuente.

### B18.2 — IA/ML
- Tensor<T, Shape, Layout, Device>;
- inferencia de formas estáticas/dinámicas;
- broadcasting, matmul, conv, reductions, attention;
- autodiferenciación forward/reverse y VJP/JVP;
- datasets, loaders, modelos, capas, pérdidas y optimizadores;
- entrenamiento, evaluación, checkpoints y reproducibilidad;
- cuantización y export/import de modelos;
- CPU primero, GPU después;
- adaptadores Python/NumPy/PyTorch sin copiar APIs enteras.
Cierre: entrenamiento e inferencia reales con pruebas de gradiente, precisión, rendimiento y reproducibilidad. Shape inference no equivale a ejecutar tensores.

### B18.3 — GPU y aceleradores
- interfaz de dispositivos y memoria;
- runtime host/device;
- backend CUDA y kernels;
- después ROCm, Metal, Vulkan/WebGPU según demanda;
- compilación/fat binaries, detección de capacidades y fallback;
- tests de hardware y benchmarks.
Cierre por target independiente; nunca afirmar soporte GPU solo por reconocer el nombre del target.

### B19 — UI/UX y multimedia
- UI-IR y árbol de componentes;
- layout, estilos, temas, estado y eventos;
- accesibilidad y navegación;
- runtime TUI primero;
- renderers desktop/web/mobile;
- 2D/3D, GPU, imágenes, audio, vídeo y animación;
- interoperabilidad y exportación.
Cierre: aplicaciones reales ejecutables con renderers probados y semántica UI documentada.

### B20 — IDE Aflyx
- `aide` TUI nativo Termux;
- proyecto/archivos, terminal, diagnóstico;
- navegación símbolos, formatter y refactors;
- LSP;
- debugger/profiler;
- offline-first y extensiones.
Cierre: editar, compilar, probar y depurar un proyecto sin salir del entorno.

### B21 — Multiplataforma
Orden:
1. Linux x86_64 GNU;
2. Android ARM64/Bionic;
3. Windows 10 x86_64;
4. macOS/Apple Silicon;
5. WebAssembly si la semántica/runtime lo permite;
6. iOS y otras plataformas según toolchain y pruebas.
Windows 7 es experimental hasta prueba real. Cada target necesita ABI, linker, runtime, stdlib y ejecución; cross-compilation aislada no demuestra compatibilidad total.

### B22 — Auto-hospedaje y bootstrap
- subset Aflyx suficiente para escribir frontend/compiler;
- compilador donante Rust compila compilador Aflyx;
- compilador Aflyx compila su propio source;
- bootstrap stage0→stage1→stage2;
- comparación reproducible y auditoría de diferencias.
Cierre: bootstrap repetible, artefactos comparables y proceso documentado.

### B23 — Ecosistema y calidad de producto
- especificación estable y versionado;
- documentación y tutoriales;
- paquetes oficiales;
- política de seguridad y advisories;
- compatibilidad semver;
- benchmarks públicos;
- reproducible builds y supply-chain security;
- comunidad y contribución.
Cierre: releases mantenibles, soporte y migración sin romper usuarios arbitrariamente.

---

## 6. Referencias y qué debe adoptar Aflyx

| Referencia | Fortaleza que se adopta | Lo que Aflyx debe construir además |
|---|---|---|
| Rattle | contratos, VCs, pruebas y optimizaciones justificadas | UX cotidiana, runtime/stdlib/paquetes y targets productivos completos |
| Blood | efectos, errores declarados, ownership/CFG, concurrencia e incrementalidad | especificación estable, ecosistema amplio y validación por target |
| Rust | ownership/borrowing, traits, tipos algebraicos, tooling y seguridad | ergonomía más simple, contratos matemáticos integrados y UI/ciencia de primera clase |
| Python | legibilidad, scripting, ecosistema y productividad | compilación nativa, seguridad estática, tipos/ownership y rendimiento predecible |
| PyTorch | tensores, autograd, modelos, entrenamiento y ecosistema ML | semántica de lenguaje general, runtime y compilación portable, verificación |
| CUDA | modelo explícito de ejecución/dispositivos y kernels especializados | host language general, seguridad, portabilidad y fallback |
| TensorFlow/XLA | IR de grafos, optimización y backends | integración de primera clase en un lenguaje general y semántica clara |
| LLVM/Cranelift | codegen/targets como tecnología de backend | frontend, IR, contratos, optimizador y arquitectura propios de Aflyx |
| Swift/Zig/Go/Haskell/ML | ergonomía, control, concurrencia, pureza, composición y pattern matching | escoger características coherentes, no copiar sintaxis sin semántica |

### 6.1 Investigación actualizada de Rattle y Blood (25-12-2026)

**Rattle (Anthropic):**
- El repositorio público describe una research preview, no mantenida y sin aceptar contribuciones; advierte que no está auditada para producción.
- Su aporte más importante no es solo requires/ensures: formaliza la semántica en MIR, convierte contratos en obligaciones sobre MIR y exige que cada backend demuestre preservación semántica hasta los bytes ejecutables.
- Incluye AnTT como asistente de pruebas, modelo formal de x86/Linux, bootstrap por etapas y backend autoalojado/verificado. La compilación de fuente a MIR sigue siendo parte confiada; la limitación publicada actual es x86-64 Linux y un lenguaje/stdlib incompletos.
- Aflyx debe adoptar semántica formal de MIR, VCs explícitas, un kernel pequeño de confianza por niveles, preservación de optimizaciones/backend y bootstrap reproducible. No debe afirmar equivalencia con la verificación de Rattle sin pruebas equivalentes.

**Blood (Anomaly):**
- La release pública más reciente encontrada es 0.0.23 (25-12-2026 08:48 UTC), todavía pre-alpha y sin garantía de compatibilidad antes de 1.0.
- Desde 0.0.23 añade CLI con salida estilizada y cinco pases idempotentes nativos de rewrite; corrige miscompiles de bucles triangulares, overflow SIMD checked-int en ARM64 con LLVM antiguo, FMA SIMD f16 en wasm32, símbolos move-twin, retornos borrow-free y promoción de vistas; endurece caché/symlinks, dependencias Git y syscalls Android; añade breakpoint debugging de VS Code y mejoras LSP/Neovim. Publica binarios Linux x86_64/ARM64 y macOS ARM64; Windows x86_64 es experimental y pasó cold-bootstrap en CI. Su compilador está escrito en Blood y documenta un pipeline amplio: frontend/resolución; tipos, derives y comptime; ownership/CFG/BIR verification; codegen/emit/LLVM/asm/link; store/query/codec; driver, diagnósticos, lint, LSP y runner.
- El lenguaje documenta efectos needs/fails, ownership por origen de vistas sin sintaxis explícita de lifetimes, tipos lineales, concurrencia estructurada, cancelación, canales/locks/atomics, tests basados en propiedades y model checking. Sigue siendo pre-alpha: no hay compatibilidad antes de 1.0 y sus paquetes criptográficos/TLS no están auditados.
- Su ingeniería incremental (rechequeo de funciones afectadas, test selection y store/query) es una ventaja que Aflyx debe igualar o superar con dependencias explícitas, invalidación correcta y resultados reproducibles.
- Blood ofrece codegen nativo y WebAssembly, rutas LLVM/asm y targets x64/ARM64; Windows x86-64 sigue experimental según su documentación. Las capacidades no implican madurez estable: la release es pre-alpha y el propio proyecto advierte sobre criptografía/TLS no auditadas.

**Ventaja competitiva que Aflyx debe construir, no solo documentar:**
1. Semántica de lenguaje y MIR versionadas y formalmente definidas.
2. Backend propio con pruebas de preservación; proveedor externo solo como puente.
3. Checker escalonado: análisis abstracto sound → SMT aritmético → certificados verificables por kernel.
4. Ownership seguro, efectos/capacidades y concurrencia estructurada integrados en el mismo modelo.
5. Núcleo pequeño y runtime modular, con matemáticas/unidades/tensores/IA/UI como módulos opcionales.
6. Compilación incremental reproducible, package manager, stdlib y tooling de producto.
7. Targets Linux y Android/Bionic probados con ejecución real, no solo cross-compilation.

Fuentes primarias: Rattle repository https://github.com/anthropics/rattle ; Rattle language README https://github.com/anthropics/rattle/blob/main/rattle/README.md ; Rattle bootstrap https://github.com/anthropics/rattle/blob/main/rattle/bootstrap/README.md ; Blood repository https://github.com/anomalyco/blood ; Blood 0.0.23 release https://github.com/anomalyco/blood/releases/tag/v0.0.23 ; Blood compiler pipeline https://github.com/anomalyco/blood/blob/dev/compiler/README.md ; Blood language guide https://github.com/anomalyco/blood/blob/dev/docs/guide/language.md ; Blood ownership guide https://github.com/anomalyco/blood/blob/dev/docs/guide/ownership.md.

Aflyx no será “mejor” por acumular más features. Debe demostrar ventajas medibles: seguridad y diagnósticos, corrección de contratos, tiempo de compilación, rendimiento, uso de memoria, tamaño de binarios, portabilidad y experiencia de desarrollo. Comparaciones deben usar benchmarks equivalentes, versiones fijadas y código reproducible.

---

## 7. Qué falta para que Aflyx haga lo que hace cualquier lenguaje

**Bloqueador para ser un lenguaje compilado utilizable:** cerrar B01–B12 en su versión mínima coherente. En particular, el estado actual carece de compilación nativa AOT completa, runtime/stdlib general, ownership, módulos/paquetes utilizables y tests validados de extremo a extremo.

MVP funcional obligatorio:
- sintaxis y tipos suficientes para programas reales;
- funciones, control de flujo, colecciones y errores;
- módulos/imports;
- runtime seguro;
- backend AOT que emita y enlace ejecutables;
- CLI `new/check/build/run/test/fmt`;
- stdlib mínima de I/O/texto/colecciones/archivos;
- tests y CI verdes en Linux;
- Android Bionic como target validado con ejecución nativa;
- ejemplos no triviales (CLI de archivos, servidor simple si hay red, parser de datos y librería reutilizable).

No se necesita esperar a tener IA, GPU, UI 3D, un solver formal completo o auto-hospedaje para lanzar ese MVP. Esos bloques se construyen después sobre una base estable.

---

## 8. Plan de ejecución determinista y dependencias

No iniciar trabajo avanzado si falta el prerequisito directo. Orden obligatorio:

1. **R0 — saneamiento de rama:** compilar, fmt, Clippy y resolver regresiones existentes sin reducir cobertura.
2. **R1 — cerrar S1 runtime:** dominio por dominio, políticas y contratos desde fuente, corpus y diferencial del intérprete.
3. **R2 — AOT inicial:** interfaz backend Aflyx + Cranelift temporal, runtime ABI, ELF, linker y `build/run`.
4. **R3 — equivalencia y targets:** Linux y Android/Termux Bionic ejecutando binarios reales.
5. **R4 — lenguaje núcleo:** completar tipos, memoria/ownership, errores, módulos, colecciones y control de flujo.
6. **R5 — stdlib y paquetes:** API estable, manifiestos, lockfiles, distribución y proyectos reproducibles.
7. **R6 — tooling:** fmt/test/debugger/LSP y compilación incremental.
8. **R7 — checker completo por niveles:** invariantes, solver aritmético y certificados/kernel.
9. **R8 — optimizador:** O1→O2→O3→Os/Oz con preservación y benchmarks.
10. **R9 — concurrencia y async:** modelo de memoria y runtime.
11. **R10 — backend propio:** AArch64, después x86-64; reemplazar proveedor temporal tras paridad.
12. **R11 — ciencia/IA/UI/multimedia:** integrar cada dominio de extremo a extremo, no solo como módulos Rust.
13. **R12 — multiplataforma adicional:** Windows/macOS/Web/iOS por gates independientes.
14. **R13 — auto-hospedaje y release estable:** bootstrap reproducible y proceso de releases.

Cada bloque produce: especificación cerrada, implementación, tests, documentación, estado real, diff revisado y evidencia. Los bloques no se marcan terminados por promesa ni por código que aún no compila.

---

## 9. Política de validación y evidencia

### 9.1 Gates de código

- rustfmt con versión de toolchain fijada;
- Clippy con warnings como errores;
- unit tests, integration tests y compile-fail;
- release build;
- CLI smoke tests;
- tests diferenciales;
- property-based/fuzz en componentes críticos;
- diff whitespace;
- cross-check Android;
- ejecución nativa Android cuando el gate lo requiera.

### 9.2 Gestión de Actions

- No lanzar runs por cambios documentales excluidos del workflow.
- No hacer pushes especulativos para descubrir errores de formato/compilación.
- Agrupar cambios coherentes.
- Ejecutar una validación final sobre el SHA que se pretende declarar validado.
- Si falla, registrar job y causa, corregir y ejecutar la validación necesaria; nunca ocultar fallos.
- Un run verde solo valida el SHA y los jobs que realmente ejecutó.

### 9.3 Evidencia obligatoria por bloque

Registrar en esta misma hoja:
- estado;
- commit SHA;
- targets probados;
- comandos/jobs y resultado;
- cantidad de tests y fallos;
- limitaciones no resueltas;
- fecha de auditoría.

---

## 10. Registro vivo de la rama auditada

**Auditoría histórica anterior:** run #834 FAILED, ejecutado sobre el merge SHA `79146f494d495232fcf059de165b649b6ba02855`. Fue supersedido por la auditoría #838 añadida en la sección 12.
**Actualizaciones posteriores sin CI:** 69d1907f2a5f57f695a2cdb5bef70fc33ea13298 (auditoría incremental); 89d72a4f3bdb7a3a0d400d735b6967eee94bbc55 (formato y compilación de pruebas); 80d36851d907a374dd4b6988ceef3886e98ac963 (IDs/roadmap); e6db8ce77211b2df31c311131ddf2bb55b757f99 (radix y diagnóstico de parámetros); c809c889be7dcb917c644d6fbcd4d97ca67ed9e2 (tests de regresión); e1aa5030d82d8439f015dd51e9d0d4cdc9f6f551 (diagnóstico de parámetros y formato); 4eb1655ecbbb2251d4f396d54a5ac50a8401c92e (investigación Blood 0.0.23); 4fb6b218f5316b0c424531bf1313399807b0b691 (README y estado); 8b7afada888aa4c0196f8d3954bfcb589ca67068 (registro documental).
**HEAD de aquella auditoría histórica:** `8c1d80ce1bf1682e9c073dd80f0c45a5a4958f4c` (CI #838 FAILED). El HEAD vigente y validado es `a351de9ac42d0725dc743b03888350385ebcd02f` (CI #876 SUCCESS).
**Run #834:** https://github.com/anyelolordmerab-maker/AflyxProg/actions/runs/51811817593 — FAILED.
- Linux Format: FAILED por 78 diferencias rustfmt en 14 archivos de código/test/benchmark.
- Linux Clippy: FAILED por dos literales f32 con precisión excesiva y dos llamadas del benchmark que pasaban BigInteger donde la API exige BigInt.
- Linux Tests: FAILED al compilar tests/s1_numeric_e2e.rs: DecimalContext/DecimalValue importados desde el módulo equivocado y dos argumentos enteros sin conversión a BigInt. La suite completa no llegó a ejecutarse.
- Linux Release build: PASSED.
- CLI smoke (--version y check examples/hello.aflyx): PASSED.
- Android ARM64/Bionic cargo check: PASSED; solo demuestra compilación cruzada, no ejecución nativa.
- Diff whitespace: FAILED por espacios finales en el roadmap anterior.
**Run #830:** 288/299 tests de biblioteca pasaron; 11 fallaron. En contratos 6/8 pasaron; dos fallaron durante parseo. En semántica 132/133 pasaron; uno falló por discrepancia en el número de diagnósticos. Cambios posteriores tocaron decimal, intervalos, cuantización, rango entero y semántica, pero no han sido revalidados.
**Correcciones posteriores al run #834, todavía sin CI:** commits posteriores ajustaron formato, importaciones y tipos BigInt, rutas Decimal, precisión de literales f32, lexer radix y diagnósticos del parser; añadieron regresiones y ampliaron políticas de cuantización. La inspección del HEAD actual confirma que el benchmark usa `BigInt` donde la API lo requiere y que el test importa Decimal desde `numeric_runtime::decimal`; sin ejecutar la suite en este SHA, estas correcciones no se consideran validadas ni se da por resuelta la regresión funcional histórica.
**Bloqueo parser:** los fallos multi-parámetro de run #830 señalan el segundo parámetro de las firmas; src/program.rs y src/lexer.rs no habían cambiado desde ese run antes del fix radix. La causa del token inválido del segundo parámetro aún debe aislarse; no declarar parser cerrado.
**S1:** CERRADA en `a351de9ac42d0725dc743b03888350385ebcd02f`; el CI #876 valida ese SHA exacto. Esta evidencia supersede el snapshot histórico de CI #868.
**Backend:** Cargo.toml no incluye Cranelift; no existen aflyx build/emit-obj completos, objeto ELF generado por Aflyx ni ejecutable nativo de programa Aflyx. Tampoco existe todavía backend propio de máquina.
**Relación de PR:** PR #11 sigue abierta hacia `main` desde `work/congruence-analysis`; su HEAD fue actualizado al candidato S1 y validado por CI #876. El merge queda condicionado únicamente a la validación del commit documental final.
**Conclusión histórica:** esta auditoría fue supersedida por el cierre S1 documentado en la sección 13. Codegen AOT, runtime ABI y backend propio siguen abiertos en B09; no se declara ejecución nativa de programas Aflyx en Android.

---

## 11. Regla de mantenimiento documental

Este archivo reemplaza el uso de `docs/05_ROADMAP_ACCEPTANCE.md` y `IMPLEMENTATION_STATUS.md` como roadmaps independientes. Esos archivos, junto con `docs/00_MASTER_SPEC.md`, `docs/11_NATIVE_CODEGEN.md`, `docs/08_SCIENTIFIC_COMPUTING_AND_AI.md`, `docs/09_REFERENCE_STUDY.md` y los documentos especializados, pasan a ser referencias técnicas subordinadas: pueden explicar semántica o decisiones, pero no mantener estados alternativos ni contradecir el orden/alcance de este roadmap.

Toda actualización futura de estado debe editar primero este documento. Los documentos técnicos pueden ampliar el cómo; no pueden redefinir el qué, el cuándo ni el estado de cierre.

---

## H12. Snapshot histórico — PR10, PR11 y CI #838 (superseded)

> **Vigencia:** esta sección conserva snapshots históricos anteriores al cierre. Todo estado marcado como pendiente aquí quedó supersedido por la auditoría de cierre S1 de la sección 13 y el CI #876.

Esta sección es la referencia temporal más reciente y prevalece sobre las observaciones históricas de las secciones anteriores cuando exista contradicción.

### 12.1 Repositorio y ramas

- Repositorio: `anyelolordmerab-maker/AflyxProg`.
- Tamaño informado por GitHub: `3221 KB` (aprox. 3,15 MiB de almacenamiento GitHub; no equivale al tamaño del ZIP ni incluye una medición del clon local).
- Rama por defecto: `main`, HEAD consultado: `29280b9288bb8d48404355586284f8134760a93e`.
- La rama `main` aparece sin protección en la consulta actual. Activar reglas de protección antes de integrar trabajo posterior; exigir checks, revisión y prohibición de force-push.
- Rama PR10: `work/complete-existing-front-end`, HEAD `19163f78bd8393527319e32803a886c051d642a0`.
- Rama PR11: `work/congruence-analysis`, HEAD `8c1d80ce1bf1682e9c073dd80f0c45a5a4958f4c`.
- PR11 tiene base `work/complete-existing-front-end`; es una PR dependiente de PR10. No cambiar su base ni borrar su rama hasta integrar PR10 y comparar el diff contra `main`.

### 12.2 Estado exacto de las PR

| PR | Estado | Base → head | CI del HEAD | Mergeable | Decisión |
|---|---|---|---|---|---|
| #10 | OPEN | `main` → `work/complete-existing-front-end` | #361 SUCCESS, SHA exacto `19163f78bd8393527319e32803a886c051d642a0` | Sí | Lista para merge tras comprobar revisiones/checks obligatorios; integrar primero. |
| #11 | OPEN | `work/complete-existing-front-end` → `work/congruence-analysis` | #838 FAILED, SHA `8c1d80ce1bf1682e9c073dd80f0c45a5a4958f4c` | Sí | NO integrar. Resolver todos los fallos, revalidar y cambiar base a `main` solo después del merge de #10 y de revisar el diff resultante. |

PR10 contiene 4 commits y 25 archivos modificados. Su validación #361 es verde en su SHA actual, con 294 tests, fmt, Clippy estricto, release, CLI smoke, diff y cross-check Android ARM64/Bionic según la evidencia registrada. Android sigue siendo cross-check de compilación, no ejecución nativa Termux.

PR11 contiene 797 commits reportados por GitHub, 63 archivos, aproximadamente 30.925 adiciones y 1.002 eliminaciones. El tamaño y la historia hacen obligatoria una revisión de diff después de integrar la base. No se debe cerrar por antigüedad ni por conveniencia.

### 12.3 CI #838: resultado exacto

Run: https://github.com/anyelolordmerab-maker/AflyxProg/actions/runs/51814765100
SHA: `8c1d80ce1bf1682e9c073dd80f0c45a5a4958f4c`.

- Linux Format: FAILED. rustfmt detectó diferencias en `src/numeric.rs`, `src/numeric_runtime/quantized.rs`, `src/numeric_runtime/value.rs` y `tests/s1_numeric_e2e.rs`.
- Linux Clippy: FAILED por `unused_parens` en `src/numeric.rs:833`; con `-D warnings` es error.
- Linux Tests: FAILED. Biblioteca: 337 passed / 9 failed. `s1_numeric_e2e`: 1 passed / 2 failed. `semantic`: 132 passed / 3 failed. Los demás targets de tests listados en el job pasaron.
- Release build: PASSED.
- CLI smoke (`--version` y `check examples/hello.aflyx`): PASSED.
- Android ARM64/Bionic target check: PASSED (compilación cruzada solamente).
- No hay validación de ejecución nativa de programas Aflyx en Termux.

### 12.4 Inventario nominal de fallos de #838

Biblioteca (9):
1. `lexer::tests::malformed_radix_and_exponent_literals_report_diagnostics_without_panicking`.
2. `lexer::tests::radix_prefixed_integer_literals_preserve_their_base`.
3. `lexer::tests::recognizes_radix_decimal_exponent_and_floor_division_literals`.
4. `mir::execute::tests::enforces_integer_overflow_and_division_contracts_at_runtime`.
5. `mir::execute::tests::executes_bigint_radix_literals_without_losing_their_base`.
6. `mir::lower::tests::checker_rejects_unsafe_promotions_and_accepts_quantized_same_type_arithmetic`.
7. `mir::lower::tests::lowers_radix_integer_literals_and_contracts`.
8. `numeric_runtime::interval::tests::interval_multiplication_handles_zero_and_unbounded_endpoints`.
9. `numeric_runtime::value::tests::directed_rounding_is_applied_for_every_ieee_storage_format`.

Integración S1 (2):
10. `s1_numeric_domains_execute_from_source_through_mir`.
11. `source_transcendental_operations_report_ieee_exception_flags`.

Semántica (3):
12. `detects_arithmetic_type_mismatch`.
13. `rejects_implicit_float_integer_and_accepts_same_quantized_domain`.
14. `rejects_mixed_text_and_integer_addition`.

Causas ya identificadas, sin asumir que están corregidas:
- El lexer consume el primer carácter numérico en `tokenize`, pero `scan_number` vuelve a consumir un carácter antes de leer el prefijo radix. El `unreachable!` de `src/lexer.rs` se activa con `0x`, `0b` y `0o`. Esto explica los tres tests del lexer y los tests fuente/MIR que contienen literales radix.
- `src/symbols.rs` solo reconoce `finito`, `abs` y `valor_absoluto` como intrínsecos en resolución de nombres, mientras semántica y MIR reconocen además funciones trascendentales. Debe unificarse el catálogo de intrínsecos y sus firmas para evitar que `sqrt/exp/ln/sin/cos` sean rechazadas antes de lowering.
- Los tests de semántica todavía filtran el texto antiguo `promoción numérica segura`, mientras el diagnóstico real actual es `El operador '+' no está soportado para ...`. Actualizar el contrato del diagnóstico o las expectativas de forma coherente; no debilitar la comprobación.
- `src/numeric.rs:833` tiene paréntesis innecesarios.
- El formato de `quantized.rs`, `value.rs` y `s1_numeric_e2e.rs` requiere aplicar rustfmt.
- Overflow/MIR, multiplicación intervalar y redondeo dirigido son fallos funcionales independientes que deben aislarse; no atribuirlos al lexer sin evidencia.

### 12.5 Orden de integración para limpiar PR10/PR11

1. No cerrar manualmente ninguna PR ni borrar ramas ahora.
2. Integrar PR10 primero: su HEAD actual está validado por #361 y GitHub lo marca mergeable. Antes del merge, confirmar que no haya revisión pendiente ni checks requeridos ausentes.
3. Tras integrar #10, actualizar la base de PR11 a `main` y revisar el nuevo diff completo. No asumir que cambiar la base conserva el mismo conjunto de cambios.
4. Corregir todos los fallos de #838, además de volver a ejecutar el inventario histórico de #830 y los tests de contratos. No eliminar tests, reducir asserts ni sustituir errores por éxito.
5. Agrupar las correcciones en commits coherentes; ejecutar una sola validación integral cuando la revisión estática del diff y la compilación local/CI disponible no muestren defectos conocidos.
6. Merge PR11 únicamente con CI verde sobre el HEAD exacto, diff revisado, sin regresiones, y con el estado documental actualizado.
7. Crear una rama nueva de trabajo desde `main` ya integrada y validada. Solo entonces archivar/eliminar ramas antiguas que no sean necesarias y declarar el espacio de trabajo limpio.

### 12.6 Gate de S1 actualizado

S1 no está cerrada. La compilación release y el smoke CLI no demuestran la corrección del runtime numérico. Antes de cerrar S1 deben pasar:
- las 14 pruebas fallidas de #838;
- las 14 regresiones históricas de #830 (11 unitarias, 2 de contratos, 1 semántica);
- pruebas de límites/rangos, overflow, división, redondeo, NaN/Inf, subnormales, intervalos acotados/no acotados, decimal, racional, complejos y cuantización;
- ejecución fuente → AST/HIR → MIR → intérprete con valores y flags esperados;
- contratos de precisión, overflow, saturación, error/tolerancia y convergencia aplicados realmente en runtime;
- pruebas diferenciales con referencia independiente donde sea aplicable;
- Linux x86_64 y Android ARM64/Bionic en el nivel que corresponda;
- CI verde en el SHA exacto que se pretenda cerrar.

No declarar el backend AOT ni el backend nativo propio como parte de S1 si el roadmap los sitúa en B09/R2/R10. S1 debe quedar completa como subsistema numérico y semántico ejecutable por el intérprete MIR; AOT es el bloque siguiente.

---

## H13. Snapshot histórico — correcciones posteriores a #838 (superseded)

Tras inspeccionar los logs completos de #838 se aplicaron en `work/congruence-analysis` cambios dirigidos a causas confirmadas:

- `src/lexer.rs`: eliminado el segundo consumo del carácter inicial dentro de la ruta de prefijos radix. El tokenizer ya había consumido el `0`; `scan_number` debe consumir solo `x/b/o`.
- `src/symbols.rs`: unificado el reconocimiento de intrínsecos numéricos con los nombres que semántica y MIR ya contemplan: `sqrt/exp/ln/sin/cos/tan/sinh/cosh/tanh/conjugado/conj`, además de `finito/abs`.
- `src/numeric.rs`: quitados paréntesis que hacían fallar Clippy y corregido el formato de la aserción cuantizada.
- `src/numeric_runtime/quantized.rs`, `src/numeric_runtime/value.rs` y `tests/s1_numeric_e2e.rs`: aplicados los cambios de formato que reportó rustfmt en #838.
- `tests/semantic.rs` y `src/mir/lower.rs`: alineadas las comprobaciones con el diagnóstico actualmente emitido (`no está soportado`) sin eliminar las comprobaciones de incompatibilidad.
- `src/numeric_runtime/interval.rs`: corregida la expectativa inconsistente del test: producto cero × intervalo no acotado conserva decoración `Dac`, como ya exigía el test hermano.

**Commits de corrección posteriores a #838:** `be1023fcc867bb201670ab987dbc67a98b837805`, `c233f0ae7a4aff44c19658bd9e1f37ccfaf5af19`, `f36f9547dcf607bb395bcd6068fa7c5f0fbb03c5`, `fc7c0e73743bd37aa1e93b9c04e98a783371cd06`, `92062d58fc65d58fde64b7ee7820b16459a86bed`, `c28e2d445147644480499c280d059bed3f92655b`, `fe610b04e45f51b12261a4d301116184ca75a169`, `efc0d99c5a9a22a423064bfd072a54baaa9bba4d`, `d3a88cf49195ee77b87ab772b22eafbcd3abf6ab`, `c0da30d2c7ee1404c2645784c89f406098890b54`, `2e91bfd14873568f9eac6e9b64d116c4ef37afd1`.

**No se ha lanzado CI sobre estos commits.** El run #838 valida únicamente el SHA anterior `8c1d80ce1bf1682e9c073dd80f0c45a5a4958f4c). Las correcciones anteriores son cambios de código no verificados; no deben cambiar el estado de ningún gate a IMPLEMENTADO o VALIDADO.

### Pendientes funcionales aún identificados

- `mir::execute::tests::enforces_integer_overflow_and_division_contracts_at_runtime`: el ejecutor devuelve `invalid MIR: operación binaria o tipos incompatibles` antes de alcanzar el error de overflow esperado. Aislar el contrato/verificador MIR frente al tipo U8; no convertir la prueba a un tipo más cómodo para esconder el defecto.
- `numeric_runtime::value::tests::directed_rounding_is_applied_for_every_ieee_storage_format`: F64 devuelve el redondeo nearest para 1/10 incluso cuando se pide `TowardZero` o `TowardPositive`. Corregir el camino de operación IEEE para respetar el modo de redondeo en todos los formatos, sin romper NaN, infinitos, subnormales ni signed zero.
- Volver a ejecutar el E2E de trascendentales después de unificar el resolver: debe verificar la cadena símbolos → semántica → HIR → MIR → runtime y los flags IEEE.
- Tras corregir los dos fallos anteriores, ejecutar todos los tests y recuperar el inventario histórico #830. Si aparece un fallo nuevo después de arreglar radix/intrínsecos, tratarlo como regresión real y añadir su caso mínimo.

El HEAD de código anterior a esta actualización documental es `2e91bfd14873568f9eac6e9b64d116c4ef37afd1`. No declarar correcciones validadas ni lanzar una nueva ejecución hasta completar la revisión estática del diff y agrupar las correcciones restantes.

---

## H14. Snapshot histórico — estado posterior a CI #838 (superseded)

**Auditoría: 2026-12-25.** Esta sección prevalece sobre estados históricos anteriores.

### 14.1 Evidencia exacta

- Rama: work/congruence-analysis.
- HEAD de código al iniciar esta auditoría: f4f2d742034e1798da4e7367afe504e38fe8c4cf.
- HEAD tras las correcciones adicionales de esta sesión: 3281137979628a115e080f6b93a3b7511cb5ae3e.
- Run #838: FAILED en 8c1d80ce1bf1682e9c073dd80f0c45a5a4958f4c.
- No hay CI posterior al #838 para los commits posteriores. Ese snapshot describe una práctica histórica no vigente. En el trabajo actual no se usa `[skip ci]`.
- En ese snapshot PR #11 seguía OPEN; quedó supersedido por el merge S1 `970697e` y CI #880/#881. No integrar ni cambiar la base hasta resolver la dependencia PR #10 y revisar el diff completo.

### 14.2 Correcciones integradas después de #838 (NO validadas)

- Lexer radix: corregido el consumo del prefijo en la ruta 0x/0b/0o.
- Resolver: catálogo de intrínsecos numéricos ampliado y alineado con semántica/MIR.
- Formato/Clippy: correcciones en los archivos señalados por #838.
- Diagnósticos semánticos: expectativas actualizadas sin eliminar comprobaciones de tipos.
- Intervalos: expectativa de decoración del producto cero×no acotado alineada con Dac.
- MIR fijo: se permite que una operación de entero de ancho fijo conserve su tipo declarado cuando operandos y resultado coinciden; overflow sigue siendo responsabilidad del NumericContract/runtime checked.
- Redondeo dirigido: el test de 1/10 se compara con el racional exacto, no con el literal F64 redondeado. En F64 el nearest de 0.1 ya está por encima del racional exacto; exigir que TowardPositive sea estrictamente mayor que el literal 0.1 era matemáticamente incorrecto. La prueba ahora verifica límites racionales y orden entre resultados.

### 14.3 Pendientes S1 en el HEAD actual

1. Ejecutar el test de overflow U8 después del cambio de verificador MIR; confirmar que alcanza runtime y reporta overflow, no error MIR.
2. Ejecutar redondeo dirigido F16/BF16/F32/F64 con comparación racional exacta, signos positivos/negativos, empates, subnormales, overflow y underflow.
3. Ejecutar s1_numeric_e2e y comprobar todos los dominios desde fuente hasta MIR.
4. Ejecutar las regresiones #830 y #838. Identificar solapamientos por nombre y no contarlos dos veces.
5. Tratar cada fallo nuevo como defecto real. No alterar tests salvo que el contrato matemático demuestre que la expectativa original era incorrecta.
6. Confirmar catálogo y firmas de intrínsecos, y lowering para reales, complejos e intervalos.
7. Confirmar que NumericContract controla realmente overflow, rounding, division, accumulation, finite, range, tolerancias y traps.
8. Solo entonces lanzar validación integral y registrar todos los jobs, conteos y SHA.

**Estado S1: ABIERTA / NO VALIDADA EN EL CANDIDATO.** Los cambios de contratos, MIR, intervalos y límites de bits/memoria están implementados en `work/s1-finalize`, pero el SHA candidato aún no tiene ejecución CI.

---

## 15. Contrato operativo detallado por bloque y subbloque

Cada subbloque debe entregar: (a) especificación normativa, (b) código integrado, (c) pruebas positivas y negativas, (d) diagnósticos/documentación, (e) evidencia en SHA exacto. No crear placeholders ni declarar soporte por APIs aisladas.

### B00 — Gobierno de arquitectura
- B00.1 ADR para sintaxis, semántica, ABI, memoria, errores, targets y dependencias.
- B00.2 Roadmap único: este archivo gobierna alcance, orden y estado; los specs explican detalles.
- B00.3 Versionado de lenguaje, IR, ABI y paquetes.
- B00.4 Matriz de garantías: especificado, implementado, probado, validado, no soportado.
- B00.5 Auditoría de licencias y atribución; conservar propiedad y requisitos de autorización del autor.
- Dependencias: ninguna. Cierre: decisiones consistentes, documentos sin estados contradictorios.

### B01 — Frontend
- B01.1 Diseño normativo: especificación del lenguaje, decisiones arquitectónicas, gramática normativa, tokens y reglas de compatibilidad. Estado documental cerrado.
- B01.2 Modelo de fuentes: SourceMap/FileId, spans UTF-8, coordenadas byte/escalar/UTF-16/grafema/terminal, Unicode 18.0.0 uniforme y configuración de tab stops.
- B01.3 Lexer: tokens, trivia, comentarios anidados, escapes/subspans, literales numéricos, XID/NFC, seguridad UTS #39, límites de recursos y errores recuperables.
- B01.4 CST/parser/AST: CST lossless y gramatical, parser completo respecto de la gramática normativa, precedencia/asociatividad, spans, nodos de error y recuperación best-effort; AST completo/versionado derivado del CST.
- B01.5 Diagnósticos: códigos estables por categoría, severidad, FileId, labels secundarios, notes/help, sugerencias/fix-its y renderers coherentes.
- B01.6 Formatter: reglas de estilo versionadas, impresión por nodo CST, comentarios/directivas/trivia, ancho de línea, idempotencia y round-trip.
- B01.7 Hardening: corpus golden válido/inválido/adversarial, property tests, fuzzing, minimización reproducible y garantías de no-panic/recursos.
- B01.8 Integración y aceptación: CLI/editor/compilador conectados al mismo frontend, documentación/roadmap sincronizados y validación consolidada única sobre SHA inmutable.
- Dependencias: B00. Cierre: gramática publicada y completa, diagnósticos estables, sin panic ni pérdida de fuente ante entradas arbitrarias, formatter round-trip/idempotente y compatibilidad en targets declarados.

### B02 — Tipos y semántica
- B02.1 Símbolos/IDs/scopes, shadowing, imports y visibilidad.
- B02.2 Primitivos y dominios numéricos.
- B02.3 Structs, enums, Option, Result, tuplas y pattern matching.
- B02.4 Arrays, slices, listas, mapas, conjuntos e iteradores.
- B02.5 Funciones, retornos, closures y higher-order.
- B02.6 Genéricos, parámetros const, restricciones y monomorfización.
- B02.7 Traits/interfaces y coherencia.
- B02.8 Inferencia acotada; prohibir Unknown comodín.
- B02.9 Conversiones explícitas y matriz completa.
- B02.10 Const/comptime determinista con límites.
- Dependencias: B01. Cierre: cada construcción tiene typing, diagnóstico, lowering y tests.

### B03 — CFG y análisis
- B03.1 CFG, dominadores, postdominadores y ciclos.
- B03.2 Retornos, unreachable y todos los caminos.
- B03.3 Inicialización definida, mutabilidad y moves.
- B03.4 Liveness, reaching definitions, constantes y rangos.
- B03.5 Invariantes de bucle, widening/narrowing y límites.
- B03.6 Exhaustividad/refinamiento de pattern matching.
- B03.7 Soundness y UNKNOWN conservador.
- Dependencias: B01/B02. Cierre: análisis coherente con HIR/MIR.

### B04 — HIR y módulos
- B04.1 HIR tipada, símbolos, efectos, contratos y origen; usa el tipo canónico `src/types.rs`.
- B04.2 Regla de lowering por nodo.
- B04.3 Namespace, imports, alias, visibilidad y reexports.
- B04.4 Ciclos e inicialización.
- B04.5 Interfaces públicas y hashes semánticos.
- B04.6 Mapping fuente↔HIR↔MIR.
- Dependencias: B01–B03. Cierre: proyectos multi-módulo reproducibles.

### B05 — MIR/SSA
- B05.1 Operaciones tipadas, memoria, llamadas, errores, efectos y contratos.
- B05.2 CFG/SSA, IDs, parámetros de bloque y dominancia.
- B05.3 Verificador estructural: unicidad, tipos, aridad, dominancia y retornos.
- B05.4 Verificador semántico: operadores, casts, overflow, efectos y ownership.
- B05.5 Dumps/serialización versionados.
- B05.6 Fuzz de MIR malformada; no panic.
- B05.7 Re-verificación tras cada transformación.
- Dependencias: B03/B04. Cierre: toda MIR se verifica antes de ejecutar/codegen.

### B06 — Checker matemático
- B06.1 requiere/garantiza/invariantes/refinamientos.
- B06.2 VCs por caminos, llamadas y bucles.
- B06.3 Intervalos, DBM, congruencias y bitvectors sound.
- B06.4 SAT con modelo y contraejemplo.
- B06.5 SMT con teorías explícitas y fallback UNKNOWN.
- B06.6 Certificados y kernel pequeño.
- B06.7 Refinamientos y dimensiones.
- B06.8 Optimización solo con prueba.
- Dependencias: B02–B05. Cierre: soundness por niveles y resultados PROBADO/REFUTADO/DESCONOCIDO/ERROR.

### B07 — S1 numérica
- B07.1 Catálogo único de tipos/rangos/operadores/promociones/conversiones.
- B07.2 Enteros signed/unsigned 8–128, checked/wrapping/saturating/trap.
- B07.3 BigInt, radix, operaciones y presupuestos anti-DoS.
- B07.4 Racional canónico y aritmética exacta.
- B07.5 Decimal32/64: contexto, precisión, exponentes, rounding, flags y traps.
- B07.6 IEEE F16/BF16/F32/F64: NaN/Inf, signed zero, subnormales, rounding y flags.
- B07.7 C64/C128 y funciones complejas.
- B07.8 Intervalos vacíos/no acotados, outward rounding y decoraciones.
- B07.9 Cuantizados QInt4/QInt8/QUInt8, scale/zero-point, saturación y requantización.
- B07.10 Contratos desde fuente: overflow, rounding, division, accumulation, finite, range, tolerance y traps.
- B07.11 Runtime MIR, intrínsecos, errores, flags y límites.
- B07.12 Corpus dorado y referencias independientes.
- B07.13 Property/fuzz y límites de recursos.
- B07.14 Validación integral en SHA final.
- Dependencias: B01–B06. Cierre: todos los dominios y contratos funcionan fuente→MIR runtime. AOT se cierra en B09.

### B08 — Runtime general
- B08.1 Layout, alineación y representación de objetos.
- B08.2 Allocator, memoria y fallos de asignación.
- B08.3 Strings/bytes/UTF-8/codecs.
- B08.4 Colecciones, iteradores y complejidad.
- B08.5 Result, panic/trap, backtrace y cleanup.
- B08.6 Args/env/I/O/filesystem/procesos/tiempo/random.
- B08.7 ABI, helpers numéricos y versionado.
- B08.8 Capas por target sin dependencia implícita de glibc.
- Dependencias: B02/B05/B07. Cierre: runtime probado por binarios nativos.

### B09 — Código máquina y backend AOT
- B09.1 Contrato: backend recibe MIR verificada/LIR; nunca AST. PARCIAL, con verifier MIR/LIR.
- B09.2 LIR neutral con tipos/layout/calls/control/debug. PARCIAL; falta legalización y Machine IR diferenciada.
- B09.3 Selección Aflyx sin Cranelift/LLVM para el subset entero/bool actual. PARCIAL por ISA y operación.
- B09.4 ELF: secciones, símbolos, relocations, data/rodata. ELF64 ET_REL local; relocations externas/data generales pendientes.
- B09.5 Linker driver, sysroot, librerías y diagnósticos. Clang driver inicial; sysroot/NDK reproducible y linker Aflyx pendientes.
- B09.6 build/run nativo, argv/env/stdout/stderr/exit codes. Build/link/run smoke Linux x86-64; proceso/runtime general pendiente.
- B09.7 Runtime startup, entrypoint, panic y helpers. Wrapper principal Unit inicial; runtime general pendiente.
- B09.8 Backend Aflyx AArch64: selección, registros, spill, frames, ABI y ELF. Bytes/objeto y cross-check Android; ejecución Bionic pendiente.
- B09.9 Backend Aflyx x86_64 y paridad. Ejecutable Linux smoke; paridad diferencial completa pendiente.
- B09.10 Diferencial intérprete↔binario, ABI, disassembly y reproducibilidad. Smoke y tests de bytes; corpus diferencial/disassembly completo pendiente.
- B09.11 Retirar proveedor solo tras paridad/estabilidad. No declarar cierre ni retirar dependencias hasta cumplir los criterios.
- Dependencias: B05/B07/B08/B13. Cierre MVP: Linux x86_64 y Android Bionic ejecutan binarios reales; cierre backend propio: emisión Aflyx sin delegar instrucciones.

### B10 — CLI/toolchain
- B10.1 new/check/build/run/test/fmt/doc/clean/target.
- B10.2 Manifiesto, layout y perfiles.
- B10.3 Detección host/target/linker/sysroot/capabilities.
- B10.4 Diagnósticos human/JSON y exit codes.
- B10.5 Build graph, caché e incrementalidad.
- B10.6 Reproducibilidad de toolchain/deps/env.
- Dependencias: B01/B04/B08/B09. Cierre: flujos completos desde proyecto limpio.

### B11 — Biblioteca estándar
- B11.1 Core/prelude.
- B11.2 Texto/Unicode/bytes/codecs.
- B11.3 Colecciones/algoritmos.
- B11.4 Filesystem/paths/streams.
- B11.5 I/O/procesos/environment.
- B11.6 Tiempo/random/crypto auditada.
- B11.7 Concurrencia/async tras B17.
- B11.8 Test/assert/property/benchmark/docs.
- Dependencias: B08/B10/B15/B17. Cierre: API estable para tareas comunes.

### B12 — Paquetes
- B12.1 Manifiesto/semver.
- B12.2 Resolución/lockfile.
- B12.3 Local/Git/registry.
- B12.4 Checksums, firmas, licencias y vulnerabilidades.
- B12.5 Build graph/cache/invalidation.
- B12.6 Publish/install/offline/vendoring.
- Dependencias: B04/B10/B11. Cierre: builds reproducibles online/offline.

### B13 — Calidad y observabilidad
- B13.1 Unit/integration/golden/compile-fail.
- B13.2 Property/fuzz por lexer/parser/IR/runtime/ABI.
- B13.3 Differential interpreter/backend/reference y minimización.
- B13.4 Cobertura y test selection confiable.
- B13.5 Debug info, stack traces, logging/tracing.
- B13.6 Benchmarks con baseline/ambiente/estadística.
- B13.7 CI por SHA: fmt, clippy, tests, release, smoke, targets y diff.
- Dependencias: transversal. Cierre: evidencia verde y fallos reproducibles.

### B14 — Optimizador
- B14.1 Infraestructura e invariantes de pases.
- B14.2 O1: folding, SCCP, DCE, copy propagation, CFG simplify.
- B14.3 O2: GVN, CSE, ranges, alias/escape, LICM, checks probados.
- B14.4 O3: inlining, specialization, vectorization, PGO.
- B14.5 Os/Oz.
- B14.6 Diferencial O0↔O3 y MIR re-verificada.
- Dependencias: B05/B06/B09/B13. Cierre: equivalencia y benchmarks.

### B15 — Ownership/seguridad
- B15.1 Moves/copies y ownership.
- B15.2 Borrow compartido/mutable y exclusividad.
- B15.3 Lifetimes/escape inference.
- B15.4 RAII/destructores/drop order.
- B15.5 Alias/interior mutability/pinning.
- B15.6 FFI: ownership/layout/alignment/callbacks/threads/panic boundary.
- B15.7 Unsafe explícito, mínimo y auditado si se añade.
- B15.8 Compile-fail use-after-free/double-free/aliasing/leaks.
- Dependencias: B02/B03/B05/B08. Cierre: garantías para código safe.

### B16 — Errores/efectos/capacidades
- B16.1 Result/Option y errores algebraicos.
- B16.2 Propagación y conversiones.
- B16.3 Panic/trap separado.
- B16.4 necesita/falla e inferencia.
- B16.5 Fs/Net/Clock/Process/Env/Random/GPU/UI.
- B16.6 Call graph y efectos transitivos.
- B16.7 Contratos de FFI/intrinsics/syscalls.
- Dependencias: B02/B05/B08/B15. Cierre: sin permisos ni errores implícitos.

### B17 — Concurrencia
- B17.1 Tareas estructuradas.
- B17.2 async/await/executor.
- B17.3 Cancelación/cleanup/fallos.
- B17.4 Channels/backpressure.
- B17.5 Mutex/RWLock/atomics/memory ordering.
- B17.6 Send/Sync equivalentes.
- B17.7 Scheduler por target/fairness.
- B17.8 Stress/model checking/deadlock/race.
- Dependencias: B08/B15/B16. Cierre: seguridad y semántica documentadas.

### B18 — Ciencia/IA/GPU
- B18.1 Unidades SI/dimensiones y análisis dimensional.
- B18.2 Simbólica/CAS, álgebra y cálculo.
- B18.3 Numérica: álgebra lineal, FFT, ODE/PDE, optimización y tolerancias.
- B18.4 Física, constantes, simulación e incertidumbre.
- B18.5 Estadística/probabilidad.
- B18.6 Tensor shape/layout/device, broadcasting, matmul, kernels.
- B18.7 Autodiff forward/reverse, VJP/JVP y gradcheck.
- B18.8 ML datasets/models/loss/optimizers/training/eval/checkpoints.
- B18.9 GPU runtime, CUDA primero, transfers/sync/fallback.
- B18.10 Interoperabilidad y formatos de modelos.
- Dependencias: B07/B08/B09/B11/B13/B21. Cierre: cargas reales desde código fuente Aflyx.

### B19 — UI/UX/media
- B19.1 UI-IR y árbol de componentes.
- B19.2 Estado/eventos/lifecycle/bindings.
- B19.3 Layout/estilos/temas/responsive/accesibilidad.
- B19.4 TUI Termux primero.
- B19.5 Desktop renderer.
- B19.6 Web renderer/WASM.
- B19.7 2D/3D/scene graph/GPU/input.
- B19.8 Imagen/audio/vídeo/codecs/streaming.
- B19.9 Animación/timeline/export.
- B19.10 Tests de accesibilidad y rendimiento.
- Dependencias: B08/B09/B11/B17/B21. Cierre: apps completas por renderer.

### B20 — IDE
- B20.1 aide TUI Termux/offline.
- B20.2 Explorador/editor/terminal/diagnostics.
- B20.3 Navegación/references/rename.
- B20.4 Formatter/refactor/quick fixes.
- B20.5 LSP versionado.
- B20.6 Debugger/breakpoints/watch/stack/step.
- B20.7 Profiler CPU/memoria.
- B20.8 Plugins con capabilities/sandbox.
- Dependencias: B01/B04/B10/B13/B09. Cierre: ciclo completo dentro del IDE.

### B21 — Plataformas
- B21.1 Linux x86_64 GNU.
- B21.2 Android ARM64/Bionic, ejecución Termux real sin proot.
- B21.3 Windows x86_64 COFF/PE.
- B21.4 macOS ARM64 Mach-O.
- B21.5 WebAssembly/WASI/host capabilities.
- B21.6 iOS y plataformas adicionales.
- B21.7 CI matrix y soporte por versión.
- Dependencias: B08/B09/B10/B13. Cierre: build + ejecución real + tests por target.

### B22 — Auto-hospedaje
- B22.1 Subconjunto Aflyx suficiente para compiler.
- B22.2 Portar frontend/checker/backend gradualmente.
- B22.3 Stage0 Rust→Stage1 Aflyx.
- B22.4 Stage1→Stage2.
- B22.5 Comparación reproducible y diferencias explicadas.
- B22.6 CI bootstrap.
- Dependencias: B01–B16/B09/B10/B11/B13. Cierre: bootstrap repetible y auditable.

### B23 — Ecosistema/release
- B23.1 Especificación y semver.
- B23.2 Docs/tutoriales/migration guides.
- B23.3 Registry y paquetes oficiales.
- B23.4 Security advisories/CVE.
- B23.5 Firma/checksum/reproducible builds.
- B23.6 Licencias/SBOM/supply-chain.
- B23.7 Benchmarks públicos.
- B23.8 LTS/deprecations/support.
- Dependencias: B10–B13/B21/B22. Cierre: releases mantenibles y auditables.

---

## 16. DAG y orden de ejecución obligatorio

1. R0: cerrar fallos S1 post-#838 y recuperar regresiones #830/#838.
2. R1: cerrar S1 con pipeline fuente→MIR, contratos, corpus y CI verde.
3. R2: runtime ABI mínimo y B09 AOT puente Cranelift en Linux x86_64.
4. R3: ejecutar binarios Aflyx reales en Android ARM64/Bionic/Termux.
5. R4: completar B01–B05 como núcleo coherente.
6. R5: B15/B16 ownership, errores, efectos y capacidades.
7. R6: B10/B11/B12 CLI, stdlib y paquetes del MVP.
8. R7: B13 fuzz/property/differential/debugger/profiler.
9. R8: B06 checker sound, SMT y certificados por niveles.
10. R9: B14 optimizador O1/O2/O3/Os/Oz.
11. R10: B17 concurrencia y async.
12. R11: B09 backend propio AArch64 primero, x86_64 después; retirar Cranelift tras paridad.
13. R12: B18 ciencia/IA/GPU y B19 UI/media.
14. R13: B20 IDE, B21 targets adicionales y B22 bootstrap.
15. R14: B23 release estable.

Solo se permite paralelizar si las interfaces y dependencias están cerradas. No declarar subbloques posteriores completos mientras dependan de un bloque anterior bloqueado.

---

## 17. Protocolo obligatorio del agente Aflyx

1. Leer este archivo y consultar HEAD, rama, PRs, CI y archivos afectados en GitHub antes de cada sesión.
2. GitHub es fuente de verdad; Termux solo valida compatibilidad/ejecución Android. No pedir comandos manuales si se puede operar en GitHub.
3. Antes de editar, identificar ID del subbloque, dependencias, archivos, estado, criterios y tests.
4. Implementar código real, nunca pseudocódigo, placeholders, flags falsos o APIs que aparenten soporte.
5. No eliminar, ignorar, filtrar ni rebajar pruebas para conseguir CI verde.
6. No mezclar refactors ajenos, no tocar otros proyectos y no generar backups repetitivos.
7. Agrupar cambios; ejecutar inspección estática y pruebas disponibles antes de gastar Actions.
8. Usar [skip ci] solo durante una secuencia deliberada aún no lista para validación; una validación integral se ejecuta cuando no quedan defectos conocidos.
9. Cada estado lleva SHA y evidencia. Cargo check Android no demuestra ejecución nativa.
10. No saltar PRs ni cambiar bases/merge/force-push sin revisar dependencias y diff.
11. Actualizar este documento junto con el código. Los specs secundarios no mantienen estados paralelos.
12. Respetar propiedad, autorización escrita y atribución del autor.
13. Al cerrar sesión informar: cambios, SHA, tests/resultados, bloqueos y siguiente subbloque exacto.
14. Si falta acceso o entorno para verificar, declarar el límite; nunca inventar resultados.

---

## 18. Ficha obligatoria de cierre de subbloque

- ID/nombre:
- Estado anterior→nuevo:
- Alcance normativo:
- Archivos modificados:
- Implementación:
- Casos positivos:
- Casos negativos/compile-fail:
- Property/fuzz/differential:
- Jobs/comandos y resultados:
- Target/ABI:
- SHA exacto:
- Límites conocidos:
- Dependencias abiertas:
- Criterio objetivo de cierre cumplido: sí/no.

IMPLEMENTADO exige funcionalidad y tests. VALIDADO exige evidencia en el SHA. CERRADO exige todos los criterios y cero límites obligatorios abiertos.

---

## 19. Definición de Aflyx completo y competitivo

- **Lenguaje funcional generalista:** frontend estable, tipos, control de flujo, módulos, errores, runtime, AOT, CLI, stdlib, paquetes básicos, tests y Linux x86_64 + Android ARM64/Bionic ejecutando programas reales.
- **Lenguaje profesional:** ownership, ABI/targets mantenidos, formatter/LSP/debugger, package manager reproducible, documentación/versionado, fuzz/property/differential, benchmarks y releases con política de seguridad.
- **Ventaja frente a referencias:** demostrar seguridad, semántica, diagnósticos, contratos sound, rendimiento, compilación, memoria, portabilidad, UX científica/IA/UI y cadena de suministro en comparativas reproducibles.

No hay una lista de features ni un benchmark que pruebe superioridad global. Cada afirmación debe fijar versiones, código, ambiente, métrica y resultados.

---

## 20. Propiedad y atribución

Aflyx y su diseño pertenecen a su autor, Anyelo Mera Borrero. No se concede autorización de reutilización, redistribución, relicenciamiento ni incorporación de partes del proyecto a terceros sin autorización escrita del propietario. Las dependencias y contribuciones externas conservan sus licencias y avisos.

---

## H21. Snapshot histórico — auditoría y prioridades tras PR10 (superseded)

Esta sección prevalece sobre cualquier estado histórico anterior de PR, rama, SHA, dependencia u orden de integración.

### 21.1 Integración real

- PR #10 fue integrada mediante squash en `main`.
- Commit de integración: `05864033f32572c6ae76d6abbdfd08cbde83fd6e`.
- El HEAD de PR #10 era `19163f78bd8393527319e32803a886c051d642a0`; Actions #361 terminó SUCCESS exactamente en ese SHA.
- PR #11 fue retargeteada a `main` y la rama se actualizó con un merge commit no destructivo.
- HEAD de PR #11 después de integrar la base: `95fe8568d8cb60af5cf962b937595a36b8d39edb`.
- PR #11 continúa OPEN. GitHub informa mergeable=true, pero eso solo indica ausencia de conflicto de merge; no significa que S1 esté validada.
- No hay ejecución CI registrada para `95fe8568d8cb60af5cf962b937595a36b8d39edb`. El estado de checks de ese SHA es PENDING/sin checks. Por tanto PR #11 NO está lista para merge.
- El CI #838 continúa siendo evidencia de fallos en su SHA histórico `8c1d80ce1bf1682e9c073dd80f0c45a5a4958f4c`; no se debe atribuir su resultado a un SHA posterior ni considerar validadas las correcciones posteriores sin un run nuevo.

### 21.2 Gate de PR #11 / S1

Antes de fusionar PR #11 se debe:

1. ejecutar CI sobre el HEAD actual de PR #11, sin eliminar, saltar ni relajar pruebas;
2. corregir todos los errores de formato, Clippy, compilación y tests que aparezcan;
3. reproducir y cerrar las regresiones históricas #830/#838;
4. probar específicamente la ejecución MIR de operaciones U8 y sus casos de overflow, con semántica definida y sin rechazos falsos por incompatibilidad de tipos;
5. demostrar redondeo dirigido IEEE para TowardZero, TowardPositive y TowardNegative, incluyendo valores positivos/negativos, ties, subnormales y overflow;
6. revalidar el catálogo/resolución de trascendentales desde sintaxis fuente hasta ejecución MIR;
7. ejecutar el corpus completo de S1, pruebas de contratos, property tests y referencias diferenciales independientes;
8. comprobar fmt, Clippy estricto, tests completos, release, CLI smoke, diff check y cross-check Android ARM64/Bionic sobre el mismo SHA final;
9. actualizar este roadmap con el SHA exacto y los enlaces de evidencia;
10. fusionar PR #11 inmediatamente después de cumplir todos los gates y verificar que GitHub mantiene el SHA esperado.

**Prohibido:** fusionar por tener mergeable=true; cerrar S1 por compilar el crate; presentar un intérprete MIR como backend AOT; declarar ejecución Android nativa a partir de un cross-check.

### 21.3 Orden determinista de prioridades

| Orden | Objetivo | Dependencia / gate de salida |
|---:|---|---|
| P0 | PR #10 integrada | COMPLETADO: merge SHA `0586403...`, CI #361 verde en su HEAD. |
| P1 | Cerrar defectos y regresiones S1 en PR #11 | Tests específicos y suite completa sin fallos. |
| P2 | Validar PR #11 sobre su HEAD final | CI completo verde, mismo SHA para todos los gates. |
| P3 | Fusionar PR #11 y cerrar S1 | Solo después de P1/P2; registrar SHA de merge. |
| P4 | Runtime ABI mínimo y primer AOT Linux x86_64 | MIR verificada → LIR → Cranelift AOT temporal → objeto ELF → linker → ejecutable real. |
| P5 | Ejecución nativa Android ARM64/Bionic en Termux | Compilar, enlazar y ejecutar programas Aflyx reales sin proot/glibc. |
| P6 | Estabilizar formato de objetos nativos | Cabecera, secciones, símbolos, relocations, ABI, runtime imports, target triple y versionado definidos. |
| P7 | Diseñar e implementar formato portable de objetos Aflyx | Especificación versionada, serialización canónica, validación estructural y compatibilidad. |
| P8 | Añadir metadatos verificables al formato portable | Tipos/layouts, efectos, capacidades, contratos, procedencia y certificados; separar hechos verificados de declaraciones no confiables. |
| P9 | Backend WASM/WASI desde la representación estable | Semántica equivalente, host capabilities explícitas, pruebas diferenciales y ejecución real. |
| P10 | Seguridad del traductor, parser de objetos y loader | Fuzzing, entradas malformadas, límites de recursos, integridad, firmas/procedencia y rechazo seguro. No bloquea S1 ni el primer AOT. |
| P11 | Ownership, borrowing, lifetimes, errores y capacidades completos | Reglas de memoria/recursos implementadas y pruebas adversariales. |
| P12 | CLI, biblioteca estándar, módulos y paquetes del MVP | Crear, compilar, enlazar, ejecutar y probar proyectos reales. |
| P13 | Checker sound, VCs, solver y certificados por niveles | Soundness documentada, kernel pequeño de confianza y UNKNOWN conservador. |
| P14 | Optimizador MIR | Cada pase preserva semántica y se verifica diferencialmente. |
| P15 | Concurrencia estructurada y async | Cancelación, errores, canales y modelo de memoria definidos. |
| P16 | Backend de máquina propio AArch64 y x86_64 | Selección, registros, frames, ABI, relocations y emisión implementadas por Aflyx; paridad diferencial antes de retirar Cranelift. |
| P17 | Ciencia, IA/GPU, UI/media e IDE | Cada dominio depende de IR/runtime/stdlib estables; sin APIs de fachada que simulen soporte. |
| P18 | Targets adicionales, auto-hospedaje y releases | Bootstrap reproducible, CI matrix, seguridad de cadena de suministro y política de compatibilidad. |

Una prioridad puede dividirse en subentregas, pero no se adelanta una dependencia ni se declara cerrada sin su gate. Se permite trabajo paralelo únicamente cuando las interfaces entre bloques estén congeladas y probadas.

### 21.4 B24 — Formato portable Aflyx, traductor y loader seguros

Se incorpora un bloque específico posterior al primer AOT. **No forma parte de S1 ni retrasa el primer backend AOT.**

- **B24.1 Formato portable:** magic/version, target-neutral core, secciones, offsets, tamaños, alineación, endianess, límites, checksum y serialización canónica.
- **B24.2 Metadatos de tipos:** tipos nominales/estructurales, layouts, tamaños, alineación, calling conventions y compatibilidad ABI.
- **B24.3 Metadatos de efectos y capacidades:** efectos requeridos, capabilities declaradas, imports permitidos y política de host; nunca convertir metadatos no autenticados en permisos.
- **B24.4 Contratos y certificados:** pre/postcondiciones, invariantes y certificados versionados; distinguir PROVEN, REFUTED, UNKNOWN y ERROR. El loader no debe confiar en certificados sin validar su formato, versión y cadena de confianza.
- **B24.5 Traductor:** conversión desde la representación portable a destinos compatibles, con matriz explícita de capacidades/semántica por versión y rechazo de construcciones sin equivalencia demostrada.
- **B24.6 Loader seguro:** parser defensivo, límites de tamaño/profundidad/recursos, comprobación de offsets y overflow, validación de secciones/símbolos/relocations, política de imports/capabilities, integridad, autenticidad opcional mediante firmas y fallos cerrados.
- **B24.7 Pruebas de seguridad:** fuzzing estructurado y mutacional, corpus de objetos corruptos, truncados, sobredimensionados y con offsets inválidos; pruebas de desbordamiento, confusión de versiones, firmas inválidas, imports prohibidos, denial-of-service y aislamiento. Sanitizers cuando el target lo permita; regresiones golden reproducibles.
- **B24.8 Compatibilidad y evolución:** versionado mayor/menor, reglas de lectura hacia atrás, migración explícita, rechazo de versiones incompatibles y pruebas cross-target.

**OpenRattle** queda registrado en el estudio técnico como referencia de reutilización/traslación de programas nativos verificados entre entornos. Aflyx debe estudiar sus decisiones y límites, no copiar su implementación ni asumir equivalencia de semántica.

La dirección de Aflyx es más amplia: una representación portable propia que pueda alimentar ejecución nativa y WASM, conservando metadatos de tipos, efectos, capacidades y certificados. El formato no debe depender de Cranelift, ELF, WASM ni del lenguaje anfitrión; los backends adaptan esa representación a sus destinos.

### 21.5 Regla de identidad de bloques

B21 es el bloque de plataformas y conserva sus IDs: B21.1 Linux, B21.2 Android, B21.3 Windows, B21.4 macOS, B21.5 WASM/WASI, B21.6 iOS/plataformas adicionales y B21.7 CI matrix. Las pruebas de seguridad del traductor y loader se identifican como B24.7; no se reutiliza B21.6 para dos alcances distintos.

### 21.6 CI #51817176112 — primera validación sobre main

- Run: https://github.com/anyelolordmerab-maker/AflyxProg/actions/runs/51817176112
- SHA validado: `9bb874c9b1204ad590b13e2873929b373ed4ca82`.
- Resultado global: FAILED.
- Android ARM64/Bionic target check: SUCCESS (cross-check de compilación).
- Linux: Format FAILED por formato de `tests/semantic.rs`; Clippy y tests no compilaron por `E0599` en `src/numeric_runtime/value.rs:3175`: se invocaba `is_ok_and` sobre `Rational`, aunque `Rational::checked_sub` devuelve `Rational`, no `Result`.
- Release build: SUCCESS.
- CLI smoke: SUCCESS.
- Diff check: FAILED por whitespace al final de la línea 765 y una línea vacía adicional al final de este roadmap.
- Corrección aplicada en commit `fbe077a97c83b54536f7f492826d116a491cf87b`: comparación racional directa mediante numerador/zero, formato del test y normalización de whitespace del roadmap.
- Esa corrección todavía requiere CI sobre el nuevo HEAD; no se marca como VALIDADA hasta que los jobs terminen verdes.

---

## Historial — auditoría de continuidad CI #846 (superseded)

**SHA de código auditado:** `6892557a80690f767c8b56d2db527d11a4e8edfb`
**Commits documentales posteriores:** actualizaciones de roadmap con `[skip ci]`; no modifican código fuente ni quedan cubiertos por CI #846.
**PR:** [#11](https://github.com/anyelolordmerab-maker/AflyxProg/pull/11), rama `work/congruence-analysis` → `main`.
**Run:** [CI #846](https://github.com/anyelolordmerab-maker/AflyxProg/actions/runs/51817807979), SUCCESS.

### Estado que sí demuestra CI

- Linux x86_64: formato, Clippy `-D warnings`, suite de 644 tests, release build, CLI smoke, artefacto y diff whitespace.
- Android ARM64/Bionic: compilación cruzada `cargo check --target aarch64-linux-android --locked`.
- No demuestra ejecución nativa de programas Aflyx en Termux/Bionic.

### Estado S1 tras inspección del candidato `104fe3acc66af78dc25fe6f204c9b79f9a2b81ba`

**S1 permanece ABIERTA; no autoriza merge.** La inspección del candidato confirma implementación de la ruta fuente→semántica/HIR→MIR→intérprete para NumericContract, incluidos tipos, acumulación, redondeo, división, overflow, finitud, rangos, cotas de error y traps. El MIR conserva contratos y el verificador rechaza operaciones numéricas mal tipadas o sin política. El runtime aplica además límites de pasos, profundidad, bits por valor, bits agregados y memoria estimada.

1. HIR recorre también los operandos de `Quantized` al comprobar usos de resultados.
2. La evaluación constante detecta bits descartados por desplazamientos a la izquierda, tanto en enteros con signo como sin signo.
3. Los rangos enteros distinguen `..` exclusivo de `..=` inclusivo.
4. Decimal32/64, IEEE, complejos, intervalos abiertos/cerrados y cuantizados tienen corpus unitario, end-to-end y/o diferencial; los intervalos trascendentales usan cotas conservadoras y no se presentan como certificación precisa.
5. Los límites de memoria contabilizan valores MIR vivos, payloads de texto/números y slots estimados; no equivalen a RSS del proceso ni incluyen el programa MIR estático. Las concatenaciones de texto se prevalidan antes de reservar el resultado.
6. Las pruebas nuevas de propiedad y fuzz amplían la cobertura, pero sólo el CI del SHA candidato puede demostrar que compilan y pasan juntas.

### Gates obligatorios pendientes

- Revisar el diff completo y confirmar que no quedan políticas aceptadas pero ignoradas ni huecos en la matriz tipo×operador×conversión.
- Completar la auditoría estática de formato, Clippy, tests, release, CLI, diff whitespace y compatibilidad Android ARM64/Bionic.
- Trasladar el candidato por fast-forward a la rama de PR #11 y ejecutar una sola validación integral sin `[skip ci]`; esperar a que Linux y Android terminen y analizar todos los resultados.
- Corregir en bloque cualquier fallo real, sin rebajar pruebas ni alterar el runtime para acomodar expectativas incorrectas.
- Registrar SHA, toolchain, conteos y resultados. S1 sólo se cierra cuando todos los gates pasan sobre el mismo SHA; después se puede fusionar PR #11.

### Identificadores de seguridad y plataforma

- B21.6 conserva el alcance de iOS/plataformas adicionales.
- B24.7 identifica la seguridad del loader.
- No intercambiar ambos identificadores ni adelantar B24 antes de cerrar S1 y respetar el orden de prioridades.

**Regla de cierre:** CI #846 queda registrado como validación del SHA indicado, no como validación de cambios posteriores ni como cierre de S1.

---

## Historial — S1 implementation log (superseded)

La sintaxis de función admite una cláusula opcional numerico con ámbito de función. Su configuración se valida contra el tipo concreto de cada operación numérica durante lowering; una política incompatible produce un error de lowering y nunca se descarta silenciosamente.

Ejemplo:

```aflyx
funcion sumar(a: Entero8, b: Entero8) -> Entero8 numerico overflow=wrapping division=truncating:
    retornar a + b
```

Para tipos IEEE se admiten además políticas compatibles como rounding=toward_positive, finito=verdadero y trampa_fp=verdadero. Los modos de redondeo/división no aplicables al dominio concreto se rechazan.

Estado de implementación observado en la rama work/congruence-analysis:
- NumericPolicy modela overflow, tipo de acumulación, rounding, division, finitud y traps FP.
- Parser de cabecera → Function AST → HirFunction → lowering MIR.
- Cada operación unaria/binaria numérica MIR conserva su NumericContract; el verificador rechaza operaciones numéricas sin contrato o con contrato inválido/incompatible.
- El intérprete consume el contrato para aritmética binaria, acumulación ampliada, conversiones de operandos, conversiones unarias y redondeo decimal.
- Pruebas fuente→MIR/runtime añadidas para overflow wrapping, división truncante, acumulación Real64 sobre Real32, redondeo dirigido, finitud, traps FP y rechazo de wrapping en Real32.

**No cerrar S1 por esta entrega.** Esta implementación todavía requiere CI verde sobre un SHA único, pruebas de ejecución fuente→MIR de overflow y redondeo, matriz tipo×operador×conversión, excepciones IEEE/unarias, regresiones #830/#838, corpus dorado, property/fuzz y diferencial independiente. La ejecución actual del intérprete no demuestra AOT ni ejecución Android nativa.

## Historial — validación posterior a CI #846 (superseded)

La implementación de política numérica descrita arriba se incorporó después del SHA `6892557a80690f767c8b56d2db527d11a4e8edfb`. Se solicita una ejecución completa del workflow `Aflyx CI` sobre el HEAD actual de PR #11 para comprobar formato, Clippy, tests, release, CLI smoke, diff y compilación cruzada Android ARM64/Bionic. Hasta obtener los resultados, esta integración permanece SIN VALIDAR y S1 ABIERTA.

## Historial — S1 follow-up policy completeness (superseded)

La política fuente `numerico` se amplía para transportar al `NumericContract`:
- cotas de error absoluto y relativo como racionales exactos (`error_abs=n/d`, `error_rel=n/d`);
- rango entero: `rango=min..max` excluye el límite superior y `rango=min..=max` lo incluye;
- escala de salida y punto cero de cuantización (`escala_salida=x`, `punto_cero=n`).

La implementación está en progreso y todavía requiere compilación, pruebas de parser, propagación HIR/MIR y ejecución del contrato. No se considera cerrada hasta validar el mismo SHA final con CI.

## Historial — auditoría CI #856 y políticas numéricas (superseded)

**Evidencia CI:** run [#856](https://github.com/anyelolordmerab-maker/AflyxProg/actions/runs/51822434704), SUCCESS sobre el SHA exacto `7f86c2e8a15f316d66fcc035347c9ccde446f780`. Linux x86_64: fmt, Clippy estricto, 645 tests, release build, CLI smoke, artefacto y diff check. Android ARM64/Bionic: `cargo check --target aarch64-linux-android --locked`. Esto no demuestra ejecución Aflyx nativa en Termux.

### Evidencia de código inspeccionada en `work/congruence-analysis`

- `src/numeric.rs`: `NumericContract` y `NumericPolicy` incluyen tipo de acumulación/resultado, overflow, rounding, division, finitud, traps FP, tolerancias racionales absolutas/relativas, rango entero y parámetros de cuantización. `NumericPolicy::apply` valida el contrato concreto.
- `src/program.rs`: la función contiene `numeric_policy`; el parser reconoce políticas de rango, tolerancias y cuantización, además de overflow/redondeo/división/finito/trampa FP.
- `src/mir.rs`: las operaciones unarias/binarias pueden transportar un `NumericContract`; el verificador exige contrato en las operaciones aritméticas que lo requieren.
- `src/mir/execute.rs`: la auditoría final confirma que las rutas aritméticas fuente consumen contratos explícitos; el verificador MIR rechaza operaciones numéricas unarias/binarias sin contrato o con contrato inválido/incompatible. Las expresiones numéricas de pre/postcondiciones usan un contrato checked derivado de su tipo, evitando un fallback silencioso. Esto está cubierto por la suite del CI #876.
- El parser/AST de expresiones sigue siendo un subconjunto (literales, nombres, llamadas, unarios y binarios); la gramática y la cobertura completa del lenguaje no se deben confundir con el cierre del runtime numérico.

### Estado de S1 después de esta auditoría

**Snapshot histórico al CI #856:** S1 aún aparecía EXPERIMENTAL/ABIERTA. Ese estado fue supersedido: la matriz fuente→MIR→runtime, los casos de rango/tolerancias/resultado/cuántización, IEEE dirigido, regresiones, corpus dorado y property/fuzz pasan en el SHA final `a351de9` (CI #876).

### Próximo gate técnico obligatorio

Auditar operación por operación el camino `NumericPolicy` → AST/Function → HIR → MIR → verificador → intérprete. Para cada campo de contrato debe existir al menos una prueba fuente→MIR→runtime de efecto observable y una prueba negativa de política incompatible. El intérprete debe rechazar explícitamente cualquier combinación no implementada; no puede aceptar una política y omitirla. Ejecutar todos los gates juntos en un SHA final y registrar la evidencia exacta antes de fusionar PR #11.

### S1 implementation evidence — source policy fields

Se añadieron pruebas de lowering y ejecución para:
- `error_abs` y `error_rel` como tolerancias racionales exactas;
- `rango=min..=max` con límites inclusivos, `rango=min..max` con límite superior exclusivo y validación contra el tipo;
- `escala_salida` y `punto_cero` para contratos cuantizados;
- rechazo en runtime cuando el resultado de una operación incumple una cota de error.

La política ampliada todavía está pendiente de CI sobre el SHA final. Resultado type y validación de la matriz completa continúan abiertos.

### Regresión U8 dinámica — cobertura añadida

Se añadió `source_u8_overflow_is_checked_for_dynamic_operands` en `tests/s1_numeric_e2e.rs`. Comprueba overflow checked para U8 con operandos dinámicos desde fuente Aflyx, pasando por resolución, HIR, MIR y ejecución. El resultado queda pendiente de CI; si el fallo aparece antes del runtime, se corregirá el verificador/lowering, no se relajará la prueba.

### S1 range-domain correction

`IntegerRange` now models signed and unsigned endpoints explicitly. This preserves negative upper bounds (for example `rango=-10..-1`) and the full U128 domain without lossy casts. Added contract and runtime regressions for negative-only ranges and `u128::MAX`. Pending CI validation.

### S1 range endpoint validation update

The runtime test constructor was migrated to typed bounds. Signed negative-only ranges and full-width U128 bounds are now covered at contract level; source lowering/runtime tests cover negative upper endpoints. Validation rerun pending.

### S1 precision and rounding guarantees

The source numeric policy now accepts `precision=n` for Decimal32/Decimal64. The precision is carried into DecimalContext for conversions and arithmetic, and is bounded by the selected decimal format. Floating transcendental operations reject directed rounding modes that their current implementation cannot guarantee, rather than silently ignoring the contract. Source-to-MIR/runtime regression coverage is added; CI validation is pending.

### S1 implementation — decimal precision and deterministic arithmetic checks

`DecimalContext` now carries precision independently of Decimal32/Decimal64 format defaults; the source `precision=n` policy reaches conversion and arithmetic. Tests cover Decimal32 precision 3, Decimal64's 16-digit default, invalid precision domains, and exact output. A deterministic BigInt-reference matrix now checks add/subtract/multiply over all ten fixed-width signed/unsigned integer types. U8 and U128 dynamic overflow regressions are included. Current CI #864 exposed and drove fixes for Decimal64 default precision, negative-only range operands, and test sample overflow; rerun required.

### S1 CI correction after #865

CI #865 confirmed Clippy and Android Bionic cross-check pass. It exposed two test-fixture errors (negative-only range expected value and unsigned subtraction sample underflow), not runtime regressions; both fixtures are corrected. Decimal64 default precision is restored to 16 digits. Rerun on the new SHA is required.

### S1 precision/trap corrections

The decimal precision parser now reads numeric tokens directly (`precision=3`); decimal precision propagates through operand conversion and arithmetic. With `trampa_fp=verdadero`, inexact decimal conversion/arithmetic traps inexact and underflow status. Added a source-level regression for Decimal32 division at precision 3 and the FP trap. CI #866 confirmed the integer property matrix and all other tests pass; it exposed the precision-token parser gap, now fixed. Final rerun pending.

### S1 decimal trap plumbing correction

CI #867 found one missing argument in the unary numeric-conversion path after adding decimal precision traps. The trap flag is now propagated there as well as through binary arithmetic and conversion helpers. Rerun pending.

---

## H13-B. Evidencia histórica de cierre S1 (2026-12-25)

**Estado: S1 CERRADA**

**SHA de código S1:** `a351de9ac42d0725dc743b03888350385ebcd02f` (CI #876 SUCCESS).
**HEAD final de PR #11:** `2ea6f739a1fe7d356e61d33afe1387291d9598b6`.
**Merge en main:** `970697ebeb88bdfa9623f194c593f28a6afbc483`.
**CI final del HEAD de PR:** [run #880 — SUCCESS](https://github.com/anyelolordmerab-maker/AflyxProg/actions/runs/51835409238); tree del HEAD y merge idéntico. **CI post-merge:** #881 SUCCESS.

### Gates finales

| Gate | Resultado |
|---|---|
| Rustfmt | SUCCESS |
| Clippy `-D warnings` | SUCCESS |
| Compilación de todos los test targets | SUCCESS |
| Tests completos | SUCCESS — 680 passed, 0 failed |
| Release build | SUCCESS |
| CLI smoke (`aflyx --version`, `aflyx check examples/hello.aflyx`) | SUCCESS |
| Artefacto Linux x86_64 | SUCCESS |
| `git diff --check` | SUCCESS |
| Android ARM64/Bionic cross-check | SUCCESS |

### Alcance cerrado

- S1.01–S1.13: catálogo numérico, enteros, BigInt, racionales, Decimal32/64, IEEE F16/BF16/F32/F64, complejos, intervalos, cuantizados, conversiones, NumericContract, matriz de operadores y runtime MIR.
- S1.18: corpus dorado, pruebas unitarias/de integración, property/fuzz, pipeline fuente→MIR→runtime y gates Linux/Android.
- El verificador MIR rechaza contratos numéricos ausentes/incompatibles; el runtime aplica políticas admitidas y rechaza las no implementadas.
- El intérprete mantiene límites de pasos, profundidad, bits numéricos agregados y memoria estimada.
- Se preservan las garantías conservadoras de intervalos: `ln` puede producir una cota amplia cuando no existe garantía de redondeo correcto de libm.

### Límites explícitos que NO se declaran terminados

S1 no incluye runtime ABI para AOT, codegen AOT, objeto ELF de programas Aflyx, backend propio de máquina ni ejecución nativa de programas Aflyx en Termux. S1.14–S1.17 y esos hitos pertenecen a B09/B13/B21. El CI Android valida compilación cruzada ARM64/Bionic del compilador/intérprete, no ejecución nativa del lenguaje.

**Decisión:** S1 queda CERRADA e integrada en main mediante merge 970697e. El siguiente bloque técnico es B09 (AOT), sin reabrir ni mezclar el alcance de S1.


## 21. Estado vigente — S1 cerrada, B09 en implementación (2026-12-27)

- S1: cerrada e integrada en main; no confundir el intérprete MIR con compilación nativa.
- PR #16 continúa abierta y sin fusionar en work/typeck-verifier-hardening.
- CI #1032 valida el snapshot documental actual: 780 tests, fmt, Clippy estricto, compilación de test targets, release, CLI smoke, ELF readelf/objdump, build/link/run Linux x86-64 y cross-check Android ARM64/Bionic.
- examples/native_call.aflyx prueba nueve argumentos y valida el retorno del segundo slot overflow con un loop sentinel acotado por timeout.
- examples/native_branch_args.aflyx ejecuta un merge SSA y un loop backedge; CI también genera/inspecciona el objeto AArch64. Android sigue siendo cross-check del compilador, no ejecución de un binario Aflyx en Termux.

## 22. B09 — matriz de estado verificable

| Subbloque | Estado actual | Evidencia y límites |
|---|---|---|
| B09.1 Target description/data layout/ABI | PARCIAL | TargetSpec Linux x86_64/System V y Android AArch64/AAPCS64. ABI escalar entero/bool: registros de argumentos y hasta 30 slots de pila adicionales; sin float, vector, agregados, variádicos ni FFI. |
| B09.2 LIR neutral y verificación | PARCIAL | LIR derivada de MIR verificada; faltan legalización general, memoria/layout y separación completa de Machine IR. |
| B09.3 Selección/codificación | EXPERIMENTAL | Constantes, operaciones enteras admitidas, comparaciones, casts exactos, branches/jumps, calls locales, retornos y traps; block params no-entry mediante edge stubs/parallel copies para el subset escalar, incluidos ciclos y critical edges. No cubre todos los NumericType ni CFG general. |
| B09.4 Asignación | PARCIAL | Linear scan determinista, liveness CFG, registros ABI reservados, caller-clobbers y spill/reload del subset. Faltan interval splitting, eviction, slot reuse y asignación global de producción. |
| B09.5 Frames | PARCIAL | Frames alineados, preservación de registros, RSP/SP alineados en calls, LR AArch64 preservado, incoming/outgoing stack args y spills. Sin unwind ni locals/addressable generales. |
| B09.6 ELF/calls | PARCIAL | ELF64 ET_REL, funciones, calls directos intra-módulo parcheados por layout de texto. Sin relocations externas, PLT/GOT ni símbolos externos. |
| B09.7 Linker driver | PARCIAL | aflyx build genera wrapper main, invoca Clang con argumentos directos y enlaza Linux x86-64. Android requiere sysroot/toolchain apropiados y ejecución nativa todavía pendiente. |
| B09.8 Debug/unwind | NO INICIADO | Sin DWARF, unwind nativo ni stack traces del binario. |

### Implementación validada B09.1–B09.7 (subset limitado)

- src/backend/abi.rs: clasificación Aflyx de argumentos enteros/booleanos en registros y pila para System V AMD64 y AAPCS64; fail-closed para tipos no soportados y límites físicos actuales.
- src/backend/select.rs: selección por target desde MIR verificada; conserva contratos numéricos y rechaza opcodes sin encoder exacto.
- src/backend/regalloc.rs: linear scan con registros de argumentos reservados y scratch dedicados; valores vivos a través de calls respetan caller-clobbers.
- src/backend/encode.rs: parámetros de entrada y no-entry, calls directos locales, resultados, stack args, frames/alineación, extensión signed/unsigned, ramas, edge stubs y traps para el subset admitido. Las llamadas externas siguen rechazadas; block params no-entry se admiten para el subset escalar.
- src/backend/object_writer.rs: ELF64 ET_REL y wrapper main para el pipeline ejecutable. Las llamadas intra-módulo se resuelven antes de serializar; no hay relocation sections externas.
- src/main.rs: aflyx build <source> <target> <output>; Clang puede seleccionarse con AFLYX_CLANG. El comando obj sigue generando un objeto sin wrapper de proceso.
- examples/native_call.aflyx: fixture de nueve argumentos, incluidos dos slots overflow; el noveno valor se compara con el esperado mediante un loop sentinel bajo timeout, por lo que un retorno incorrecto falla el smoke.
- AArch64 tiene tests de bytes para llamadas y stack args; no se declara ejecución nativa Android hasta correr el artefacto en Termux/Bionic real.

### Próximo orden B09

1. B09.2/B09.3: ampliar legalización/Machine IR y CFG/SSA a todos los patrones (múltiples predecesores, loops anidados, irreducible CFG); differential tests de block parameters, parallel copies, critical edges y contratos.
2. B09.6: relocations ELF externas, símbolos/visibilidad, PLT/GOT y datos/rodata; mantener la auditoría readelf/objdump y separar calls locales de imports.
3. B09.7: ejecución nativa Android ARM64/Bionic en Termux con toolchain/sysroot correcto; probar argv/env/exit status y no solo el wrapper mínimo.
4. B09.8: DWARF, unwind, stack traces y símbolos de depuración.
5. ABI general: agregados, floats, vectores, variádicos, FFI y compatibilidad externa, cada uno con tests diferenciales.

## 23. Rendimiento — requisito transversal del compilador y del lenguaje

**Objetivo:** Aflyx debe ser muy rápido tanto al compilar como al ejecutar binarios nativos, sin sacrificar seguridad, contratos, efectos/capacidades, ownership futuro, tipos exactos y aproximados, matemática/ciencia, IA/ML, UI/UX, concurrencia estructurada ni portabilidad.

### 15.1 Dos presupuestos independientes
1. **Compilador:** latencia CLI, throughput de análisis, memoria, compilación fría/caliente/incremental y coste de verificación.
2. **Programa:** latencia/throughput nativo, asignaciones, memoria, paralelismo, tamaño de binario y eficiencia por target.

### 15.2 Reglas no negociables
- Medir antes de atribuir mejoras.
- El camino normal no repite etapas ni reconstruye IR ya disponible.
- El análisis es lineal o cercano a lineal salvo algoritmos con coste documentado.
- Reutilizar parse, resolución, HIR, MIR, CFG y pruebas dentro de una sesión.
- Incrementalidad por hashes de contenido y dependencias con invalidación transitiva determinista.
- Paralelizar solo unidades independientes y mantener diagnósticos deterministas.
- Separar modo de desarrollo rápido, verificación estricta y release sin cambiar garantías.
- Eliminar checks contractuales solo con estado PROVEN; UNKNOWN conserva checks o impide build según política.
- Fast paths numéricos preservan NumericContract y usan fallback exacto/seguro.
- Cada optimización MIR/backend se prueba diferencialmente contra MIR O0/intérprete y por target.
- No introducir cachés globales no versionadas ni invalidación basada solo en nombre/mtime.
- No fijar umbrales de rendimiento antes de medir baseline en hardware declarado.

### 15.3 Primeras mejoras
- apply_layout calcula líneas con un cursor monotónico, sin volver a recorrer el prefijo completo por cada línea.
- El lexer no reserva String para palabras clave; el parser mueve los tokens consumidos en lugar de clonar sus payloads.
- La CLI conserva la MIR validada en check/run/vc/verify y no repite HIR→MIR.
- Benchmark de pipeline determinista y fases separadas.
- Mantener benchmark numérico y extenderlo con cargas reales de ciencia/IA/UI cuando sus runtimes existan.

### 15.4 Estado
La rama B09 incorpora cuatro optimizaciones estructurales (cursor lineal, menos asignaciones de palabras clave, movimiento de tokens y reutilización MIR) y compiler_pipeline; faltan CI del SHA y medición local Termux/Linux. No hay cifras comparativas ni compilación incremental terminada. B14 sigue pendiente en su alcance completo.


## 24. Madurez profesional del frontend e IR (auditoría 2026-12-25)

**Base inspeccionada:** rama `work/b09-foundation`, HEAD `db2cee4e23ff74a36a489b607d53d83e9bf0fd20`. Esta auditoría de código/documentación no es validación Rust ni CI.

Documentos normativos añadidos:
- `docs/14_FRONTEND_ARCHITECTURE.md`: comparación con rustc, Swift, Go, Clang y LLVM; auditoría de lexer/parser/diagnósticos/resolución/semántica; invariantes y gates medibles.
- `docs/15_IR_DESIGN_AND_ACCEPTANCE.md`: responsabilidades y contratos de HIR, THIR opcional, MIR, LIR, Machine IR, pass manager y criterios de cierre B09.

### Dictamen vigente

| Componente | Dictamen | Brecha prioritaria |
|---|---|---|
| Lexer | Base Unicode XID/NFC y escapes validados en CI #902; no nivel líder todavía. | Seguridad de comentarios/confusables, fidelidad raw/cooked, fuzzing y límites. |
| Parser | Precedencia unaria corregida, comas finales y recuperación básica validadas en CI #902; gramática general incompleta. | Alinear tokens con AST/gramática completa, recuperación por categorías, golden AST/diagnósticos y fuzzing. |
| Diagnósticos | Spans y mensajes básicos disponibles. | SourceId, labels, notes/help, codes, fix-its y columnas Unicode/display correctas. |
| Semántica | Tipos canónicos; tablas de funciones, scopes, parámetros, referencias, asignaciones, inferencia de retornos, efectos y owners CFG usan `SymbolId` en el pipeline principal (PR #15, CI #950/#951). | Producción directa de `TypeckResults`, ajustes/coerciones, estados ErrorType/InferVar/DynamicType, módulos, genéricos, ADTs y reglas composicionales. |
| HIR/MIR/LIR/B09 | HIR almacena `HirExprId`; Typeck produce resoluciones y ajustes; MIR materializa casts SSA. B09 codifica calls locales, ABI entero/bool con registros/pila, block params/parallel copies, ELF/build Linux y smoke de merge/loop en el subset. | Relocations externas, ABI FFI/floats/agregados, CFG diferencial amplio, ejecución Termux/Bionic, unificación Typeck, ErrorType/InferVar, módulos y tipos compuestos. Evidencia CI #1032 en PR #16. |
| MIR | CFG/SSA y verifier existente. | Places, memoria, inicialización, ownership/moves/borrows/drops, efectos y calls con edges de error. |
| LIR | Todavía espejo de MIR; verify reutiliza MIR verifier mediante adaptador. | LIR primitiva tipada, verifier propio, legalizer y separación Machine IR. |
| THIR | No implementada; no necesaria para el subset actual. | Crear sólo al introducir patrones/coerciones/métodos/closures/async que exijan typed desugaring. |

### Orden de ejecución en paralelo

1. **B09:** priorizar relocations externas ELF, símbolos/visibilidad, ABI general y ejecución real Android ARM64/Bionic; ampliar pruebas diferenciales de block parameters/parallel copies, spill/reload/frame, CFG y preparar DWARF/unwind.
2. **LIR:** definir opcodes tipados y etapas neutral/legalized; retirar el espejo de MIR sin perder NumericContract, efectos ni source provenance.
3. **MIR:** diseñar Places/projections y operaciones de memoria/ownership antes de añadir borrow checker; construir verifier y dataflow analyses en incrementos independientes.
4. **HIR/Typeck:** hacer que el checker emita directamente `TypeckResults` con IDs owner-local de expresión, resolución de operadores y ajustes/coerciones explícitos; ampliar tipos compuestos manteniendo control estructurado y spans. La migración de lookup por SymbolId está implementada en PR #15; su validación se registra allí.
5. **THIR:** preparar interfaces de lowering por body y source mapping; diseño/aceptación en `docs/19_CANONICAL_TYPES_AND_THIR.md`, sin añadir representación redundante hasta que una feature concreta lo requiera.
6. **Frontend:** gates de Unicode, recuperación, diagnósticos, gramática y fuzzing antes de ampliar sintaxis.

### Regla de aceptación

Cada cambio debe actualizar el documento de su capa, tests y corpus; indicar evidencia, SHA, límites y criterios que faltan. Ninguna capa se etiqueta como profesional/completa por similitud de diseño. Se requiere verifier, pruebas positivas/negativas, fuzz/property tests, determinismo, benchmarks y CI del SHA exacto. No se inicia CI mientras el candidato no haya pasado validación local con Rust toolchain disponible.


## 14. Auditoría de Typeck y política de validación — 2026-12-26 (snapshot previo a PR #15; diagnóstico de SymbolId supersedido)

### Dictamen Typeck

La auditoría confirmó que `TypeckResults::from_hir` construye un índice/verifier después de que semantic/HIR asignan tipos; esto sigue vigente. La observación de que el checker conservaba `HashMap<String, Binding>` y funciones por nombre quedó supersedida por la migración implementada en PR #15. Este apartado conserva el diagnóstico histórico; el estado actual se registra en la sección 17.

Siguiente bloque obligatorio:
1. Migrar cada lookup semántico a SymbolId, usando Resolution para referencias/declaraciones; los nombres quedan sólo para diagnósticos.
2. Añadir identidad owner-local a las expresiones de la IR consumida por typeck, separando esa identidad local de las claves persistentes de incrementalidad.
3. Hacer que el checker emita directamente TypeckResults por body, incluyendo tipos, resolución de llamadas/operadores y ajustes/coerciones explícitos.
4. Separar ErrorType, InferVar y DynamicType; prohibir Unknown en HIR/MIR aceptadas.
5. Hacer que MIR requiera HIR y TypeckResults verificados; mantener verifier independiente y tests negativos.
6. Introducir THIR sólo cuando una feature semántica real necesite typed desugaring.

### Política de CI en flujo GitHub-only

Cuando el entorno de desarrollo sea GitHub-only y no exista toolchain Rust local disponible, no se debe fingir una validación local. Antes de abrir un run:
- inspeccionar diff completo y dependencias;
- comprobar que el cambio es coherente con la especificación y el estado de la rama;
- revisar que el fixture cubre el contrato y que no contradice keywords/reglas del lenguaje;
- aplicar formato estático/documental y revisar whitespace;
- agrupar todos los cambios del bloque en un único commit candidato.

Después se permite una sola ejecución completa de GitHub Actions sobre el SHA candidato. Se espera a que terminen Linux y Android ARM64/Bionic, se leen logs de todos los gates y sólo se declara VALIDADO el SHA exacto si todos pasan. Si falla, se corrige el conjunto completo antes de iniciar otro run. No usar [skip ci], no relanzar jobs que ya pasaron salvo que haya una razón concreta, y nunca presentar el éxito de un SHA anterior como evidencia del nuevo.


## 15. Consolidación de PR y actualización de Typeck — 2026-12-26

### Estado de integración GitHub

- PR #12 (B09 Foundation) y PR #13 (B09 Professional) quedaron cerradas como supersedidas por PR #14. Sus módulos y cambios de backend permanecen en el árbol consolidado; no se descartó su trabajo.
- PR #14 quedó fusionada en `main` mediante `c31c17b7f0115cd353c32173c59ce998e56fc09d`; el estado y la evidencia final de integración se detallan en la sección 16. Este apartado conserva el snapshot de revisión previo al merge.

### Actualización de Typeck

El verifier independiente ahora rechaza dos clases adicionales de corrupción/incompletitud de metadatos:
1. Una asignación cuyo destino `SymbolId` no tiene tipo en `SemanticModel`; antes ese caso podía pasar sin diagnóstico.
2. Una discrepancia entre la presencia/ausencia del tipo de retorno en HIR y en la firma semántica; antes sólo se comparaban los casos en que ambos eran `Some`.

Se añadieron dos pruebas negativas específicas. La suite del SHA anterior pasó 743/743.

**Estado del bloque:** Typeck sigue PARCIAL, no CERRADO. Esta mejora fortalece el verifier de frontera; no convierte todavía a `TypeckResults` en productor directo del checker.

### Bloque siguiente (histórico) — migración semántica a SymbolId

La migración descrita a continuación quedó implementada en PR #15 y está integrada en `main`; se conserva como registro del alcance ejecutado. La siguiente implementación ya no debe repetir este bloque.
- tabla de funciones y firmas internas a `HashMap<SymbolId, FunctionInfo>`;
- scopes locales y parámetros a `HashMap<SymbolId, Binding>`;
- inicialización/duplicados locales a conjuntos de `SymbolId`;
- referencias de variables y llamadas mediante `Resolution::reference_at`;
- declaraciones mediante `Resolution::declaration_at`;
- inferencia de retorno y contratos usando la misma resolución, sin reintroducir búsquedas por nombre.

Los nombres fuente se conservan únicamente para diagnósticos y presentación. La migración debe cubrir shadowing, ramas, bucles, recursión, llamadas forward, parámetros, contratos y principal con tests positivos/negativos. No se aceptará una migración parcial que deje rutas semánticas resolviendo por nombre.

Después: IDs owner-local de expresión en HIR, emisión directa de `TypeckResults`, representación explícita de coerciones/ajustes y separación de `ErrorType`, `InferVar` y `DynamicType`. THIR sigue diferida hasta que una feature semántica real requiera typed desugaring.


## 16. Integración de la base consolidada en main — 2026-12-26

- PR #14 quedó fusionada en `main` mediante merge commit `c31c17b7f0115cd353c32173c59ce998e56fc09d`.
- El árbol del merge commit es idéntico al árbol del HEAD de PR validado por CI #945: `bb6b71d571d9295c33a265dc22715ddacd9177b0`. Por ello, la validación del HEAD de PR cubre exactamente el contenido incorporado; el merge no introdujo cambios de árbol.
- CI #945 SUCCESS en SHA `c3b37595776da778f663d83c261c867f3cc4532d`: 743 tests passed, 0 failed; rustfmt, Clippy estricto, compilación de todos los test targets, release, CLI smoke, diff whitespace y Android ARM64/Bionic cross-check PASS.
- PR #12 y PR #13 están cerradas como supersedidas; PR #14 está cerrada como merged. Repositorio: **0 PR abiertas**.
- `main` contiene ahora la base consolidada. El estado funcional sigue siendo parcial/experimental donde lo indica la tabla de bloques; mergear una fundación no cierra automáticamente B09, Typeck, MIR, ownership ni el lenguaje completo.
- La siguiente rama de trabajo es `work/semantic-symbolid-migration`, creada desde este merge de `main`. Su objetivo es migrar todos los entornos y lookups semánticos a `SymbolId` antes de ampliar el checker con coerciones y tipos compuestos.

### 16.1 Auditoría de rutas de resolución antes de la migración

La inspección directa de `src/semantic.rs`, `src/symbols.rs`, `src/hir.rs`, `src/typeck.rs` y los consumidores de `Resolution` confirma que el alcance debe incluir también estas rutas:

- `semantic.rs` mantiene `HashMap<String, FunctionInfo>`, `HashMap<String, Binding>` y `HashSet<String>` para funciones, scopes e invalidación local. Esto permite que el checker vuelva a resolver por texto aunque ya exista `Resolution`.
- La inferencia de retornos no anotados (`collect_return_candidates`, `function_return_candidates`, `infer_unannotated_return_types`) vuelve a recorrer nombres. No basta con migrar `analyze_statements`: la inferencia debe usar los mismos IDs de declaración/referencia.
- `inferred_return_type_names` exporta inferencia por nombre y `hir.rs::lower_program` la consume como fallback. Debe reemplazarse por resultados de retorno indexados por `SymbolId`, compartiendo la misma resolución que el checker; no debe quedar una segunda ruta semántica paralela.
- Las llamadas a funciones deben obtener el ID con `Resolution::reference_at(callee.span().start)`. Los nombres de los intrínsecos numéricos/científicos siguen siendo una clasificación explícita de builtins, no una búsqueda de funciones definidas por el usuario.
- Las declaraciones locales y parámetros se identifican con `declaration_at(span.start)`; las referencias de lectura y destinos de asignación con `reference_at(span.start)`. Un ID ausente debe producir diagnóstico interno explícito, no fallback por nombre.
- `garantiza` usa el identificador especial `resultado`, que el resolver deja deliberadamente fuera del mapa de referencias. La migración debe modelarlo como binding sintético contextual (o como un símbolo sintético con identidad inequívoca) y sólo habilitarlo en postcondiciones.
- `Resolution::parameter_symbols(function: &str)` y algunos análisis CFG/dataflow todavía seleccionan parámetros usando el nombre de la función. Esta ruta no forma parte del mapa local del checker, pero debe evaluarse al integrar el entorno semántico por IDs para evitar ambigüedad entre owners.

**Secuencia de implementación obligatoria:** primero definir el contrato de acceso por ID y las invariantes de resolución; después migrar la tabla de funciones y la inferencia de retorno; luego scopes/params/declaraciones/asignaciones/lecturas; finalmente contratos, llamadas built-in y fallback HIR. Mantener el verifier HIR independiente y agregar pruebas que demuestren que un nombre sombreado nunca cambia el símbolo consultado.

**Criterio de salida:** no queda lookup semántico de variables o funciones definidas por el usuario mediante `HashMap<String, ...>`; la inferencia de retorno y HIR consumen resultados por ID; no hay fallback silencioso si falta una asociación; todas las pruebas de shadowing, ramas, bucles, recursión, llamadas forward, parámetros, contratos y principal pasan. La ejecución CI se reserva para un SHA candidato único después de revisar el diff completo, dado que el flujo disponible es GitHub-only.

### 16.2 Migración semántica a SymbolId — implementación en PR #15

**Rama:** `work/semantic-symbolid-migration`.
**Estado:** COMPLETADO, VALIDADO E INTEGRADO en `main` mediante commit `20c2652b30e810e2b7f692aad1cce797ca53539d`; PR #15 fusionada. CI #950 validó el SHA de PR y CI #951 validó el commit integrado.

Cambios realizados:

- `semantic.rs`: tablas de funciones y bindings, scopes, conjuntos de locales inválidos y declaraciones del bloque pasan a `SymbolId`. Lecturas y destinos de asignación usan `Resolution::reference_at`; declaraciones y parámetros usan `declaration_at`. La inferencia iterativa de retornos, incluidas llamadas forward y recursión, comparte la misma resolución y devuelve `HashMap<SymbolId, Option<Type>>`.
- `hir.rs`: `lower_program` consume la inferencia de retorno por ID; se elimina la API de retorno inferido por nombre.
- `symbols.rs`: cada símbolo local/parámetro conserva `owner_symbol`; `parameter_symbols` recibe el ID de la función en vez de su nombre.
- `cfg.rs`, `dataflow.rs`, `interval.rs`, `congruence.rs` y `relational.rs`: CFG conserva el offset de declaración de su función y los análisis del pipeline recuperan parámetros mediante su SymbolId. El nombre del CFG queda sólo como etiqueta/diagnóstico. El API histórico `dataflow::analyze` sigue ofreciendo el resultado name-keyed por compatibilidad, pero el pipeline usa `analyze_with_symbols`/`analyze_with_feasible_edges`.
- `effects.rs`: el grafo de llamadas y las firmas de efectos se indexan por SymbolId y reutilizan la resolución compartida; los builtins sin símbolo no se confunden con funciones definidas por el usuario.
- `resultado`: se representa con un binding sintético reservado exclusivamente al contexto de postcondición. Una variable local normal llamada `resultado` conserva su propio SymbolId.

Pruebas nuevas:
- dos declaraciones sombreadas conservan IDs diferentes y cada referencia apunta a la declaración correcta;
- inferencia de retornos con llamadas adelantadas y recursión queda indexada por ID y HIR puede consumirla;
- `resultado` local no se confunde con el binding sintético de `garantiza`;
- los parámetros se asocian al SymbolId propietario de su función;
- el análisis de efectos cubre llamadas adelantadas.

**Gates de validación:** CI #950 SUCCESS sobre el SHA de PR #15 y CI #951 SUCCESS sobre el commit integrado en `main`; 747 pruebas aprobadas según el registro de PR #15. Linux: rustfmt, Clippy estricto, compilación de test targets, suite, release, CLI smoke y diff whitespace PASS. Android ARM64/Bionic cross-check PASS (compilación cruzada, no ejecución nativa Termux). Typeck aún no produce directamente todos los `TypeckResults`; faltan IDs owner-local almacenados en HIR, coerciones explícitas, `ErrorType`/`InferVar`/`DynamicType` y tipos compuestos.


## 17. Estado vigente después de PR #15 — 2026-12-26

### Base integrada y evidencia

- `main` apunta al SHA `20c2652b30e810e2b7f692aad1cce797ca53539d` (`refactor: migrate semantic analysis to SymbolId`).
- PR #14 (frontend + B09 consolidado) y PR #15 (migración semántica SymbolId) están fusionadas. No se debe continuar sobre la rama histórica `work/frontend-foundation`.
- CI #950 validó la PR #15 con 747 pruebas aprobadas y 0 fallidas; CI #951 volvió a validar el SHA integrado en `main`. El run #951 terminó SUCCESS en ambos jobs: Linux x86_64 y Android ARM64/Bionic. Linux pasó formato, Clippy -D warnings, compilación de todos los test targets, suite, release, CLI smoke y diff whitespace. Android pasó el cross-check de compilación Rust para Bionic; no demuestra ejecución nativa de programas Aflyx en Termux.
- La migración principal a `SymbolId` está implementada: scopes/bindings, tabla de funciones, parámetros, declaraciones, referencias, asignaciones, inferencia de retornos, efectos y asociación de parámetros CFG. El API legado `dataflow::analyze` conserva claves de texto por compatibilidad; el pipeline usa análisis conscientes de símbolos.
- El estado general del lenguaje sigue EN DESARROLLO. El merge no cierra frontend completo, Typeck, ownership, MIR, LIR, B09 ni runtime.

### Auditoría Typeck después de PR #15

- `TypeckResults::from_hir` todavía se ejecuta después de que HIR ya trae tipos. Indexa expresiones por body con IDs ordinales de recorrido y verifica coherencia semántica; no es aún el productor de resultados del checker.
- Los `ExprId` no están almacenados en cada `HirExpr`; son reproducibles sólo mientras no cambie el orden/estructura de recorrido del body. No deben presentarse como IDs persistentes entre ediciones ni como claves de query incremental.
- La frontera Typeck valida firmas, parámetros, tipos de símbolos, referencias, llamadas, asignaciones, retornos y condiciones. Esta etapa añade verificación independiente de operadores unarios/binarios para detectar HIR corrupta incluso cuando el SemanticModel de origen sea válido.
- Pendientes: identidad owner-local explícita en HIR; emisión de tipos/resultados durante el checker; resolved callee/operator metadata; ajustes/coerciones explícitos; separación de ErrorType, InferVar y DynamicType; tipos compuestos y módulos. THIR se mantiene diferida hasta que una feature real requiera desazucarado tipado.

### Trabajo en curso: endurecimiento del verifier de operadores

Rama `work/typeck-verifier-hardening`, creada desde el SHA de `main` indicado arriba. El cambio añade comprobación independiente de compatibilidad para operadores unarios y binarios y tests negativos que mutan el tipo HIR de esas expresiones. La PR y la validación CI de este incremento se registrarán después del preflight completo; no declarar VALIDADO este trabajo antes del run sobre su SHA exacto.

### Orden siguiente, sin duplicar trabajo ya cerrado

1. Cerrar el endurecimiento del verifier de expresiones y ampliar mutation tests a literales, llamadas, retornos y condiciones.
2. Diseñar e implementar IDs owner-local almacenados en HIR, separados de fingerprints de incrementalidad; medir coste de memoria y lookup.
3. Hacer que el checker emita directamente resultados por body (tipos, resolución de llamadas/operadores y estados de error), sin reconstruirlos recorriendo HIR.
4. Introducir ajustes/coerciones sólo cuando las reglas de tipos del lenguaje los definan; mantener una tabla explícita de conversiones y materializaciones.
5. Separar ErrorType/InferVar/DynamicType y bloquear la entrada de tipos de recuperación a HIR/MIR validada.
6. Ampliar HIR y el modelo canónico con tipos compuestos/ADTs/genéricos sólo con reglas semánticas, verifier, lowering y tests completos.
7. Crear THIR únicamente cuando patterns, coerciones, closures, temporales/drop, places/borrows o async hagan necesaria esa frontera.

## 18. IDs owner-local de expresión HIR — implementación en PR #16

**Rama:** work/typeck-verifier-hardening.
**Estado:** identidad owner-local, TypeckResultsBuilder y materialización de casts en MIR/LIR implementados. CI #1032 valida el snapshot actual (780 tests), incluidas llamadas locales, argumentos overflow, block params/parallel copies, critical edges y smoke Linux merge/loop. Siguen pendientes relocations externas, ABI general y ejecución Termux/Bionic.

- Cada HirExpr contiene HirExprId { owner, local }; el owner distingue funciones mediante SymbolId y el bloque principal.
- HirLowerer::lower_expr asigna el ID al entrar en cada expresión, antes de bajar operandos/argumentos. El contador se reinicia por función y por principal; cubre contratos, cuerpos, ramas, bucles y operandos anidados, sin recorrido mutador post-lowering.
- TypeckResultsBuilder reserva el slot junto al ID y registra tipo, `CallResolution`, `OperatorResolution` y `Adjustment` al terminar `lower_expr`. `lower_with_typeck` vuelve a verificar HIR/Typeck antes de crear MIR. MIR consume `Adjustment`: promociones y casts explícitos se convierten en `NumericCast` SSA con origen/destino, clase de conversión y `NumericContract`; LIR y round-trip preservan el cast. El intérprete ejecuta el cast. `from_hir` permanece como compatibilidad/prueba.
- El agotamiento del rango u32 se convierte en diagnóstico con span, no en panic.
- Las sustituciones temporales de expresiones usadas por el análisis de contratos preservan el ID de origen, pero no se insertan de nuevo en HIR.
- Los IDs son locales a owner y a una compilación. No son claves persistentes ni sustituyen fingerprints/versiones de queries para compilación incremental.
- CI #984 SUCCESS: 753 tests aprobados; rustfmt, Clippy -D warnings, compilación de test targets, suite, release, CLI smoke, diff whitespace y Android ARM64/Bionic cross-check PASS. Android es compilación cruzada, no ejecución nativa Termux.
- CI #997 SUCCESS: 758 tests aprobados sobre el último HEAD documental `70c87d79fcecb44dd008a7eaadfb3f25ce4bf73e`; no valida correcciones de backend posteriores.

**No está terminado Typeck/B09:** TypeckResultsBuilder, casts MIR/LIR, calls directos, ABI escalar con argumentos por pila, block params/parallel copies y build/link/run Linux están implementados en el subset. Faltan relocations externas, ABI de agregados/floats/FFI, CFG diferencial amplio, runtime general y ejecución nativa Termux. semantic.rs todavía no es el productor único; faltan unificación del checker, ErrorType/InferVar/DynamicType y tipos compuestos.

**Preflight obligatorio antes de aceptar:** rustfmt; Clippy -D warnings; compilación de todos los test targets; suite completa; release; CLI smoke; diff whitespace; cross-check Android ARM64/Bionic. No declarar PASS hasta que ambos jobs terminen sobre el SHA exacto. El cross-check Android no equivale a ejecución nativa de programas Aflyx en Termux.

### Próxima secuencia técnica

1. **PARCIALMENTE COMPLETADO:** `TypeckResultsBuilder` registra tipos por body durante HIR lowering y conserva `HirExprId`; el siguiente paso es unificar la producción con el checker AST de `semantic.rs` para evitar decisiones de tipos duplicadas.
2. **COMPLETADO:** builder privado con reserva/completado de slots, finalización única y `verify_hir` independiente; evitar estados parciales observables por MIR.
3. **COMPLETADO EN TYPECK:** registrar `CallResolution` y `OperatorResolution` mediante IDs, firmas y enums tipados, no strings ni búsquedas tardías.
4. **COMPLETADO:** MIR consume `OperatorResolution`/`CallResolution` y `Adjustment`; LIR preserva estos datos y el round-trip los conserva.
5. **COMPLETADO EN MIR/LIR:** consumir `Adjustment` y materializar conversiones en `NumericCast` SSA, con verificación de origen/destino/clase/contrato; conservar y ejecutar el cast en LIR/intérprete.
6. **COMPLETADO PARCIAL EN B09:** ampliaciones enteras exactas, parámetros de entrada/no-entry, calls directos, argumentos por registros/pila, frames, parallel copies cycle-safe, critical edges y build/link/run Linux del subset. **SIGUIENTE B09:** relocations externas, ABI general, CFG diferencial, runtime y ejecución Termux/Bionic; narrowing y float quedan después.
7. Retirar strings de operadores del MIR/LIR ejecutable y mantener sólo enums/resoluciones tipadas.
8. Separar ErrorType, InferVar y DynamicType y hacer que HIR/MIR validadas rechacen estados no resueltos.
9. Añadir benchmarks por body para coste de asignación de IDs, lookups y producción de resultados antes de introducir interning global o un query engine.
10. Mantener THIR diferida hasta que coerciones, patrones/ADTs, closures/capturas, temporales/drop, places/borrows o async requieran typed desugaring.

### Referencias primarias

- rustc HIR IDs y owners: https://rustc-dev-guide.rust-lang.org/hir.html
- rustc incremental compilation y fingerprints: https://rustc-dev-guide.rust-lang.org/queries/incremental-compilation-in-detail.html
- rustc MIR: CFG sin expresiones anidadas y tipos explícitos: https://rustc-dev-guide.rust-lang.org/mir/index.html
- Rust MIR casts (`Rvalue::Cast`): https://doc.rust-lang.org/stable/nightly-rustc/rustc_middle/mir/enum.Rvalue.html
- Swift compiler/SIL pipeline: https://www.swift.org/documentation/swift-compiler/ y https://github.com/swiftlang/swift/blob/main/docs/SIL/SIL.md
- Swift Type Checker: https://github.com/swiftlang/swift/blob/main/docs/TypeChecker.md
- MLIR Dialect Conversion: https://mlir.llvm.org/docs/DialectConversion/


## 19. Criterio de completitud y competitividad del lenguaje

El objetivo de Aflyx es un lenguaje general, seguro, eficiente, verificable, científico y multiplataforma. El estado actual no permite declararlo completo ni competitivo frente a lenguajes maduros. La auditoría comparativa identifica como gates pendientes:

- gramática normativa versionada, semántica de evaluación y compatibilidad por edición;
- sistema de tipos completo (ErrorType/InferVar, ADTs, genéricos, traits, bounds, closures, const generics);
- ownership/moves/borrows/lifetimes/drop y FFI seguro;
- efectos/capacidades, errores tipados, async y concurrencia estructurada;
- MIR ownership-aware, borrow checker, query engine incremental y verificación de contratos con resultados PROVEN/REFUTED/UNKNOWN;
- backend con ABI completa, codegen por ISA, object/link, unwind/debug info, optimización, SIMD y legalización de tipos amplios;
- stdlib estable, package manager, build system, formatter, LSP, debugger, profiler y documentación;
- biblioteca científica de unidades, precisión, intervalos, complejos, tensores, cálculo/AD, estadística y GPU;
- ejecución nativa verificada en cada plataforma declarada, especialmente Android ARM64/Bionic/Termux;
- benchmarks reproducibles frente a Rust, Go, Zig, C/C++, Swift, Kotlin y Python, por dominio y no con afirmaciones absolutas.

Las ideas de Rattle (contratos y backend verificado) y Blood (needs/fails, concurrencia estructurada e incrementalidad) son referencias, no equivalencia de madurez: Rattle declara research preview/no mantenido y soporte x86-64 Linux; Blood declara early pre-alpha y gaps en ownership, con Linux glibc como requisito. La investigación y las fuentes primarias se registran en docs/16_COMPILER_COMPETITIVENESS_AUDIT.md.


## 14. Orden de cierre del primer lanzamiento funcional

Este orden tiene prioridad sobre las ampliaciones de ciencia, IA, UI y multimedia. El objetivo es que un usuario pueda escribir, compilar, enlazar y ejecutar programas Aflyx reales en los targets anunciados. No se declarará lanzamiento funcional por tener un intérprete experimental o por generar objetos aislados.

1. **B09 — Camino nativo completo:** completar relocations externas, symbols/visibility, ABI de agregados/floats/FFI, runtime, unwind/debug, CFG diferencial y ejecución nativa Android ARM64/Bionic. Mantener el backend independiente de C/LLVM.
2. **B10 — Driver de build/link/run:** ampliar el driver existente con argv/env/stdout/stderr/exit codes, proyectos multi-módulo, dependencias, toolchain discovery reproducible y diagnósticos estructurados.
3. **B08/B15/B16 — Seguridad y runtime mínimo:** definir y verificar moves, préstamos, aliasing, drops, errores y efectos/capacidades antes de permitir que el código seguro acceda a memoria/recursos. Las características no implementadas deben rechazarse explícitamente.
4. **B04/B11/B12 — Proyectos utilizables:** módulos e imports reproducibles, biblioteca estándar mínima estable (texto, colecciones, errores, consola, archivos, argumentos, procesos y tiempo), gestor de proyecto y lockfile.
5. **B13/B21 — Validación real de targets:** pruebas end-to-end con ejecutables generados y ejecutados en Linux x86_64 y en Android ARM64/Bionic dentro de Termux real; pruebas diferenciales, property tests, fuzzing de lexer/parser/IR y pruebas negativas de seguridad. La compilación cruzada sola no cierra el target.
6. **B00/B23 — Release:** especificación del subset soportado, documentación ejecutable, ejemplos, versionado semántico, paquetes reproducibles, política de compatibilidad/licencias y artefactos instalables.

### Gate de lanzamiento

El primer lanzamiento funcional no se etiqueta estable hasta que, en un SHA único:
- `aflyx new`, `check`, `build`, `run`, `test`, `fmt` y `doc` tengan contratos CLI documentados y pruebas;
- un proyecto de varios módulos importe dependencias locales, compile, enlace y ejecute sin pasos manuales ocultos;
- llamadas entre funciones, parámetros, retornos, ramas, bucles y errores funcionen en código nativo;
- la biblioteca estándar permita programas de consola reales;
- el subconjunto anunciado tenga reglas completas y rechace lo no soportado;
- Linux x86_64 y Android ARM64/Bionic pasen pruebas de ejecución nativa, no solo cross-check;
- el verificador, sanitización de artefactos y pruebas diferenciales no detecten regresiones;
- el README, la gramática y los ejemplos describan exactamente lo que el compilador ejecuta.

Las funciones científicas avanzadas, GPU, UI/UX, multimedia, LSP/IDE completo y auto-hospedaje permanecen en el roadmap general, pero no bloquean un primer producto de consola útil salvo que una función se anuncie como disponible.
