# Aflyx v6 — Backend propio y generación de código máquina

Decisión normativa: el backend final pertenece a Aflyx y se implementa en Rust. HIR y MIR permanecen como etapas distintas; el backend consume MIR verificada (o LIR derivada de ella) y no sustituye ninguna IR.

## 1. Qué genera Aflyx

La compilación AOT debe producir:
1. Objeto nativo relocatable (ELF en Linux/Android).
2. Ejecutable enlazado con el runtime Aflyx y bibliotecas del target.
3. Opcionalmente símbolos e información de depuración.

No cuenta como generación de máquina imprimir C/assembly, guardar MIR, producir bytecode interpretado o ejecutar el intérprete MIR.

## 2. Pipeline normativo

```text
.aflyx → lexer/parser → AST → resolución/semántica
       → CFG/HIR → MIR tipada + SSA → verificador
       → VCs/análisis → optimizador Aflyx → MIR re-verificada
       → LIR propia y neutral al target
       → backend Aflyx (AArch64 / x86-64)
       → objeto ELF → linker del target + runtime Aflyx
       → ejecutable nativo
```

HIR conserva estructura semántica de alto nivel. MIR hace explícitos CFG, valores SSA, operaciones, contratos y efectos. LIR representa operaciones cercanas a máquina. Codegen selecciona/emite instrucciones y objetos. Ninguna capa reemplaza a otra.

## 3. Backend propio: componentes obligatorios

- Descripción de target: ISA, data layout, endianess, ABI, calling convention, object format y relocations.
- LIR propia, versionada e independiente de Cranelift/LLVM.
- Selección de instrucciones y legalización de operaciones.
- Asignación de registros y spill/reload.
- Stack frames, alineación, prologue/epilogue y preservación de registros.
- Lowering de llamadas, retornos, parámetros SSA, branches y traps.
- Emisión de bytes de máquina y objetos ELF relocatable, símbolos y relocations.
- Runtime ABI Aflyx versionada para helpers numéricos y de memoria.
- Debug info y stack traces como etapa posterior al primer AOT estable.
- Verificación estructural del objeto y validación por linker externo.

No es requisito escribir un linker completo: usar LLD/linker del sistema mediante un driver de toolchain reproducible. No filtrar tipos o estructuras internas de un backend externo a las IR públicas de Aflyx.

## 4. Proveedor temporal y estrategia de transición

Cranelift puede utilizarse temporalmente para acelerar la primera ruta AOT y servir como referencia diferencial. En ese modo:
- la interfaz de backend, target description, runtime ABI y contratos siguen siendo Aflyx;
- Cranelift solo es el motor de lowering/emisión delegado;
- el artefacto se etiqueta como backend temporal;
- no se anuncia como backend propio terminado;
- no se permite que el IR/semántica de Cranelift se convierta en la especificación de Aflyx.

Transición obligatoria:
1. definir LIR/target model propios;
2. implementar AArch64 nativo y comparar contra el proveedor temporal;
3. implementar x86-64 nativo;
4. lograr paridad funcional, ABI y rendimiento aceptable;
5. retirar Cranelift del camino de producción; mantenerlo opcional para tests diferenciales si aporta valor.

## 5. Targets iniciales

| Target | ABI/objeto | Gate |
|---|---|---|
| x86_64-unknown-linux-gnu | System V AMD64 / ELF | objeto, enlace y ejecución Linux real |
| aarch64-linux-android | AAPCS64 / ELF / Bionic | NDK/LLD, sysroot/API level y ejecución Termux nativa |

La ISA AArch64 no implica automáticamente compatibilidad Android. Deben probarse ABI, alineación de stack, registros preservados, argumentos/retornos, relocations, símbolos, sysroot, API level y runtime Bionic. Proot/glibc no cuenta.

## 6. Lowering numérico y runtime ABI

- Enteros fijos, comparaciones, branches, shifts y bitwise se emiten inline cuando la semántica coincide exactamente.
- I/U128 se emiten inline solo si se preservan todas las reglas; de otro modo usan helpers de dos palabras.
- BigInt, racionales, Decimal32/64, F16/BF16 cuando no haya instrucción adecuada, complejos, intervalos y cuantizados usan helpers Rust versionados.
- ABI usa escalares repr(C), handles opacos o buffers documentados; nunca expone layouts internos de structs/enums Rust.
- Códigos de error/flags explícitos; no permitir unwinding Rust a través de la frontera ABI.
- La ABI preserva NumericContract: overflow, división, redondeo, precisión, finitud, traps/flags, saturación y límites de recursos.

## 7. CLI requerida

- aflyx check archivo.aflyx: semántica, HIR/MIR y verificación; no genera binario.
- aflyx run archivo.aflyx: intérprete MIR de referencia mientras exista y después modo nativo explícito.
- aflyx emit-obj archivo.aflyx -o programa.o: emite objeto relocatable.
- aflyx build archivo.aflyx -o programa: compila y enlaza ejecutable para target host.
- aflyx build --target aarch64-linux-android archivo.aflyx -o programa: cross-build con NDK/sysroot/API level.

Nunca degradar silenciosamente de AOT a intérprete. Error claro ante una operación o target no soportado.

## 8. Criterios de aceptación

1. MIR verificada → LIR → ELF válido → ejecutable enlazado.
2. Pruebas de funciones, llamadas, ramas, bucles, retornos, errores, símbolos, relocations y ABI.
3. Matriz de tipos×operaciones×conversiones de S1.
4. Equivalencia diferencial intérprete MIR↔ejecutable nativo.
5. Vectores de overflow, división por cero, precisión, redondeo, NaN/Inf, subnormales, intervalos, cuantización y límites.
6. Ejecución real Linux x86-64 y Termux Android ARM64/Bionic.
7. Backend propio AArch64 y x86-64 que emite instrucciones/objetos sin delegar selección/emisión a Cranelift o LLVM.
8. CI verde en SHA exacto, además de pruebas nativas en dispositivo Android.
9. Benchmarks reproducibles de compilación, tamaño y rendimiento.

El estado real, el orden y el gate de cierre se mantienen en ROADMAP_MASTER.md. Este documento no declara implementado ningún backend por sí mismo.
