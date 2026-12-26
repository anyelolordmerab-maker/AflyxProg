# Aflyx v6 — Auditoría y arquitectura de HIR, MIR y LIR

**Autoridad de alcance/estado:** [ROADMAP_MASTER.md](ROADMAP_MASTER.md).
**Propiedad:** este diseño y las representaciones internas descritas pertenecen al proyecto Aflyx.
**Estado:** auditoría de arquitectura; no declara completas las IR ni sus sistemas semánticos.

## 1. Dictamen ejecutivo

| Representación | Estado actual | Evaluación |
|---|---|---|
| HIR | Tipada, resuelta por SymbolId, conserva módulos, efectos, contratos, política numérica y spans; bloques estructurados. | Base profesional válida para el subconjunto actual, todavía insuficiente para el lenguaje general. |
| MIR | CFG explícito, SSA por parámetros de bloque, operaciones tipadas, contratos y verificador de tipos/CFG/dominancia. | Base sólida de middle-end; aún no representa memoria/ownership general ni todas las operaciones del lenguaje. |
| LIR | Traducción casi 1:1 de MIR con nombres/tipos propios, preserva contratos y CFG; selección posterior por ISA. | Prototipo de frontera MIR→backend, no una LIR low-level madura. Debe evolucionar antes de ABI general y codegen completo. |

No es profesional declarar que las tres IR están al nivel de rustc, Swift SIL, LLVM o MLIR. Sí es profesional reconocer qué invariantes ya existen, separar lo que falta y construirlo con gates verificables.

## 2. Auditoría del código actual

### 2.1 HIR (src/hir.rs)

**Lo que ya hace bien**
- Separa AST de una representación de compilador.
- Resuelve nombres a SymbolId; las referencias locales y llamadas no dependen de volver a buscar cadenas fuente.
- Expresa tipos en cada HirExpr, parámetros, retorno y declaraciones.
- Conserva módulos, tabla de símbolos, spans, necesita/falla, política numérica y pre/postcondiciones.
- Mantiene si, sino si, mientras, romper y continuar en bloques estructurados, adecuados para una IR de alto nivel.
- Tiene un validador semántico que comprueba símbolos, visibilidad, tipos, flujo de retorno, contratos y efectos duplicados.

**Brechas reales**
- HirType cubre Unidad, Booleano, enteros y dominios numéricos, Texto y Unknown; todavía no modela de forma general tipos algebraicos, structs/enums, genéricos, traits, referencias, funciones, closures ni tipos compuestos del núcleo objetivo.
- Unknown es útil durante recuperación/inferencia, pero no puede sobrevivir a una HIR validada que entre al middle-end/codegen.
- El lowering actual conserva bloques estructurados y no dispone de una etapa THIR separada para expresiones totalmente tipadas y construcciones complejas.
- Se usan String, Vec y clones de entornos al bajar ramas. Es correcto como prototipo; para compilaciones grandes se deberán medir internado de nombres/tipos, arenas y estructuras persistentes antes de optimizar.
- Los módulos existen como metadato de programa, pero imports, interfaces, visibilidad entre módulos y resolución reproducible no están cerrados.

**Conclusión HIR:** no necesita convertirse en CFG ni copiar la forma de MIR. Debe seguir siendo semántica y cercana al programa, pero con tipos completos, IDs estables, módulos resueltos y sin Unknown en el límite validado.

### 2.2 MIR (src/mir.rs, src/mir/lower.rs)

**Lo que ya hace bien**
- CFG con bloques básicos y terminadores explícitos.
- SSA de valores inmutables mediante ValueId; los parámetros de bloque representan las uniones tipo phi y hacen explícita la correspondencia por arista.
- El verificador revisa IDs, unicidad SSA, tipos, operandos, firmas de llamadas, destinos, argumentos de bloque, retornos y dominancia.
- Conserva NumericContract, tipos numéricos, spans y expresiones de contratos.
- El intérprete MIR y el generador de VCs consumen esta representación, creando una base útil para semántica ejecutable y verificación.

