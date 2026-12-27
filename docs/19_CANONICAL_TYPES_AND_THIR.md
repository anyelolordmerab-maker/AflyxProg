# Aflyx v6 — tipos canónicos, semántica resuelta y preparación de THIR

**Propiedad:** Aflyx.
**Estado (2026-12-27, rama de integración B01+B02 `work/b01-b02-professional-engine`, HEAD `bd9a061ee65aeb984ea421e2481a330e2abaec99`; todavía sin CI final):** cada `HirExpr` contiene `HirExprId { owner, local }`; `TypeckResultsBuilder` produce tipos, `CallResolution`, `OperatorResolution` y `Adjustment` durante HIR lowering. `lower_with_typeck` verifica los resultados antes de MIR; MIR materializa ajustes como `NumericCast` explícitos con tipo fuente/destino, clase de conversión y `NumericContract`; LIR/round-trip e intérprete preservan y ejecutan el cast. La selección/codificación x86-64 y AArch64 cubre ampliaciones enteras exactas de 8/16/32 bits **a 64 bits**. Los loads inmediatos validan el rango declarado y canonicalizan signed/unsigned en registros de 64 bits; el opcode de extensión conserva el signo del tipo fuente. El selector rechaza destinos distintos de 64 bits. Narrowing, conversiones checked/rounded con pérdida, float, decimal y otros dominios siguen rechazados. El backend aún es leaf-only y no baja parámetros ABI. El checker AST y HIR todavía no comparten un solver completo; `InferVar` existe en el motor interno, pero `ErrorType`/`DynamicType` no están integrados como estados semánticos generales. Los tipos compuestos y genéricos fuente siguen pendientes. THIR permanece diferida hasta que una feature requiera typed desugaring.

## 0.1 Trabajo B02 incorporado en la rama profesional

El motor de inferencia estructural ahora procesa igualdades mediante una lista de trabajo, un occurs-check iterativo y un trail transaccional de bindings. Si una restricción falla, sólo se revierten los enlaces creados por esa operación; no se clona la tabla completa para cada unificación. La normalización y la composición de términos también usan recorridos iterativos para evitar consumir un frame recursivo por cada nivel de anidamiento.

El entorno nominal conserva layouts declarados:
- estructuras con campos tipados;
- enumeraciones con variantes y payloads tipados;
- validación atómica de nombres NFC, duplicados, clase de declaración y parámetros genéricos permitidos;
- rechazo de variables de inferencia y del sentinel Unknown en layouts declarados;
- sustitución de parámetros genéricos al consultar campos y payloads;
- acceso desde TypeckResults, preservando el entorno nominal al reconstruir índices canónicos.

Este trabajo mejora el motor interno y la representación nominal, pero no cierra B02. La sintaxis fuente de struct/enum, resolución de constructores y patrones, exhaustividad, bounds y associated types, solver completo de traits, coerciones generales y ownership/lifetimes todavía deben integrarse en el pipeline fuente→HIR→MIR. Una API interna de layout no significa que la construcción esté disponible en el lenguaje.

### Contraste con referencias primarias

- Rust Compiler Development Guide — type inference: https://rustc-dev-guide.rust-lang.org/type-inference.html
- Rust Compiler Development Guide — trait solver y canonicalization: https://rustc-dev-guide.rust-lang.org/solve/significant-changes.html
- Rust Reference — trait bounds: https://doc.rust-lang.org/reference/trait-bounds.html
- Rust Reference — traits y associated items: https://doc.rust-lang.org/reference/items/traits.html
- Rust Reference — associated types: https://doc.rust-lang.org/reference/items/associated-items.html

El contraste confirma que el motor actual todavía no implementa regiones/lifetimes, const inference, subtyping, higher-ranked types, associated-type normalization, coherence/orphan rules completas ni un solver de traits equivalente al de referencia. Esos puntos permanecen gates abiertos, no se rebajan para declarar el bloque terminado.

## 1. Investigación y decisiones de arquitectura

### rustc: separar AST, HIR, resultados de type checking y THIR

Rust elimina del HIR estructuras sintácticas que ya no aportan semántica (por ejemplo, paréntesis) y desazucara construcciones para facilitar análisis posteriores. El HIR usa identificadores locales estables por owner; los resultados de type checking se almacenan aparte y se indexan por IDs HIR, incluyendo tipos de nodos, definiciones dependientes de tipos, campos y argumentos genéricos. THIR se construye después del type checking, por body, plenamente tipada y más desazucarada; su vida temporal reduce memoria.

- AST → HIR: https://rustc-dev-guide.rust-lang.org/hir/lowering.html
- HIR e IDs/owners: https://rustc-dev-guide.rust-lang.org/hir.html
- THIR: https://rustc-dev-guide.rust-lang.org/thir.html
- TypeckResults: https://doc.rust-lang.org/nightly/nightly-rustc/rustc_middle/ty/typeck_results/struct.TypeckResults.html

