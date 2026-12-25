# Optimizador Aflyx y backend nativo

Este documento reemplaza el diseño histórico de backend C. La fuente única de alcance/estado es ROADMAP_MASTER.md; la arquitectura de codegen está en 11_NATIVE_CODEGEN.md.

## Optimizador propio sobre MIR

Aflyx no delegará toda la optimización al proveedor de código máquina. Los pases pertenecen al compilador Aflyx y operan sobre MIR verificada.

### O1
- Simplificación de CFG y bloques inalcanzables.
- Propagación de constantes/SCCP.
- DCE consciente de efectos.
- Copy propagation y CSE local.
- Simplificación de ramas y operaciones con semántica exacta.

### O2
- GVN, dominadores, liveness y análisis de rangos.
- Análisis de alias/escape y efectos.
- LICM solo con prueba de invariantes y traps.
- Eliminación de bounds/overflow checks solo cuando se demuestre seguridad.

### O3
- Inlining guiado por coste.
- Especialización y devirtualización seguras.
- Scalar replacement, stack-slot coloring y vectorización probada.
- Tail calls si ABI y semántica lo permiten.

### Os/Oz y PGO
- Optimización por tamaño, layout guiado por perfiles y PGO reproducible.
- Caché incremental por hashes de unidades, dependencias, flags y versión.

Cada pase debe declarar pre/postcondiciones, verificar MIR antes/después, incluir tests negativos y diferenciales O0↔optimizado, y aportar benchmarks reproducibles. UNKNOWN no autoriza transformaciones.

## Backend

El backend final es propio de Aflyx en Rust. Cranelift puede servir como proveedor AOT temporal, nunca como semántica o diseño definitivo. La implementación propia incluye LIR, selección de instrucciones, legalización, asignación de registros, frames, ABI, relocations y emisión ELF. El linker del sistema/LLD se usa como herramienta externa; no se reimplementa al inicio.

No se considera backend implementado hasta generar objetos y ejecutables nativos y ejecutarlos en Linux x86-64 y Android ARM64/Bionic, con equivalencia diferencial frente al intérprete MIR.
