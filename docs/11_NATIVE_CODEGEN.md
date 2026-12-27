# Backend nativo Aflyx — B09

**Estado verificado:** parcial/experimental, con camino nativo x86-64 de extremo a extremo para subset escalar, edge stubs para parámetros SSA y pruebas de ejecución de merge/loop. PR #16, CI #1037 SUCCESS, SHA `731a84abba1c8074862b868a960be592e6c15801` (783 tests en total: 464 de biblioteca y 319 en los demás targets de test).

## 1. Principios y límites

- La semántica y las IR pertenecen a Aflyx. El backend está escrito en Rust y no genera C como representación intermedia.
- El pipeline aceptado es MIR verificada → LIR → selección target → asignación → frames → bytes → ELF64 ET_REL → Clang/linker del target.
- Clang se usa como driver de ensamblado/enlace del objeto ELF, no como frontend ni como sustituto del selector/encoder Aflyx.
- Todo opcode, tipo, ABI o relocation no implementado debe fallar cerrado. No se emiten bytes aproximados.
- El soporte de un target solo se declara completo cuando hay ejecución nativa real. Cross-compilar el compilador a Android no prueba que Aflyx genere y ejecute programas en Termux/Bionic.

## 2. Targets y convenciones

| Target | Formato | Convención escalar implementada | Validación actual |
|---|---|---|---|
| x86_64-unknown-linux-gnu | ELF64 | System V AMD64: RDI, RSI, RDX, RCX, R8, R9; retorno RAX; stack args alineados a 16 | Programa Aflyx compilado, enlazado y ejecutado en CI Linux |
| aarch64-linux-android | ELF64 | AAPCS64: X0–X7; retorno X0; stack args con SP alineado a 16; LR preservado en funciones no-leaf | Tests de bytes y cross-check del compilador; falta ejecutar un binario Aflyx real en Termux |

La clasificación actual acepta parámetros y retornos Booleano y enteros Aflyx de 8/16/32/64 bits. Se normalizan los enteros estrechos con extensión signed/unsigned. Los argumentos se pasan primero por los registros enteros de la convención y luego por slots de 8 bytes en la pila. El clasificador ABI asigna argumentos escalares enteros a los GPR disponibles y clasifica el resto como argumentos de pila, sin imponer un máximo artificial derivado del encoder. El encoder/frame actual sí limita la codificación a 30 argumentos en pila (36 parámetros x86-64 y 38 AArch64); ese límite es de implementación y debe desaparecer al generalizar los offsets y el frame addressing, no es un límite del ABI ni del lenguaje.

No están implementados ABI de floats, vectores, structs/tuplas, retornos agregados indirectos, variádicos, FFI ni reglas completas de interoperabilidad C.

## 3. Selección y codificación (B09.3)

src/backend/select.rs consume MIR verificada y conserva NumericContract. La selección inicial distingue signed/unsigned, tipos enteros y booleanos. El encoder x86-64/AArch64 incluye constantes, movimientos, operaciones enteras soportadas, comparaciones, branches/jumps, retornos, traps, extensiones enteras exactas y llamadas directas locales.

Las llamadas se codifican como CALL rel32 en x86-64 y BL imm26 en AArch64. Los destinos locales se resuelven después de calcular el layout del módulo, respetando la alineación de 16 bytes que usa el ELF writer. Se rechazan destinos externos/ausentes y offsets fuera de rango; todavía no se emiten secciones de relocations ELF.

Los casts nativos siguen limitados a extensiones enteras exactas soportadas. Narrowing checked, saturating general, float conversions, Decimal, BigInt, Complejo, Intervalo, cuantizados y texto no están cerrados end-to-end.

## 4. Asignación y preservación (B09.4–B09.5)

- Linear scan determinista con liveness CFG.
- Los registros ABI de argumentos quedan reservados para la transferencia de entrada/salida.
- x86-64 usa un conjunto de asignación deliberadamente conservador; AArch64 reserva X0–X7 y X15/X16/X17 para ABI/scratch y evita X18 por Android.
- Los valores vivos a través de calls deben quedar en registros preservados o spills.
- Se emiten transfers spill/reload para el subset escalar y slots de frame alineados.
- Las funciones con llamadas alinean RSP a 16 antes del CALL; AArch64 conserva X29/X30 y restaura LR en epílogo.
- Las funciones que reciben stack args establecen frame pointer para cargar desde FP+16.
- Los argumentos de pila se reservan en un área alineada de 16 bytes y se restauran después de la llamada.

Los edge stubs se generan por arista y ejecutan parallel copies con resolución determinista de ciclos, incluyendo ciclos registro↔registro y spill↔spill. Hay cobertura de bytes para Jump/Branch, ciclos con spills y un critical edge; ejecución Linux de un merge SSA más un loop backedge. Esto no es aún un allocator de producción: faltan interval splitting/eviction, slot reuse avanzado, liveness sensible a edge para optimización, unwind y análisis de presión más preciso.

## 5. ELF, entrypoint y linker driver (B09.6–B09.7)

aflyx obj escribe ELF64 ET_REL para el subset aceptado. Las llamadas directas del mismo módulo se parchean por offsets de texto antes de serializar el objeto. No hay todavía relocations externas, PLT/GOT, símbolos externos, objetos de datos/rodata generales, DWARF ni unwind.

aflyx build usa una ruta distinta de obj:
1. verifica y compila el MIR al objeto Aflyx;
2. requiere una función __aflyx_principal que retorne Unidad;
3. genera un wrapper main nativo que llama al principal y devuelve exit code 0;
4. escribe un ELF64 temporal;
5. invoca clang --target=... con argumentos separados (sin shell), -pie, noexecstack, relro y now;
6. elimina el objeto temporal y devuelve el error real del linker si falla.