### Swift: semántica antes de codegen

El parser Swift produce AST sin tipos; la fase Sema transforma el AST en una forma bien tipada y semánticamente válida. El código sólo debe generarse después de que esta fase haya validado las expresiones y declaraciones.

- Arquitectura del compilador: https://www.swift.org/documentation/swift-compiler/
- Type checker: https://github.com/swiftlang/swift/blob/main/docs/TypeChecker.md

### MLIR: conversiones explícitas y verificables

MLIR separa conversion target, rewrite patterns y TypeConverter. Una conversión declara qué operaciones/tipos son legales y cómo materializar cambios; no se deben mezclar conversiones implícitas dispersas en cada backend.

- Dialect conversion: https://mlir.llvm.org/docs/DialectConversion/

## 2. Tipos canónicos Aflyx

Antes existían dos modelos parcialmente duplicados:
- `semantic.rs::Type`: Unit, Int8/16/32/64/128, Natural, Numeric, String, Bool, Unknown.
- `hir.rs::HirType`: Unit, Bool, Integer{bits,signed}, Numeric, Text, Unknown.

Esto permitía que el checker y HIR interpretaran de forma diferente alias, rangos y conversiones.

Ahora `src/types.rs` es la única definición fuente-level:
- `Unit`, `Bool`, `Integer { bits, signed }`, `Numeric(NumericType)`, `Text`, `Unknown`.
- Conversión centralizada desde nombres fuente y desde `NumericType`.
- Rango entero, representación numérica y NumericContract derivados del mismo modelo.
- `hir::HirType` es un re-export compatible del tipo canónico, no otro enum.
- `semantic.rs` usa el mismo tipo y no define una segunda igualdad de tipos.

### TypeckResults inicial implementado

`src/typeck.rs` define `TypeckResultsBuilder`, integrado en `HirLowerer`: reserva una posición al asignar cada `HirExprId` y completa el resultado al terminar la expresión. Además del tipo, cada `TypedExpression` conserva `ExpressionResolution`: `CallResolution` con `SymbolId`/firma/argumentos, o `OperatorResolution` con enums unarios/binarios y tipos originales/comunes. `Adjustment` registra promociones numéricas seguras y casts explícitos con clase de conversión y span. La salida por body se produce durante lowering, no mediante una pasada posterior que reconstruye la tabla:

- `BodyId::Function(SymbolId)` y `BodyId::Principal(0)` separan los resultados por body.
- `HirExprId { owner, local }` es la identidad almacenada en el nodo; `ExprId { body, index }` es la clave de consulta equivalente en `TypeckResults`. Ambos son locales a una compilación y no persistentes entre ediciones.
- Cada `TypedExpression` conserva ID, span fuente y `Type` canónico.
- Se exponen consultas de tipo por expresión/símbolo y firmas de función.
- Un verifier independiente contrasta firmas/parámetros, referencias locales, llamadas/argumentos/retornos, declaraciones, asignaciones, retornos, condiciones booleanas y compatibilidad de operadores unarios/binarios contra `SemanticModel` y las reglas canónicas de tipos.
- El CLI ejecuta esta frontera obligatoriamente después de HIR y antes de MIR; un desacuerdo impide continuar.

El productor integrado ya registra tipos, llamadas, operadores y ajustes durante lowering; **no** unifica todavía el checker AST de `semantic.rs` con ese productor. `verify_hir` recorre HIR como verifier independiente y compara owner, ID, span, tipo, resolución y ajustes sin reconstruir la tabla. MIR consume `CallResolution`, `OperatorResolution` y `Adjustment`, y LIR los conserva. El siguiente paso es que la selección de instrucciones use los enums tipados y materialice los ajustes como conversiones explícitas, sin volver a interpretar strings; después, el checker AST debe emitir la misma información sin duplicar decisiones. La identidad local de un nodo y la identidad/fingerprint de una query incremental son conceptos distintos.
### Motor de tipos estructurales e interning (nuevo, parcial)

`src/type_engine.rs` incorpora `TypeTerm` para tipos concretos, variables de inferencia, parámetros genéricos, tuplas, funciones, referencias, arrays y aplicaciones nominales. `InferenceTable` aplica unificación recursiva, occurs-check, rollback transaccional, resolución determinista y asignación fallible de variables. `GenericSubstitution` instancia cada parámetro genérico una sola vez por llamada, con rollback si se agota el espacio de IDs. `TypeDefId` permite que la identidad nominal no dependa de nombres susceptibles a shadowing.

