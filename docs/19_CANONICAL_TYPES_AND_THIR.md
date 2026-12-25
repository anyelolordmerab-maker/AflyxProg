# Aflyx v6 — tipos canónicos, semántica resuelta y preparación de THIR

**Propiedad:** Aflyx.
**Estado:** primera unificación de tipos implementada en `src/types.rs`; `semantic.rs` y `hir.rs` consumen el mismo tipo. La revisión de código está pendiente de CI del SHA actual. La integración completa de `SymbolId` en el checker y la THIR ejecutable siguen pendientes.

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

### Límites actuales

- Es un enum canónico por valor, todavía no un interner/TypeId global.
- No hay TypeContext/arena por crate ni identidad para tipos nominales/compuestos/genéricos.
- `semantic.rs` publica ahora `SemanticModel`: firmas de funciones y tipos de parámetros/variables locales indexados por `SymbolId`. El checker aún mantiene scopes `HashMap<String, Binding>` y funciones por nombre para el análisis interno; la siguiente fase debe usar SymbolId también para cada lookup.
- `SemanticModel` aún no publica tipos por ID de expresión/HIR ni ajustes/coerciones; el type checker calcula esos tipos durante el análisis sin conservar un mapa completo reutilizable.
- `Unknown` aún sirve para recuperación; debe separarse formalmente en ErrorType, InferVar y DynamicType antes de ampliar el lenguaje.

## 3. Modelo de semántica y type-checking objetivo

Crear un `SemanticModel` por unidad de compilación con:
- `Resolution`: cada declaración y referencia apunta a un `SymbolId`.
- `SymbolTable`: símbolo, owner, namespace, visibilidad, tipo/firma y span.
- `TypeckResults`: tipo de cada expresión/nodo, resolución de llamadas/operadores, instanciación genérica, coerciones y errores.
- `EffectResults`: efectos/capacidades requeridos y fallidos por body y call edge.
- `ContractResults`: pre/postcondiciones tipadas, variables especiales y VCs emitidas.
- `FlowResults`: inicialización, mutabilidad, ownership y control-flow por identidad.

Invariantes:
1. Resolver es la única autoridad para identidad de nombres. El checker debe migrar los lookups internos a SymbolId; el SemanticModel ya publica las firmas y tipos de declaraciones por identidad.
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
- TypeContext/TypeId sólo se añade cuando tipos nominales, genéricos o incrementalidad requieran interning; medir memoria y lookup.

### SymbolId y TypeckResults
- cero lookup por nombre en type checker después de resolver.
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

1. Integrar `Resolution` y `SymbolId` dentro de todos los lookups del type checker; eliminar scopes paralelos por nombre y dejar de resolver funciones por texto.
2. Completar `SemanticModel`/TypeckResults con tipos de expresiones y ajustes por HIR ID/body, y añadir verifier independiente.
3. Ampliar AST/HIR para tipos compuestos, acceso, agregados, patrones y llamadas indirectas antes de pretender THIR general.
4. Añadir THIR real cuando coerciones, patterns, closures, temporales/ownership o async necesiten su frontera.
5. Bajar THIR→MIR con pruebas diferenciales y preservar contratos/efectos/numeric metadata.

No declarar frontend profesional completo hasta pasar la matriz de aceptación y CI Linux + Android ARM64/Bionic sobre el SHA exacto.