**Brechas reales**
- No hay modelo Place/proyección para local, dereferencia, campo, índice, sub-slice o elemento agregado.
- No hay operaciones generales de memoria, StorageLive/StorageDead, Move, Borrow, EndBorrow, Drop ni un grafo de préstamos/loans. Por tanto no existe un borrow checker de producto ni garantías completas de ownership.
- Las llamadas son operaciones dentro de bloques; faltan terminadores/edges explícitos para retorno normal, propagación de error, unwind/cancelación y ABI indirecta.
- Efectos y capacidades se conservan en HIR, pero no existe todavía un modelo completo de efectos operacionales por instrucción/edge en MIR.
- Faltan operaciones generales para aggregates, enum discriminants, pattern switches, atomics, memoria volatile, intrinsics y estado async/coroutine.
- El modelo numérico conserva políticas en operaciones aritméticas, pero dominios complejos que no bajan a hardware requieren helpers/runtime ABI o legalización explícita; no se deben representar como instrucciones enteras ordinarias.
- La depuración conserva spans, pero todavía no tiene scopes, variables, locations, inline frames ni metadatos de unwind.
- Los pases de optimización deben declarar y verificar invariantes antes/después; aún no hay pass manager de producto.

**Conclusión MIR:** la base SSA/CFG es real y está mejor que un simple AST lineal. Para alcanzar el objetivo de Aflyx necesita convertirse en una IR semántica de memoria/ownership/efectos, no solo añadir más variantes de operaciones.

### 2.3 LIR (src/backend/lir.rs, src/backend/select.rs)

**Lo que ya hace bien**
- Es una estructura propia, no expone tipos de Cranelift/LLVM.
- Solo se obtiene desde MIR verificada por lower_verified.
- Preserva tipos, IDs SSA, CFG, contratos, NumericContract y spans.
- LirProgram::verify adapta exhaustivamente a MIR y reutiliza el verificador semántico para revisar SSA, tipos, usos, dominancia, aristas y contratos incluso después de mutaciones.
- `LirUnaryOp` y `LirBinaryOp` son enums cerrados para todo el vocabulario de operadores que admite el verificador MIR; `lower_verified` convierte enums MIR→LIR mediante mapeos exhaustivos; el selector consume esos tipos, no `String`.

**Brecha arquitectónica principal**

La LIR aún copia gran parte de MirOperation, MirTerminator, tipos, bloques y contratos. Las operaciones unarias/binarias ya no guardan operadores como String: usan enums cerrados y exhaustivos, y el lowering rechaza cualquier operador desconocido. Sin embargo, la LIR sigue conservando dominios semánticos de alto nivel (BigInt, Decimal, intervalos, cuantizados) y todavía no define un conjunto de opcodes primitivos neutral-target.

Eso es una frontera útil y conservadora, pero no cumple todavía la responsabilidad de una LIR low-level profesional: operaciones primitivas tipadas, legalización explícita, memoria y layout definidos, operaciones de llamada, restricciones de máquina, y un criterio formal de legalidad por target.

**Conclusión LIR:** debe dejar de ser un espejo de MIR. Su siguiente diseño separa:
1. LIR neutral de target, con operaciones Aflyx de bajo nivel y tipos/anchuras explícitos.
2. Legalización, que expande dominios/anchos no nativos a secuencias o helpers ABI definidos.
3. Machine IR posterior a selección, con virtual registers, register classes, fixed constraints, call clobbers, frame indices, relocations y debug locations.
4. Encoder/object writer, que consume solo Machine IR validada.

## 3. Arquitectura objetivo

~~~text
Source
  ↓
AST                 sintaxis fiel + spans + recuperación
  ↓
HIR                 símbolos/tipos/efectos/contratos resueltos
  ↓
THIR (cuando sea necesario)
                    expresiones completamente tipadas y desazucaradas
  ↓
MIR                 CFG + SSA + Places/Projections + memoria + moves/borrows/drops
  ↓
MIR verifier        tipos + dominancia + inicialización + ownership + efectos
  ↓
MIR analyses/opts   pases verificables, VCs y preservación semántica
  ↓
LIR                 operaciones primitivas neutral-target, legalizables
  ↓
Target legalization llamadas/helpers/tipos anchos/domínios numéricos
  ↓
Machine IR          instrucciones seleccionadas + restricciones de registros/frame
  ↓
Register allocation + spill/reload + frame lowering
  ↓
Object/relocations + linker/runtime + debug/unwind
~~~

### ¿Añadir THIR?

No se añadirá por moda ni para copiar Rust. HIR→MIR directo puede seguir siendo correcto para el subconjunto actual. THIR se vuelve necesaria cuando Aflyx tenga pattern matching exhaustivo, coerciones complejas, métodos/overloads, closures, async/await o construcciones que necesiten una representación totalmente tipada y desazucarada sin contaminar HIR ni complicar MIR. En ese momento se define un contrato pequeño y verificable para la etapa.

