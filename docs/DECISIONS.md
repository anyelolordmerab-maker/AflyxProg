# Decisiones de arquitectura de Aflyx

Este archivo registra decisiones acumulativas. La especificación normativa completa está en [00_MASTER_SPEC.md](00_MASTER_SPEC.md).

## ADR-0001 — Rust como lenguaje donante del compilador

**Estado:** aceptada.

El compilador inicial se implementa en Rust para aprovechar seguridad de memoria, tooling y rendimiento. Esto no determina el lenguaje de salida de Aflyx.

## ADR-0002 — C como primer backend de Aflyx

**Estado:** aceptada.

El primer backend genera C portable desde una IR propia. Rust no sustituye al backend C. La semántica y las optimizaciones no deben depender de GCC/Clang.

## ADR-0003 — IR independiente del backend

**Estado:** aceptada.

HIR/MIR serán representaciones propias. La generación C consume MIR, no AST. Backends futuros no deben exigir rediseñar el frontend.

## ADR-0004 — Checker como característica central

**Estado:** aceptada.

Aflyx incorporará contratos, refinamientos y obligaciones de prueba inspirados en Rattle. Los resultados distinguen PROBADO, REFUTADO, DESCONOCIDO y ERROR. DESCONOCIDO nunca autoriza eliminar comprobaciones.

## ADR-0005 — Efectos y concurrencia estructurada

**Estado:** aceptada como objetivo de lenguaje.

Se adoptan ideas de Blood: capacidades/efectos explícitos (`necesita`), errores declarados (`falla`), tareas estructuradas, cancelación y compilación incremental. La sintaxis y el modelo formal se cerrarán con ADR específicas antes de implementar.

## ADR-0006 — Seguridad por defecto

**Estado:** aceptada como objetivo de lenguaje.

Safe Aflyx no ofrece punteros crudos ni gestión manual de memoria. Ownership/borrowing, ausencia de data races y FFI insegura confinada requieren especificación formal antes de declararse garantías implementadas.

## ADR-0007 — Optimizador propio sobre MIR

**Estado:** aceptada como dirección; pases pendientes.

Aflyx implementará análisis y optimizaciones propias (SCCP, DCE, CSE/GVN, LICM, escape/alias analysis, bounds-check elimination, inlining, vectorización y optimización de tamaño) por etapas. Cada pase requiere pruebas de preservación y benchmarks.

## ADR-0008 — GitHub como fuente de verdad

**Estado:** aceptada.

El código, issues, PR, documentación y CI viven en GitHub. Termux/Android es una plataforma objetivo y compatibilidad a preservar, no el entorno obligatorio de ejecución del desarrollo ni de Actions.

## ADR-0009 — Targets iniciales

**Estado:** aceptada.

Linux x86_64 GNU es runner de CI. Android ARM64/Bionic (`aarch64-linux-android`) es target obligatorio. No asumir glibc/proot. El check cruzado Android no equivale a ejecución nativa en dispositivo.

## ADR-0010 — Disciplina de validación

**Estado:** aceptada.

No se hacen pushes especulativos. Se revisan workflow, formato exacto, compilación, tests, diff y target afectado antes de publicar. Un run anterior no valida commits posteriores. No se puede garantizar un run verde hasta que GitHub complete el SHA exacto.

## ADR pendientes

Requieren decisión explícita y pruebas: overflow por tipo, decimales, ownership/lifetimes, ABI y estándar C, sintaxis final de contratos, confianza del solver SMT, modelo de concurrencia/memoria, módulos/generics/traits y UI-IR.