`TypeStore` interning estructural asigna `TypeId` por orden de primer uso y rechaza `Type::Unknown`, incluido cuando aparece anidado. `TypeckResults` lo usa para internar tipos de símbolos, firmas, expresiones y tipos función estructurales; `canonical_type_id`, `canonical_symbol_type_id`, `canonical_function_type_id` y `canonical_type` permiten consultar las representaciones. `verify_hir` reconstruye el índice esperado y rechaza índices alterados o incompletos. El checker de retornos no anotados usa el unificador y ahora diagnostica retornos incompatibles incluso si una rama ya permitió inferir un primer tipo.

**Límite:** el motor y el interner todavía no equivalen a genéricos de Aflyx en sintaxis fuente. `FunctionSignature` y el AST aún no expresan parámetros genéricos ni restricciones de traits; `TypeTerm::Nominal` no está conectado a declaraciones `struct`/`enum`; no hay trait solver, coherencia, overload resolution ni solver de coerciones general. La inferencia del checker sigue usando el modelo fuente primitivo existente.





### Contexto nominal y registro de definiciones

`TypeContext` añade un registro por compilación de `TypeDefId`, nombre, clase de definición (struct/enum/alias/opaque) y parámetros genéricos. Rechaza IDs/nombres duplicados, parámetros repetidos, referencias nominales desconocidas y aridades incorrectas, incluso cuando aparecen anidadas en tuplas, funciones, referencias, arrays u otros tipos nominales. Su TypeStore canónico se inyecta por la ruta de lowering HIR y queda retenido en `TypeckResults`; el constructor estándar usa un contexto vacío y existe una ruta explícita para proporcionar el contexto registrado.

La sintaxis fuente y la recolección automática de declaraciones nominales todavía no están implementadas; el registro es una API del core, no una característica de lenguaje disponible.

### Solver first-order de traits (nuevo, interno y parcial)

`src/trait_solver.rs` incorpora identidades `TraitId`/`ImplId`, registro de aridad de traits, patrones de implementación, matching de obligaciones sobre `TypeTerm`, sustitución genérica compartida entre el tipo receptor y los argumentos del trait, selección determinista de una implementación y rechazo de implementaciones solapadas durante el registro. Las pruebas cubren selección concreta, instanciación genérica, coherencia de impls concretos/genéricos, tipos nominales distintos, obligaciones no satisfechas y aridad.

El solver no está conectado todavía a declaraciones de traits/impls en AST ni a la resolución de llamadas del checker. No implementa reglas orphan, associated types, specialization, negative impls, supertraits, auto traits ni resolución recursiva de obligaciones. Por tanto, es un motor interno de primera orden, no soporte de traits disponible en el lenguaje fuente.

### Límites actuales

- `TypeStore` es por `TypeckResults`/compilación y sólo canonicaliza los tipos actualmente presentes en símbolos, firmas y expresiones; no es todavía un `TypeContext` global por crate ni una arena incremental.
- La identidad nominal `TypeDefId` y las aplicaciones genéricas existen en el motor interno, pero todavía no tienen declaraciones nominales/genéricas en el AST fuente.
- `semantic.rs` publica `SemanticModel` con firmas y tipos por `SymbolId`. La PR #15 migró tablas de funciones, bindings/scopes, parámetros, declaraciones, lecturas, asignaciones e inferencia de retornos a `SymbolId`; los efectos y la propiedad de parámetros CFG también usan IDs en el pipeline. Los nombres restantes sirven para diagnóstico/etiquetas o para estructuras históricas de compatibilidad, no como identidad del checker semántico principal. `dataflow::analyze` conserva una API name-keyed heredada; el pipeline usa las variantes conscientes de símbolos.
- `TypeckResultsBuilder` publica tipos, `CallResolution`, `OperatorResolution` y `Adjustment` por body durante lowering; `verify_hir` valida la coherencia con HIR y `SemanticModel`. MIR consume esos resultados y LIR los conserva; la selección backend aún debe usar las variantes tipadas.
- `Unknown` permanece como sentinel legacy de recuperación; el nuevo unificador y el `TypeStore` lo rechazan. Falta migrar el resto del frontend a `ErrorType` y definir `DynamicType` como estado distinto si Aflyx lo admite.

## 3. Modelo de semántica y type-checking objetivo

Crear un `SemanticModel` por unidad de compilación con:
- `Resolution`: cada declaración y referencia apunta a un `SymbolId`.
- `SymbolTable`: símbolo, owner, namespace, visibilidad, tipo/firma y span.
- `TypeckResults`: tipo de cada expresión/nodo, resolución de llamadas/operadores, instanciación genérica, coerciones y errores.
- `EffectResults`: efectos/capacidades requeridos y fallidos por body y call edge.
- `ContractResults`: pre/postcondiciones tipadas, variables especiales y VCs emitidas.
- `FlowResults`: inicialización, mutabilidad, ownership y control-flow por identidad.