## 4. Invariantes obligatorios por frontera

| Frontera | Invariantes que deben validarse |
|---|---|
| AST→HIR | cada referencia resuelta; tipos finales conocidos; visibilidad y firmas; spans/source IDs válidos; efectos/contratos bien tipados. |
| HIR→MIR | semántica de evaluación preservada; CFG completo; todos los retornos y errores representados; SSA y aristas correctas; contratos vinculados a valores/parámetros. |
| MIR verifier | dominancia y tipos; aristas/argumentos; inicialización; moves/borrows/drops; aliasing; efectos/capacidades; reglas numéricas; memoria y concurrencia. |
| MIR pass→MIR | precondiciones del pase; invariantes preservadas; re-verificación; translation validation diferencial cuando sea viable. |
| MIR→LIR | ninguna operación de alto nivel queda implícita; semántica exacta de overflow/redondeo/traps/unidades; helpers explícitos; source map preservado. |
| LIR→Machine IR | target legality total; restricciones de ISA/ABI explícitas; no quedan opcodes ilegales; registros fijos y clobbers descritos. |
| Machine IR→objeto | todos los virtuales asignados; spills/reloads y frames válidos; relocations completas; símbolos/sections/alineación correctos; unwind/debug consistentes. |

Reglas:
- Una IR que falla su verifier nunca entra a la siguiente etapa.
- Ningún pase puede tratar UNKNOWN como PROVEN.
- Las conversiones deben ser exhaustivas; una operación no soportada falla explícitamente, no se aproxima silenciosamente.
- Cada valor/instrucción mantiene ubicación de fuente o una procedencia trazable.
- Los dumps de IR deben ser deterministas para debugging y regresiones.
- Los IDs internos deben evitar depender de nombres de usuario o índices accidentales cuando el módulo crezca.

## 5. Rendimiento sin sacrificar semántica

- Usar IDs compactos e internado para símbolos, strings y tipos cuando las mediciones lo justifiquen.
- Arenas por compilación/unidad y almacenamiento compacto de nodos para reducir asignaciones/clones.
- Separar datos inmutables compartidos de resultados por función; evitar clonar scopes completos al bajar ramas.
- Construir CFG/SSA en una pasada cuando sea posible; análisis incrementales/worklists para evitar recomputaciones globales.
- Cachear resultados por identidad/hash de unidad y dependencias, con invalidación transitiva correcta.
- Ejecutar funciones/módulos independientes en paralelo solo con diagnósticos deterministas.
- Cada optimización debe tener benchmark y prueba de preservación; fast paths numéricos mantienen contratos y fallback.

No se adoptará interning, arenas o paralelismo a ciegas: medir asignaciones, bytes por nodo, tiempo por etapa y coste de invalidación primero.

## 6. Orden de implementación

1. **B09 inmediato:** completar frame emission, spill/reload, block-argument parallel copies y ABI; LIR actual se mantiene como interfaz provisional pero documentada como tal.
2. **B04:** cerrar tipos compuestos, módulos e interfaces; mantener HIR como representación semántica estable.
3. **B05/B15:** introducir Places/Projections, moves, borrows/loans, storage lifetime y drops; después checker de ownership y efectos operacionales.
4. **B05:** expandir MIR terminators y operaciones de error/unwind/async conforme se incorporen al lenguaje.
5. **B09:** diseñar LIR low-level v1 con opcode enums tipados, legalización y verifier completo; separar Machine IR.
6. **B14:** pass manager MIR/LIR, canonicalization, análisis reutilizables y translation validation.
7. **B13:** fuzzing de cada IR/verifier, generadores de CFG/SSA inválidos, pruebas diferenciales MIR interpreter↔backend.

## 7. Gates de aceptación

Una IR no se declara madura por cantidad de structs ni por compilar. Cada gate requiere:
- especificación de semántica e invariantes;
- verifier adversarial independiente;
- tests positivos, negativos, límites, CFG irreducible y bloques inalcanzables;
- fuzz/property tests y reducción de casos;
- dumps reproducibles;
- validación de lowering con tests de preservación;
- benchmarks de tiempo/memoria en corpus real;
- CI verde en el SHA exacto y cross-check Android ARM64/Bionic cuando la etapa afecte el target.

## 8. Referencias primarias

