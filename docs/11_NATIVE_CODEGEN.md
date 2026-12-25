# Aflyx v6 — Backend AOT, codegen y linker

**Autoridad de alcance/estado:** [ROADMAP_MASTER.md](ROADMAP_MASTER.md).  
**Propiedad:** la arquitectura, LIR, selección y emisión de Aflyx son propiedad del proyecto Aflyx.  
**Estado:** especificación técnica; no afirma que exista ya un ejecutable Aflyx nativo.

## 1. Objetivo y distinciones

B09 convierte MIR Aflyx verificada en objetos nativos y ejecutables enlazados.

- **AOT funcional temporal:** puede delegar emisión en Cranelift detrás de una interfaz Aflyx.
- **Backend de máquina propio:** Aflyx implementa selección, legalización, asignación, frames, ABI, relocations, codificación y escritura de objetos.
- LLD o el linker oficial del target puede seguir siendo externo.
- Emitir C/assembly y delegar toda la selección/emisión a GCC/Clang no cierra el backend propio.
- Intérprete MIR, bytecode o MIR serializada no son ejecutables AOT nativos.

## 2. Pipeline normativo

`.aflyx → lexer/parser → AST → resolución/semántica → CFG/HIR → MIR tipada/SSA → verificador → VCs/análisis → optimizador Aflyx → MIR re-verificada → LIR propia → backend por ISA → objeto relocatable → linker + runtime Aflyx → ejecutable`

MIR verificada es la frontera semántica. LIR no puede descartar tipos, NumericContract, contratos, efectos, spans, CFG ni políticas de overflow/redondeo/traps.

## 3. Ocho subbloques canónicos

### B09.1 — Target description, data layout y ABI

Cada TargetSpec fija arquitectura, OS, triple, formato, endianness, anchuras/alineaciones, ABI, calling convention, CPU features y requisitos de plataforma. Android añade API level, NDK, sysroot y Bionic. Validar un descriptor no significa que exista codegen.

Targets iniciales:
- `x86_64-unknown-linux-gnu` — System V AMD64 — ELF64.
- `aarch64-linux-android` — AAPCS64 — ELF64 — API level explícito.

### B09.2 — LIR neutral

LIR pertenece a Aflyx, es independiente de ISA/proveedor, y deriva exclusivamente de MIR verificada. Conserva tipos, valores SSA, bloques/aristas, operaciones numéricas, contratos, NumericContract y spans. LirProgram::verify adapta exhaustivamente la LIR a MIR y reutiliza el verificador semántico para volver a comprobar SSA, tipos, usos, dominancia, aristas y contratos incluso después de mutaciones. Esta protección evita que una LIR modificada omita invariantes, aunque no resuelve todavía que la LIR actual sea demasiado isomórfica a MIR.

### B09.3 — Selección de instrucciones

`src/backend/select.rs` incorpora el selector Aflyx inicial. Acepta únicamente MIR verificada, baja a LIR y elige pseudo-opcodes específicos x86_64/AArch64 para constantes, copias, aritmética/comparaciones enteras de 8–64 bits, booleanos, llamadas directas y terminadores. Conserva `NumericContract` íntegro, incluidos overflow, división y redondeo, y distingue operaciones signed/unsigned. Rechaza explícitamente i128, BigInt, Decimal, floats, cuantizados y texto hasta implementar legalización correcta. `src/backend/encode.rs` ya emite un subconjunto de bytes de máquina para funciones leaf con CFG sin block params: constantes i64/u64, move, add/sub, mul wrapping, bitwise, comparaciones signed/unsigned, logical-not, neg, branches/jumps con patching, return y trap en ambos targets; x86_64 también implementa checked signed multiply. Checked add/sub producen guardas de overflow específicas signed/unsigned. Rechaza anchos menores, saturating, división/remainder, calls, contratos de función no demostrados/eliminados o bajados a checks, spills y block params hasta completar su lowering. Los frames leaf con registros callee-saved ya tienen prólogo/epílogo; no deben confundirse con soporte de llamadas ABI generales. Cada patrón definitivo deberá declarar precondiciones, resultados y efectos; lo no soportado se rechaza o usa helpers con ABI estable.

### B09.4 — Asignación de registros

`src/backend/regalloc.rs` calcula liveness CFG con worklist de predecesores, construye intervalos conservadores y asigna de forma determinista con linear scan. Detecta valores vivos a través de calls, caller-clobbers y restricciones RAX/RDX de división x86. x86_64 usa caller-saved `rax/rcx/rdx/rsi/rdi/r8–r11` y callee-saved `rbx/r12–r15`; AArch64 usa caller-saved `x0–x15` y callee-saved `x19–x28`, evitando `x18` por la plataforma Android. La presión alta genera spills lógicos, todavía sin inserción de spill/reload. La asignación actual no hace eviction/splitting de intervalos y usa intervalos conservadores que pueden sobreestimar liveness en CFG complejos; es una base determinista, no un allocator de producción terminado. Tests cubren call-crossing, clobbers, ambos targets y presión alta; falta validación CI.

### B09.5 — Stack frames, prólogo y epílogo

