# Aflyx — documentación del proyecto

La especificación maestra es la fuente normativa de objetivos y decisiones del lenguaje.

## Lectura obligatoria

1. [Especificación maestra v6](00_MASTER_SPEC.md) — visión, semántica, arquitectura, checker, optimizador, backend C, plataformas y roadmap.
2. [Estado real de implementación](IMPLEMENTATION_STATUS.md) — qué existe en código y qué sigue pendiente.
3. [Frontend actual](FRONTEND_03.md) — gramática/semántica implementada y limitaciones.
4. [Soporte de plataformas](PLATFORM_SUPPORT.md) — Linux y Android ARM64/Bionic.
5. [Diseño detallado del optimizador y backend C](OPTIMIZATION_AND_C_BACKEND.md) — requisitos del pipeline, pases y backend C.
6. [Estudio de fuentes y ejemplos de lenguajes](09_REFERENCE_STUDY.md) — referencias primarias por bloque y decisiones comparadas.

## Reglas para contribuir

- GitHub es el entorno de trabajo y fuente de verdad.
- No ejecutar Actions desde Termux ni exigir comandos en el teléfono para avanzar.
- Rust es el lenguaje inicial del compilador; C es el primer backend de Aflyx. No confundirlos.
- No desarrollar optimizaciones sobre AST; esperar a HIR/MIR tipadas.
- No afirmar que un objetivo está implementado sin código, pruebas y validación del SHA exacto.
- Antes de abrir PR, inspeccionar el diff, ejecutar las validaciones disponibles y revisar las restricciones reales del workflow.
- Los cambios solo documentales están excluidos de CI por los filtros actuales `paths-ignore`; no generar runs artificiales para ellos.
- No prometer que un run será verde antes de ejecutarse. Reducir riesgo con validación previa y comunicar el resultado real.

## Vocabulario de estado

- **Especificado:** existe un diseño acordado.
- **Implementado:** existe código funcional y pruebas.
- **Validado:** los checks relevantes pasaron en el SHA indicado.
- **Experimental:** existe un prototipo con limitaciones explícitas.
- **Pendiente:** no debe presentarse como capacidad disponible.
