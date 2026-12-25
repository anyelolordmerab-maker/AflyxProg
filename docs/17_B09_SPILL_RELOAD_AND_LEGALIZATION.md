# B09 — Spill/reload y legalización LIR

**Propiedad:** Aflyx.  
**Estado:** spill/reload inicial implementado en la rama `work/b09-professional`; pendiente de compilación, tests y CI del SHA exacto. Legalización LIR general y Machine IR formal todavía no implementadas.

## 1. Investigación primaria y decisiones

### LLVM GlobalISel

LLVM separa legalización genérica, selección de instrucciones, asignación de register banks y etapas posteriores. El legalizer transforma operaciones genéricas en operaciones seleccionables por el target; las reglas son explícitas por opcode/tipo y el MachineVerifier impone invariantes dependientes de la etapa. Los tests pueden detenerse y reanudarse entre pases, lo que permite aislar fallos.

- Pipeline: https://llvm.org/docs/GlobalISel/Pipeline.html
- Legalizer: https://llvm.org/docs/GlobalISel/Legalizer.html
- Machine IR: https://llvm.org/docs/MIRLangRef.html

### Cranelift regalloc2

El diseño de Cranelift trata spilling, reload y coloring como fases separadas. El spilling controla presión de registros y restricciones de operandos; reload inserta fills y reutiliza valores ya cargados cuando no excede la presión permitida. Parallel moves requieren resolución de ciclos y casos sin scratch register.

- Diseño/explicación del allocator: https://www.cfallin.org/blog/2022/06/09/cranelift-regalloc2/
- Implementación de spill: https://github.com/bytecodealliance/wasmtime/blob/main/cranelift/codegen/src/regalloc/spilling.rs
- Implementación de reload: https://github.com/bytecodealliance/wasmtime/blob/main/cranelift/codegen/src/regalloc/reload.rs

### Rust, Swift y MLIR

- rustc separa HIR, THIR tipada/desazucarada por body y MIR CFG: https://rustc-dev-guide.rust-lang.org/overview.html
- Swift OSSA mantiene invariantes de ownership verificables durante etapas obligatorias: https://github.com/swiftlang/swift/blob/main/docs/SIL/SIL.md
- MLIR separa dialectos y conversión/legalización mediante conversion patterns: https://mlir.llvm.org/docs/DialectConversion/

## 2. Spill/reload Aflyx: primera implementación

El allocator conserva asignación lineal y liveness CFG, pero ahora reserva registros scratch caller-saved para la expansión local de spills:
- x86_64: r10, r11 y r8;
- AArch64: x15, x16 y x17; x16/x17 son IP0/IP1 de AAPCS64 y no se usan a través de calls en el subconjunto actual.

Para cada instrucción:
1. Detecta operands SSA asignados a slots de spill.
2. Asigna scratch registers deterministas y distintos a operands/result.
3. Inserta loads desde slots del frame antes de la instrucción.
4. Emite la instrucción seleccionada usando el mapa temporal de registros.
5. Inserta store del resultado si su ubicación es un spill.

Los terminadores branch y return también cargan sus valores derramados. Si no existen valores derramados en la instrucción, se conserva el camino directo sin crear el mapa temporal ni emitir transferencias.

El frame planner ya reserva slots alineados de 8 bytes y el encoder emite:
- x86_64: MOV r64 desde/hacia [rbp + displacement];
- AArch64: LDUR/STUR con base x29 y displacement firmado.

## 3. Límites explícitos de esta versión

Esta implementación no cierra B09.4 ni B09.5:
- No hay live-range splitting ni eviction iterativa; la asignación inicial puede derramar valores completos.
- Los slots son únicos por valor; falta reutilización por interferencia/liveness.
- Scratch expansion soporta hasta tres valores derramados por instrucción; exceso produce error estructurado.
- El subconjunto del encoder continúa limitado a los tipos/instrucciones ya soportados, principalmente enteros de 64 bits y booleanos.
- Calls, argumentos ABI, clobbers reales de calls, variadic, block arguments/parallel copies, relocations y unwind siguen fuera del encoder.
- AArch64 spill displacement está limitado al rango del LDUR/STUR actual; offsets fuera de rango se rechazan.
- No se ha ejecutado todavía el nuevo test de spills en CI ni se ha comprobado el código emitido con disassembler/emulador.

