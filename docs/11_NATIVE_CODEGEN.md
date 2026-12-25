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

LIR pertenece a Aflyx, es independiente de ISA/proveedor, y deriva exclusivamente de MIR verificada. Conserva tipos, valores SSA, bloques/aristas, operaciones numéricas, contratos, NumericContract y spans. Su validador estructural no sustituye al verificador MIR; una LIR deserializada/no confiable requerirá verificación completa de tipos, usos, dominancia y contratos antes de codegen.

### B09.3 — Selección de instrucciones

`src/backend/select.rs` incorpora el selector Aflyx inicial. Acepta únicamente MIR verificada, baja a LIR y elige pseudo-opcodes específicos x86_64/AArch64 para constantes, copias, aritmética/comparaciones enteras de 8–64 bits, booleanos, llamadas directas y terminadores. Conserva `NumericContract` íntegro, incluidos overflow, división y redondeo, y distingue operaciones signed/unsigned. Rechaza explícitamente i128, BigInt, Decimal, floats, cuantizados y texto hasta implementar legalización correcta. `src/backend/encode.rs` ya emite un subconjunto de bytes de máquina para funciones leaf con CFG sin block params: constantes i64/u64, move, add/sub, mul wrapping, bitwise, comparaciones signed/unsigned, logical-not, neg, branches/jumps con patching, return y trap en ambos targets; x86_64 también implementa checked signed multiply. Checked add/sub producen guardas de overflow específicas signed/unsigned. Rechaza anchos menores, saturating, división/remainder, branches/calls, contratos de función no demostrados/eliminados o bajados a checks, spills y frames hasta completar su lowering. Cada patrón definitivo deberá declarar precondiciones, resultados y efectos; lo no soportado se rechaza o usa helpers con ABI estable.

### B09.4 — Asignación de registros

`src/backend/regalloc.rs` ya calcula liveness por CFG hasta punto fijo mediante worklist de predecesores, construye intervalos conservadores sobre CFG, detecta valores vivos a través de calls y asigna registros con linear scan determinista. x86_64 usa caller-saved `rax/rcx/rdx/rsi/rdi/r8–r11` y callee-saved `rbx/r12–r15`; AArch64 usa caller-saved `x0–x15` y callee-saved `x19–x28` (evita x18 por plataforma Android). Bajo presión asigna spills lógicos. No inserta aún instrucciones de spill/reload; modela clobbers caller-saved en calls y RAX/RDX en división x86, pero no restricciones de resultados/argumentos ABI ni asignación a registros fijos. Tests cubren valores vivos en calls, ambos targets y presión alta; falta validación CI.

### B09.5 — Stack frames, prólogo y epílogo

`src/backend/frame.rs` genera un plan ABI-alineado con offsets negativos desde FP, slots de spill de 8 bytes, guardado/restauración de callee-saved y tamaño múltiplo de la alineación del target. Modela el frame record x86_64/AArch64 como acciones abstractas. Todavía no incluye locals, parámetros, outgoing argument area, codificación de prólogo/epílogo ni unwind. Tests verifican offsets, alineación y mismatch de target; falta validación CI.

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

El primer incremento añade:
- `src/backend/target.rs`: TargetSpec y perfiles Linux x86_64 / Android AArch64 con validación explícita.
- `src/backend/lir.rs`: lowering exhaustivo desde MIR verificada, conservando contratos, NumericContract, spans y CFG; validador estructural.
- `src/backend/mod.rs`: frontera del backend.

Estos componentes son cimientos parciales B09.1/B09.2. No hay todavía selector, allocator, encoder, object writer, linker driver ni ejecutable nativo.