1. Rust compiler pipeline: https://rustc-dev-guide.rust-lang.org/overview.html
2. Rust MIR borrow checking: https://rustc-dev-guide.rust-lang.org/borrow_check.html
3. LLVM IR Language Reference: https://www.llvm.org/docs/LangRef.html
4. Swift SIL and Ownership SSA: https://github.com/swiftlang/swift/blob/main/docs/SIL/SIL.md
5. Go compiler pipeline and SSA: https://go.dev/src/cmd/compile/README
6. MLIR Language Reference: https://mlir.llvm.org/docs/LangRef/
7. MLIR Dialect Conversion: https://mlir.llvm.org/docs/DialectConversion/
8. MLIR Canonicalization: https://mlir.llvm.org/docs/Canonicalization/

Fuentes consultadas el 25-12-2026. Las referencias muestran diseños y decisiones de proyectos reales; no son estándares universales ni sustituyen la semántica normativa propia de Aflyx.


## Documentos relacionados

- Auditoría del frontend, lexer/parser/diagnósticos y gates: [docs/14_FRONTEND_ARCHITECTURE.md](14_FRONTEND_ARCHITECTURE.md).
- Contratos de HIR/THIR/MIR/LIR y aceptación: [docs/15_IR_DESIGN_AND_ACCEPTANCE.md](15_IR_DESIGN_AND_ACCEPTANCE.md).


### Incremento LIR tipada — 2026-12-26

- Añadidos `LirUnaryOp` y `LirBinaryOp`, enums cerrados con conversión explícita desde el vocabulario MIR validado.
- Cubren negación, casts, operaciones lógicas, trascendentales, conjugación, aritmética, shifts, comparaciones, operadores lógicos, constructores complejo/intervalo/racional.
- `lower_verified` ahora falla con `UnsupportedOperator` si un operador no tiene representación LIR; ya no copia texto libre a la IR.
- El selector consume enums tipados; sólo convierte a spelling en mensajes de diagnóstico y en el adaptador de verificación LIR→MIR.
- Tests: tabla exhaustiva de operadores y lowering MIR→LIR para logical-not.
- Límite: esto cierra el tipado de operadores, no la LIR low-level. Aún faltan opcodes primitivos, memoria/layout, legalización, verifier independiente y Machine IR.


### Incremento HIR tipada — operadores (2026-12-26)

- `HirExprKind::Unary/Binary` ya no almacena spellings `String`; usa `HirUnaryOp` y `HirBinaryOp`.
- El lowering desde AST convierte explícitamente cada operador y genera un nodo de error/diagnóstico si no existe representación.
- Los operadores de HIR tienen variantes cerradas y spelling canónico sólo para interoperar con el contrato MIR provisional.
- Las validaciones y evaluaciones constantes operan sobre la representación tipada.
- La frontera HIR→MIR conserva aún strings en `MirOperation`; su conversión tipada será el siguiente cambio, no se declara cerrada.


### Integración de HIR tipada con análisis de contratos

- El evaluador simbólico de contratos consume `HirUnaryOp`/`HirBinaryOp`, no compara enums con spellings.
- Se añadió `HirUnaryOp::Positive`; unary plus es identidad en lowering ejecutable MIR y se conserva como nodo tipado en HIR/contratos.
- El spelling se usa únicamente en los límites de serialización/representación simbólica heredada.


### Incremento MIR — operadores ejecutables tipados (2026-12-26)

- `MirOperation::Unary/Binary` usa `MirUnaryOp`/`MirBinaryOp`, enums cerrados; los operadores ejecutables dejan de almacenar `String`.
- AST/HIR→MIR convierte exhaustivamente operadores; unary plus se baja a `Copy` y no crea una operación no definida.
- MIR verifier e interpreter consumen los enums; sólo el límite de runtime/VC convierte a spelling canónico.
- MIR→LIR usa conversiones exhaustivas entre enums de cada etapa, no parseo de strings.
- Los operadores de expresiones contractuales permanecen como AST simbólico separado y se tiparán en una etapa específica.


### Separación final de operadores HIR/MIR/LIR

- HIR y MIR tienen enums de operador independientes; MIR executable operations no conservan strings.
- Los nodos de `MirContractExprKind` permanecen como expresiones simbólicas separadas y conservan strings provisionalmente; no deben confundirse con instrucciones MIR ejecutables.
- MIR→LIR y LIR→MIR convierten mediante `From` exhaustivos entre enums, para que una variante nueva fuerce actualizar ambas fronteras.