## 4. Legalización LIR: contrato requerido

La legalización no debe ser un `match` disperso dentro del encoder. Se implementará como pase explícito:

```text
Verified MIR
  -> semantic LIR
  -> LIR verifier
  -> target legalization
  -> Legalized LIR verifier
  -> Machine IR
  -> Machine verifier
  -> register allocation
  -> spill/reload + parallel-copy resolution
  -> frame lowering
  -> encoder/object writer
```

Cada regla de legalización debe declarar:
- opcode y tipos de entrada;
- target triple, features y ABI aplicables;
- precondiciones y forma legal de salida;
- preservación de overflow, rounding, precisión, traps, unidades y NumericContract;
- efectos/capacidades y posibilidad de side effects;
- coste estimado y si requiere helper runtime;
- error estructurado cuando no exista lowering exacto.

No se permite convertir silenciosamente I128/BigInt/Decimal/IEEE/complex/quantized a I64. Se legalizarán mediante expansión multiword o helpers versionados sólo cuando el contrato numérico pueda preservarse.

## 5. Machine IR requerida

La futura Machine IR debe representar de forma explícita:
- opcode de ISA y operandos tipados;
- virtual register, register class y bank;
- fixed/tied/early-clobber constraints;
- implicit uses/defs y call clobbers;
- frame indices y memoria;
- branch targets y relocations;
- source locations y metadata de contrato/efectos;
- stage marker: selected, legalized, allocated, framed, encoded.

El verifier debe rechazar vregs sin clase, registros reservados asignados, operandos fuera de constraints, instrucciones ilegales para el target, frame indices inexistentes, clobbers incompatibles y metadata semántica perdida.

## 6. Criterios de aceptación

### Spill/reload
- Stress tests con presión mayor que el número de registros disponibles en x86_64 y AArch64.
- Tests para operands repetidos, resultado spilled, branch condition spilled y return spilled.
- Verificación de slots, alineación, displacement, registros scratch y callee/caller-saved.
- Diferential execution MIR interpreter vs binario nativo para casos soportados.
- Desensamblar objetos con `llvm-objdump`/GNU `objdump`; validar loads/stores y ABI.
- No-spill fast path: mismo output que antes y cero spill loads/stores.
- Property tests de asignación y mutation tests del allocation map.

### Legalizer/Machine IR
- Matriz exhaustiva opcode × tipo × target × features.
- Legalizer determinista, acotado y con detección de no-convergencia.
- Verifier independiente en cada frontera; no depender del MIR verifier como sustituto del LIR verifier.
- Golden tests por pase y pruebas negativas de cada precondición.
- Pruebas diferenciales para cada expansión y helper.
- Ningún código nativo si quedan operaciones ilegales o metadata obligatoria sin preservar.

### Calidad global
- `cargo fmt --check`, Clippy `-D warnings`, todos los tests, release, CLI smoke, `git diff --check`.
- Android `aarch64-linux-android`/Bionic y Linux x86_64 en el SHA exacto.
- Benchmarks reproducibles separados para no-spill y alta presión; publicar datos, hardware y flags.
- No etiquetar B09 completo hasta validar calls/ABI, relocations, link, ejecución real, debug/unwind y todos los subbloques B09.1–B09.8.

## 7. Dictamen comparativo actual

Aflyx ya tiene fundamentos útiles —Rust safe core, CFG/SSA básico, contracts/numeric metadata, selección inicial de dos targets y asignación lineal— pero sigue muy por debajo de LLVM, Cranelift, rustc y Swift en amplitud, invariantes y validación del backend. La implementación inicial de spill/reload reduce una brecha concreta; no demuestra competitividad global. El objetivo es igualar los invariantes relevantes del subconjunto implementado, no afirmar equivalencia de madurez con proyectos consolidados.