Invariantes:
1. Resolver es la única autoridad para identidad de nombres. El checker semántico principal usa `SymbolId` desde PR #15; los nombres se conservan para diagnóstico y APIs históricas documentadas.
2. Tipos de declaraciones y expresiones se indexan por IDs estables, no por offsets sueltos ni nombres.
3. Los errores se representan con ErrorType; no se usa Unknown como comodín compatible.
4. Coerciones y promociones quedan registradas explícitamente en resultados semánticos.
5. Cada resultado indica el owner/body y la versión de su fuente; no se mezclan resultados de cuerpos distintos.
6. HIR validada no contiene referencias sin resolver ni tipos de recuperación.

## 4. THIR: frontera y contenido

THIR no debe ser un clon de HIR ni un wrapper pass-through. Se introduce cuando las construcciones del lenguaje necesitan una representación completamente tipada, desazucarada y explícita antes de MIR.

### Cuándo crearla

Se justifica para:
- coerciones, promociones, autoref/autoderef y operadores sobrecargados;
- patrones, ADTs y comprobación de exhaustividad;
- closures, captures, funciones como valores y llamadas indirectas;
- temporales, vida de temporales y drops;
- Places, proyecciones, borrow/move y categorías place/value;
- async/await, generadores, cancelación y concurrencia estructurada.

### Forma propuesta

```text
AST + Resolution
    -> HIR (source-oriented, symbol-resolved)
    -> SemanticModel / TypeckResults
    -> THIR body (fully typed, explicit adjustments/desugaring)
    -> MIR (CFG, Places, SSA, effects/contracts)
    -> LIR (target-neutral legalized operations)
    -> Machine IR / codegen
```

Cada `ThirBody`:
- pertenece a un owner/function identificado por SymbolId/DefId;
- conserva source span y mapping hacia HIR/AST;
- tiene un tipo resuelto en cada expresión;
- representa coerciones, llamadas directas, operadores resueltos, temporales y evaluation order explícitamente;
- separa Place de Value y modela borrow/move/drop cuando el sistema de ownership exista;
- conserva contratos numéricos, unidades, efectos y capacidades;
- puede liberarse después de MIR para controlar memoria.

### Verifier THIR

Debe comprobar:
- todos los IDs resueltos pertenecen a la unidad y owner correcto;
- todos los nodos tienen tipo válido o ErrorType explícito;
- coerciones y ajustes son válidos para origen/destino;
- llamadas respetan firma, argumentos, efectos y capacidades;
- Place projections y categorías de valor son coherentes;
- temporales/capturas/drops tienen scopes válidos;
- desazucarado preserva flujo, evaluación y efectos;
- contratos y NumericContract no se pierden.

## 5. Criterios de aceptación

### Tipos canónicos
- semantic y HIR importan el mismo tipo; no existe un segundo enum source-level.
- tests exhaustivos alias de nombres × NumericType × rangos × contratos.
- ninguna conversión de tipo silenciosa; matriz exacta de promociones/coerciones.
- error/inferencia/dynamic son estados distintos.
- `TypeStore`/`TypeId` estructurales están implementados en `TypeckResults`; falta medir memoria/lookup y evolucionar a contexto por crate cuando se integren declaraciones nominales y genéricos fuente.