Se puede seleccionar el ejecutable Clang con AFLYX_CLANG. Para Android se requiere Clang configurado con sysroot/NDK o entorno Termux apropiado y API level explícito. El wrapper main no sustituye un runtime Aflyx: no implementa argv/env/stdout/stderr, panic, init/fini, TLS, threading ni helpers estándar.

## 6. Pruebas y evidencia

CI #1032 sobre SHA df384aa8a50fb0bf55327d793bb3cf4c36f0f4f8:
- 780 tests totales, sin fallos;
- rustfmt y Clippy estricto;
- compilación de todos los test targets y release;
- CLI smoke;
- examples/native_call.aflyx: función de nueve argumentos, con dos argumentos overflow en stack; el noveno valor se compara en un loop acotado por timeout, comprobando caller, callee y retorno; un retorno incorrecto hace fallar el smoke por timeout;
- examples/native_branch_args.aflyx: función con merge SSA por parámetros de bloque y loop backedge; ejecutable x86-64 ejecutado con timeout de 2 segundos como guardia contra una transferencia incorrecta/no terminante;
- objeto AArch64 de native_branch_args inspeccionado con readelf y cross-check de compilación Android ARM64/Bionic;
- ELF x86-64 de native_call validado como ET_REL con readelf (secciones/símbolos/sin relocations) y objdump; size informó 516 bytes de texto en ese snapshot.

La ejecución nativa de AArch64/Termux todavía no está demostrada. Los tests AArch64 verifican selección y bytes de máquina, no la ejecución en un dispositivo Android.

## 7. Funcionalidad que sigue fuera del subset

- CFG general con todos los patrones de múltiples predecesores, loops anidados/irreducibles y pruebas diferenciales exhaustivas (un critical edge y un loop backedge sí están cubiertos);
- llamadas indirectas, símbolos externos, PLT/GOT y relocations ELF;
- exports/visibility ABI, FFI y compatibilidad C completa;
- ABI de float/SIMD, agregados, retornos grandes y variádicos;
- layout general de datos, globals, TLS, inicializadores y linker scripts;
- runtime Aflyx, biblioteca estándar, argv/env/I/O, errores/panic, threads/async;
- DWARF, unwind, debugger y stack traces;
- ejecución real en Termux ARM64/Bionic y pruebas de otros targets.

## 8. Gate de cierre B09

B09 no se etiqueta terminado hasta que:
- MIR inválida no pueda llegar a codegen;
- LIR/target legalization y ABI estén especificadas y verificadas;
- llamadas locales/externas, relocations y ELF pasen herramientas independientes;
- ABI de funciones, stack, aggregates, floats y FFI tengan tests diferenciales;
- linker driver y runtime ABI sean reproducibles y seguros;
- debug info/unwind permitan stack traces;
- corpus MIR interpreter ↔ ejecutable no tenga discrepancias no resueltas;
- programas reales se compilen, enlacen y ejecuten en Linux y Termux Android ARM64/Bionic;
- fuzz/property/adversarial tests y CI pasen en el SHA exacto.

## 9. Referencias comparativas consultadas

- Rattle — language guide: https://github.com/anthropics/rattle/blob/main/rattle/docs/GUIDE.md. Proof obligations para overflow, bounds y casts; sus obligaciones deben traducirse a contratos Aflyx sin asumir que una anotación equivale a una prueba.
- Blood — language guide: https://github.com/anomalyco/blood/blob/dev/docs/guide/language.md. Sintaxis, visibilidad, tipos, ownership y reglas de lenguaje; su modelo se compara con Aflyx, no se copia automáticamente.
- Rust compiler guide — MIR: https://rustc-dev-guide.rust-lang.org/mir/index.html. CFG y separación entre frontend, MIR y lowering.
- System V AMD64 psABI: https://gitlab.com/x86-psABIs/x86-64-ABI. Registro/stack argument passing, alineación y preservación.
- Arm ABI — AAPCS64: https://github.com/ARM-software/abi-aa/blob/main/aapcs64/aapcs64.rst. Parámetros X0–X7, stack y link register.
- Android NDK — other build systems: https://developer.android.com/ndk/guides/other_build_systems. Integración de Clang/sysroot/target Android.

Rattle y Blood permanecen como referencias obligatorias y permanentes, junto con Rust, Go, Zig, Swift, LLVM/MLIR, SPARK y CompCert. Cada decisión se valida contra la semántica y la madurez real de la fuente y contra los requisitos de Aflyx.


## 8. Referencias normativas para cerrar B09

- System V AMD64 psABI: https://gitlab.com/x86-psABIs/x86-64-ABI — clasificación por eightbytes (INTEGER, SSE, SSEUP, MEMORY y otras clases), asignación/rollback de aggregates, retornos y reglas variádicas.
- Arm AAPCS64 2026Q3: https://github.com/ARM-software/abi-aa/blob/main/aapcs64/aapcs64.rst — bancos GPR y SIMD/FP, reglas de marshaling, HFA/HVA, parámetros variádicos, registros preservados y retorno indirecto mediante X8.
- ELF gABI: https://gabi.xinuos.com/elf/ — tablas de símbolos, REL/RELA, GOT/PLT, segmentos dinámicos y resolución por linker/loader.

Estas referencias describen estándares completos; el soporte actual de Aflyx continúa limitado al subset enumerado arriba. La implementación debe modelar la clasificación ABI como asignaciones por argumento y clase de retorno, no como una lista de GPR más un contador de argumentos de pila.