`src/backend/frame.rs` calcula offsets negativos desde FP, slots lógicos de spill, offsets de registros callee-saved y tamaño alineado. `src/backend/encode.rs` ya emite prólogos/epílogos reales para funciones leaf que necesitan preservar registros: x86-64 guarda/restaura `rbp` y registros preservados con slots relativos a FP; AArch64 guarda/restaura el frame record `x29/x30`, usa SP alineado y emite `STUR/LDUR` para `x19–x28`. Los retornos normales restauran el frame; traps no retornan. El encoder sigue rechazando spill slots porque aún no inserta reload/store por valor, y no incluye parámetros, locals addressables, outgoing argument area, calls ni unwind. Los tests de bytes recién añadidos no sustituyen desensamblado/CI; B09.5 permanece PARCIAL.

### B09.6 — Calls, returns, relocations y object writer

`src/backend/object_writer.rs` ya escribe ELF64 `ET_REL` para el subconjunto leaf emitido: `.text` alineada, símbolo local `STT_SECTION`, símbolos globales `STT_FUNC`, `.symtab`, `.strtab`, `.shstrtab` y `.note.GNU-stack`, con `EM_X86_64` o `EM_AARCH64`. No genera relocations ni símbolos externos; el pipeline todavía no maneja llamadas ni ABI general. Falta validación independiente con `readelf`/`objdump`, relocations, objetos multi-sección y enlaces ejecutables. `compile_mir_object` conecta MIR verificada → selección → allocator → bytes → ELF para el subconjunto aceptado. La CLI lo expone como `aflyx obj archivo.aflyx linux-x86_64 salida.o` o `aflyx obj archivo.aflyx android-aarch64:API salida.o`; el ejemplo `examples/native_leaf.aflyx` cubre el camino leaf sin parámetros.

### B09.7 — Runtime linking, sysroot y linker driver

Definir runtime ABI versionada, entrypoint, helpers, startup, bibliotecas y sysroot por target. Invocar linker externo con argumentos directos (sin concatenar shell), entorno controlado y diagnóstico reproducible. Android usa NDK/LLD, API level y Bionic reales; proot/glibc no cuenta.

### B09.8 — Debug info y stack traces

Emitir información de líneas/fuentes, símbolos, DWARF cuando corresponda, unwind y mapeo PC→función/fuente. Validar con debugger y fallos reales, no solo inspección de bytes.

## 4. Proveedor temporal y transición

Cranelift puede acelerar el primer AOT y servir de referencia diferencial, sujeto a auditoría previa de licencia, MSRV, tamaño, dependencias y compatibilidad Android. Debe quedar detrás de traits/API de Aflyx: no filtrar tipos de Cranelift a HIR/MIR/LIR ni permitir que determine la semántica del lenguaje.

Orden: TargetSpec/LIR → AOT temporal opcional → backend AArch64 propio → backend x86_64 propio → paridad diferencial/ABI → retirar Cranelift del camino de producción. Mantenerlo opcional en pruebas solo si aporta valor. No escribir un linker propio prematuramente.

## 5. Seguridad y preservación semántica

- Core Rust con `#![forbid(unsafe_code)]`; no introducir unsafe para simplificar codegen.
- El backend consume únicamente MIR verificada y LIR producida por lowering controlado.
- Ningún optimizador/codegen puede eliminar un NumericContract ni cambiar overflow checked/wrapping/saturating, precisión, rounding, traps IEEE, efectos o garantías de unidades.
- UNKNOWN nunca se trata como PROVEN.
- Helpers numéricos/runtime tienen firmas, errores y reglas de memoria documentadas.
- Fuzzing de MIR/LIR/encoder y pruebas de objetos malformados forman parte del gate.
- No se marca soporte de target por compilar el compilador cruzado: debe enlazar y ejecutar un programa Aflyx real.

## 6. Criterios de cierre

B09 solo cierra cuando los ocho subbloques están implementados y validados; AArch64 y x86_64 seleccionan y codifican instrucciones sin Cranelift/LLVM; registros, frames, ABI, relocations y ELF pasan verificadores independientes; linker driver y runtime ABI son reproducibles/seguros; debug info y stack traces funcionan; corpus diferencial MIR interpreter↔backend propio no presenta discrepancias no resueltas en el subconjunto declarado; programas reales compilan, enlazan y ejecutan en Linux x86_64 y Termux Android ARM64/Bionic; fuzz/regresiones y CI pasan sobre el SHA exacto. Los targets no soportados deben fallar explícitamente.

## 7. Implementación inicial

El incremento inicial ya incluye:
- `src/backend/target.rs`: TargetSpec y perfiles Linux x86_64 / Android AArch64.
- `src/backend/lir.rs`: lowering desde MIR verificada y preservación de NumericContract, contratos, spans y CFG.
- `src/backend/select.rs`: selector x86-64/AArch64.
- `src/backend/regalloc.rs`: liveness y linear scan determinista.
- `src/backend/frame.rs` y `src/backend/encode.rs`: plan de frame y emisión leaf con branches y preservación de registros callee-saved.
- `src/backend/object_writer.rs`: ELF64 ET_REL para el subconjunto aceptado.

Todo lo anterior sigue experimental y sin validación del SHA de trabajo. No hay aún spill/reload real, ABI de llamadas, relocations, linker driver, runtime ABI ni ejecutable nativo general.


## Documentos relacionados

- Arquitectura y aceptación de HIR/THIR/MIR/LIR: [docs/15_IR_DESIGN_AND_ACCEPTANCE.md](15_IR_DESIGN_AND_ACCEPTANCE.md).
- Auditoría del frontend: [docs/14_FRONTEND_ARCHITECTURE.md](14_FRONTEND_ARCHITECTURE.md).