### SymbolId y TypeckResults
- cero lookup por nombre en el type checker semántico principal después de resolver (validado por PR #15); las APIs históricas name-keyed deben permanecer fuera del pipeline activo.
- shadowing, mutabilidad, parámetros, funciones forward/recursivas y bloques probados por SymbolId.
- tipos de cada expresión consultables por HIR ID.
- resultados por owner/body; invalidación determinista.
- verifier independiente valida que referencias, firmas y tipos pertenecen al owner.

### THIR
- cada transformación tiene golden THIR dump y test de span/source mapping.
- verifier negativo para tipo ausente, coerción ilegal, call mismatch, place/value incorrecto, captures y drops.
- tests diferenciales HIR/semantics vs THIR→MIR.
- no se añade THIR para el subset actual hasta que haya una transformación semántica real que lo justifique.
- memoria/tiempo medidos por body y por crate; liberar body THIR después de MIR.

## 6. Próximo orden de implementación

1. **COMPLETADO en PR #15:** integrar `Resolution` y `SymbolId` en las tablas y lookups semánticos principales. Mantener tests que impidan reintroducir resolución por nombre; auditar por separado APIs históricas de compatibilidad.
2. Unificar el checker AST con el productor de `TypeckResults`; emitir tipos y ajustes por expresión/body desde la misma solución del solver y mantener el verifier independiente. La identidad HIR y el interner estructural ya existen parcialmente.
3. Ampliar AST/HIR para tipos compuestos, acceso, agregados, patrones y llamadas indirectas antes de pretender THIR general.
4. Añadir THIR real cuando coerciones, patterns, closures, temporales/ownership o async necesiten su frontera.
5. Bajar THIR→MIR con pruebas diferenciales y preservar contratos/efectos/numeric metadata.

No declarar frontend profesional completo hasta pasar la matriz de aceptación y CI Linux + Android ARM64/Bionic sobre el SHA exacto.


## 7. Auditoría comparativa de implementación — 2026-12-26

Esta sección contrasta la arquitectura con fuentes primarias actuales. Las referencias justifican decisiones; no significan que Aflyx ya implemente las mismas garantías.

### 7.1 rustc: identidad HIR, TypeckResults y THIR

La secuencia documentada por rustc es AST → HIR → type checking → THIR → MIR. HIR es una representación source-oriented reducida y resuelta; type checking produce resultados consultables por identidad HIR; THIR se construye después, por body, completamente tipada y más desazucarada, para operaciones como exhaustividad de patrones y lowering a MIR. El type check de MIR de rustc no repite simplemente el type check de HIR: recoge restricciones de regiones/lifetimes para borrow checking y sirve también como comprobación de consistencia de la IR.

Los IDs HIR son identidades locales del árbol/owner en una compilación. No deben confundirse con una clave persistente entre revisiones. Para incrementalidad se necesita identidad de definición/query y fingerprinting/invalidation por separado.

Fuentes:
- https://rustc-dev-guide.rust-lang.org/overview.html
- https://rustc-dev-guide.rust-lang.org/hir.html
- https://rustc-dev-guide.rust-lang.org/thir.html
- https://rustc-dev-guide.rust-lang.org/borrow_check/type-check.html

### 7.2 Swift: type checking en tres fases

Swift separa generación de constraints, resolución de constraints y aplicación de la solución. El contexto puede aportar tipos desde arriba y los operandos aportar información desde abajo. La aplicación convierte las decisiones en una expresión bien tipada, con overloads resueltos y conversiones/ajustes explícitos. El solver limita normalmente el problema a una expresión/statement para controlar rendimiento y diagnósticos; su complejidad puede crecer exponencialmente en casos adversos.

Aflyx debe registrar los ajustes semánticos en resultados explícitos, no inferirlos otra vez durante MIR/LIR. No debe implementar un solver general de sobrecargas antes de tener tipos compuestos, restricciones y límites de complejidad definidos.

Fuente:
- https://github.com/swiftlang/swift/blob/main/docs/TypeChecker.md

### 7.3 MLIR: legalización como conversión declarada

MLIR expresa conversiones mediante Conversion Target, Rewrite Patterns y Type Converter. La legalidad de operaciones/tipos se declara; las conversiones pueden ser parciales o completas; las operaciones marcadas como ilegales no deben atravesar una conversión completa sin legalizarse. Las conversiones progresivas permiten separar etapas sin mezclar reglas de tipos con selección de instrucciones.

Aflyx debe aplicar este principio a MIR → LIR neutral → LIR legalizada → Machine IR, con verifier después de cada frontera. Un enum de opcodes tipados y un legalizer explícito son preferibles a transportar operadores como String y resolverlos dentro del encoder.

Fuentes:
- https://mlir.llvm.org/docs/DialectConversion/
- https://mlir.llvm.org/docs/TargetLLVMIR/
- https://mlir.llvm.org/docs/Dialects/LLVM/

### 7.4 Rattle: alcance real de la verificación

Rattle documenta contratos requires/ensures expresados en AnTT, generación de obligaciones de prueba sobre MIR y backends cuya corrección se conecta con la semántica de la IR. Su propio README advierte que la traducción del frontend desde source a MIR permanece dentro de la base de confianza; el proyecto se declara research preview y no auditado. Por tanto, ni siquiera debe describirse como una prueba automática de todo el frontend fuente.

Aflyx debe separar análisis abstracto sound, generación de VCs y resultados PROVEN/REFUTED/UNKNOWN, integración SMT opcional, certificados comprobados por un kernel pequeño y pruebas de preservación MIR→LIR→máquina. Una aserción runtime no equivale a una prueba estática; UNKNOWN no autoriza eliminar checks.

Fuentes:
- https://github.com/anthropics/rattle
- https://github.com/anthropics/rattle/blob/main/rattle/README.md
- https://github.com/anthropics/rattle/blob/main/antt/README.md

### 7.5 Blood: efectos, ownership y madurez

La referencia actual identificada es anomalyco/blood. Su documentación describe efectos tipados needs/fails, ownership/verificación en compilación, semántica de valores, concurrencia estructurada y un store incremental direccionado por definiciones. El proyecto se declara early pre-alpha y reconoce brechas en su ownership checker; su README lista Linux glibc, no Android Bionic/Termux como target validado. No debe afirmarse compatibilidad Termux por analogía.

Aflyx debe estudiar las reglas de efectos/ownership y probarlas independientemente. Android ARM64/Bionic sigue siendo un requisito propio que necesita toolchain, ABI, runtime y ejecución real.

Fuentes:
- https://github.com/anomalyco/blood
- https://github.com/anomalyco/blood/blob/dev/docs/guide/README.md
- https://github.com/anomalyco/blood/blob/dev/docs/guide/effects.md
- https://github.com/anomalyco/blood/blob/dev/docs/guide/ownership.md

### 7.6 Estado real de TypeckResults en Aflyx

En `main` después de PR #15, `TypeckResults::from_hir` recorre una HIR ya tipada, copia tipos de símbolos y firmas de `SemanticModel`, genera IDs ordinales dentro de cada body y verifica coherencia. No es todavía el resultado producido por el checker. La PR #15 migró la semántica principal a `SymbolId`: funciones, scopes, parámetros, declaraciones, referencias, asignaciones, inferencia de retornos, efectos y propiedad de parámetros CFG. El API histórico `dataflow::analyze` sigue name-keyed por compatibilidad, mientras el pipeline usa análisis conscientes de símbolos. Los `ExprId` siguen siendo índices generados en el recorrido y no IDs embebidos en los nodos HIR.

Estado honesto actualizado: identidad semántica principal por `SymbolId`, IDs de expresión owner-local, productor de `TypeckResults` durante lowering y verifier independiente existen. Se añade `TypeStore` con `TypeId` y motor de unificación estructural con occurs-check y sustitución genérica interna; el checker de retornos usa el unificador. No hay CI final sobre el HEAD actual. El checker AST no comparte todavía la solución completa, los genéricos no tienen sintaxis fuente, y traits/coerciones/overloads/`ErrorType`/`DynamicType` siguen pendientes.

### 7.7 Migración obligatoria, en orden

1. **Resolver como única autoridad — COMPLETADO en PR #15:** el checker usa `SymbolId` para bindings, funciones, referencias, declaraciones, inferencia de retornos y efectos. Mantener regresiones para evitar que vuelva el lookup por nombre.
2. **Identidad de expresión:** incorporar IDs de expresión owner-local al IR que consume el checker. Son únicos dentro del owner/compilación; la identidad incremental entre ediciones debe ser una clave separada de definición/query.
3. **Checker productor:** introducir un builder de resultados semánticos que el checker rellena al resolver cada expresión, llamada, operador y declaración. Los resultados incluyen tipos canónicos, firmas, resolución de operador/callee y ajustes explícitos.
4. **Ajustes tipados:** modelar promociones numéricas, coerciones, conversiones explícitas, autoref/autoderef y materializaciones como una enum exhaustiva. Ningún lowering debe reconstruir decisiones consultando nombres o adivinando conversiones.
5. **Estados de tipo:** separar ErrorType, InferVar y DynamicType; Unknown no puede actuar como tipo compatible en IR aceptada.
6. **Frontera verificada:** MIR sólo recibe HIR + TypeckResults que han pasado el verifier. Verificar de nuevo invariantes MIR relevantes de forma independiente.
7. **THIR bajo demanda:** introducirla sólo cuando patrones, exhaustividad, coerciones, closures/capturas, temporales/drop o async requieran typed desugaring real.

### 7.8 Criterio de aceptación

La fase Typeck no se cierra por tener una estructura llamada TypeckResults, un interner o un unificador aislado. Se cierra cuando: el checker fuente produce directamente una solución coherente de tipos y ajustes; las declaraciones nominales, genéricos y traits se resuelven por identidad; cada expresión consultable tiene identidad owner-local; HIR/MIR no aceptan tipos de recuperación; los verifiers independientes rechazan mutaciones inválidas; y tests positivos/negativos cubren shadowing, llamadas forward/recursivas, instanciación genérica, coherencia, coerciones, operadores, retornos, efectos y contratos. La migración de lookup semántico principal a `SymbolId` ya está implementada y validada por PR #15.


## 8. Actualización posterior a la migración SymbolId — 2026-12-26

- PR #15, rama `work/semantic-symbolid-migration`, quedó fusionada en `main` en el commit `20c2652b30e810e2b7f692aad1cce797ca53539d`.
- CI #950 validó el SHA final de PR #15; CI #951 volvió a validar el commit integrado en `main`. El run #951 terminó SUCCESS en Linux x86_64 y Android ARM64/Bionic. Los gates Linux incluyen formato, Clippy con warnings como errores, compilación de todos los test targets, suite, release, CLI smoke y diff whitespace; Android es cross-check de compilación, no ejecución nativa de programas Aflyx en Termux.
- La migración principal a `SymbolId` cubre semantic scopes/bindings, tablas de funciones, parámetros, declaraciones, referencias, asignaciones, inferencia de retornos, grafo de efectos y owners de parámetros CFG. El API heredado `dataflow::analyze` permanece name-keyed por compatibilidad, pero no es la ruta usada por el pipeline semántico principal.
- `TypeckResults::from_hir` continúa siendo un constructor/verifier post-HIR, no el productor del checker. Sus `ExprId` son deterministas para un body y un recorrido HIR sin cambios, pero no están guardados en `HirExpr` y no sobreviven como identidad estable a reordenamientos/ediciones.
- La siguiente mejora de Typeck debe mantener separadas tres responsabilidades: (1) identidad owner-local de cada expresión HIR; (2) resultados semánticos emitidos durante el type checking; y (3) fingerprints/versiones de queries para invalidación incremental. No convertir un offset de fuente ni un ordinal de recorrido en ID persistente.
- El verifier de Typeck ahora comprueba de forma independiente la compatibilidad de tipos de operadores unarios y binarios, además de firmas, referencias, llamadas, asignaciones, retornos y condiciones. Los tests de regresión mutan HIR ya tipada para comprobar que la frontera rechaza tipos de operador incoherentes aun cuando el modelo semántico de origen siga siendo válido.
- THIR sigue sin implementarse: el subset actual no requiere todavía una etapa general de typed desugaring. Introducirla sólo con coerciones/ajustes complejos, patrones/ADTs, closures/capturas, temporales/drop, places/borrows o async que hagan necesaria esa frontera.

## 9. Identidad owner-local de expresiones HIR — implementada y validada

La rama work/typeck-verifier-hardening añade identidad explícita a cada nodo HirExpr:

- HirOwnerId::Function(SymbolId) identifica el body de una función; HirOwnerId::Principal identifica el bloque principal.
- HirExprId { owner, local } proporciona un ordinal local u32 por owner. El campo vive en el propio HirExpr; no se reconstruye únicamente en TypeckResults.
- HirLowerer::lower_expr asigna el ID al entrar en cada expresión, antes de bajar operandos o argumentos. El owner y el contador se reinician al comenzar cada función y el bloque principal; así la secuencia se produce directamente en preorder, sin un recorrido mutador posterior sobre toda la HIR.
- El recorrido cubre declaraciones, asignaciones, retornos, condiciones, ramas, bucles, llamadas, operadores unarios/binarios y los operandos de expresiones cuantizadas.
- El agotamiento del espacio u32 produce un diagnóstico con span en vez de provocar un panic.
- TypeckResults::collect_expression consume el ID almacenado, comprueba que el owner corresponde al body y que el ordinal coincide con el orden esperado. Así detecta IDs de otro owner, IDs ausentes/sentinel y duplicaciones o saltos en la secuencia.
- contracts::substitute conserva la identidad del nodo de origen al crear una expresión derivada temporal; esa expresión sustituida no se inserta en HIR ni se presenta como una nueva identidad persistente.

**Límite importante:** estos IDs son únicos dentro de cada body de una compilación y deterministas mientras se conserve el recorrido. No son estables entre revisiones del código. No deben utilizarse como claves de caché incremental ni confundirse con IDs persistentes de definiciones. Para incrementalidad se requiere una identidad de definición/query, fingerprints de entradas y dependencias explícitas, siguiendo el modelo de consultas de rustc.

**Estado que sigue pendiente:** la selección/codificación implementa ampliaciones exactas 8/16/32→64 en x86-64 y AArch64. Se rechazan destinos no-64, narrowing, casts checked/rounded con pérdida, float y decimal. Los loads inmediatos validan rangos y los movimientos mantienen la representación canonicalizada en registros de 64 bits. El backend aún no baja argumentos ABI y sólo acepta funciones leaf. También falta integrar el checker AST para evitar decisiones duplicadas, separar ErrorType/InferVar/DynamicType y añadir tipos compuestos.

**Pruebas y evidencia:** además de owner/ID, hay regresiones para operandos sintéticos, resolución de llamadas, operadores tipados y promoción `Real32`→`Real64`. Los tests nuevos verifican MOVSX/MOVSXD/MOVZX para fuentes 8/16/32 bits y SXT/UBFM en AArch64; un test de MIR compila I32/U32→I64 para ambos targets. También se comprueba que loads I8/U8 rechacen inmediatos fuera de rango y que el selector rechace I8→I32. CI #994 validó el commit anterior `4f626fed7f7cda5d2b3369f924f85e44f1c2d436`; esta corrección de rango de destino, loads pequeños y zero-extension x86 requiere CI del HEAD exacto. El cross-check Android es compilación cruzada, no ejecución nativa de programas Aflyx en Termux.

Fuentes primarias que motivan la separación:
- Rust AST→HIR lowering y contextos por owner: https://rustc-dev-guide.rust-lang.org/hir/lowering.html
- Rust HIR owners e IDs locales: https://rustc-dev-guide.rust-lang.org/hir.html
- Rust queries e incrementalidad: https://rustc-dev-guide.rust-lang.org/queries/incremental-compilation-in-detail.html
- Swift constraint generation / solving / solution application: https://github.com/swiftlang/swift/blob/main/docs/TypeChecker.md
- Rust MIR como CFG tipada, sin expresiones anidadas, y casts explícitos: https://rustc-dev-guide.rust-lang.org/mir/index.html y https://doc.rust-lang.org/stable/nightly-rustc/rustc_middle/mir/enum.Rvalue.html
- Swift pipeline AST type-checked → raw SIL → canonical SIL → LLVM IR: https://www.swift.org/documentation/swift-compiler/ y https://github.com/swiftlang/swift/blob/main/docs/SIL/SIL.md
- Intel SDM, MOVSX/MOVSXD/MOVZX: https://www.intel.com/content/www/us/en/developer/articles/technical/intel-sdm.html
- Arm A64 ISA, SBFM/UBFM: https://developer.arm.com/documentation/ddi0602/latest


## 10. Primera legalización de conversiones enteras nativas — PR #16

El selector valida de forma independiente que el operando tenga el tipo fuente declarado, que el resultado coincida con el destino, que el destino sea exactamente 64 bits, que la fuente sea 8/16/32 bits y que NumericType::conversion_to clasifique la conversión como Exact. Sólo entonces elige SignExtend8/16/32 o ZeroExtend8/16/32; cualquier destino no-64 se rechaza antes de codificar.

El encoder implementa estas operaciones para x86-64 y AArch64. Para x86-64 usa MOVSX/MOVSXD/MOVZX y MOV r32 para zero-extension de 32 bits; para AArch64 usa SBFM/UBFM equivalentes. Loads de enteros pequeños verifican límites signed/unsigned y cargan la representación extendida a 64 bits; los movimientos conservan esa representación. Las pruebas verifican 8/16/32 bits, signed/unsigned, y una función MIR leaf I32/U32→I64 en ambas arquitecturas. NumericContract permanece unido a la instrucción seleccionada.

Límite: esto no implementa conversiones checked/narrowing ni casts de punto flotante. Tampoco demuestra por sí solo ejecución correcta de un programa Aflyx completo ni soporte Android nativo. La suite CI debe validar el SHA final de la rama; el cross-check Android sigue siendo compilación cruzada.


## Addendum de implementación — 2026-12-27 (pendiente de validación integral)

La evolución de B02 en la rama `work/b01-b02-professional-engine` incorpora dos correcciones de frontera en el motor interno:

1. **Canonicalización nominal antes del interning.** `TypeContext::intern` resuelve recursivamente `TypeTerm::Named` mediante el registro de definiciones, normaliza el nombre a NFC, verifica que la definición exista y exige la aridad genérica exacta. Los tipos anidados se convierten a `TypeTerm::Nominal` identificado por `TypeDefId`. Así, el nombre escrito deja de ser una identidad alternativa al tipo nominal.
2. **Identidad de parámetros genéricos.** `TypeContext` registra el propietario de cada `TypeParameterId` y rechaza que una misma identidad se reutilice en definiciones distintas dentro del mismo contexto. La comprobación ocurre antes de mutar el registro.

El solver de traits también amplía su API interna con obligaciones `where` por implementación, resolución recursiva de esas obligaciones, rechazo de parámetros genéricos que sólo aparezcan en las obligaciones y límites explícitos de profundidad/candidatos. El estado de inferencia se confirma únicamente si la búsqueda completa encuentra una solución única. Las obligaciones se normalizan mediante la inferencia activa antes de la detección de ciclos; los ciclos sin regla coinductiva se rechazan.

**Límite y estado:** estos cambios son código fuente añadido, no una declaración de soporte de genéricos/traits en la sintaxis Aflyx. El solver sigue sin integrarse con declaraciones fuente de `trait`/`impl`, resolución de métodos, associated types, supertraits, orphan rules, specialization o negative impls. La integración con el checker de expresiones y la semántica fuente continúa pendiente. Este addendum no declara B02 cerrado ni validado; el nuevo HEAD requiere la validación consolidada final.
