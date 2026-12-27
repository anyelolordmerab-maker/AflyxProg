# Gobierno del roadmap y criterios de aceptación

La única fuente de verdad para el orden vigente, alcance, estados reales, evidencias y criterios de cierre es:

- [Roadmap maestro Aflyx](ROADMAP_MASTER.md)

El desglose técnico de bloques, subbloques, dependencias, entregables, gates y secuencia de ejecución se encuentra en:

- [Plan de ejecución detallado B00–B23](ROADMAP_EXECUTION_DETAIL.md)

Este documento no mantiene fases, estados ni criterios duplicados. Toda modificación de alcance o estado debe reflejarse primero en `docs/ROADMAP_MASTER.md`. El plan detallado puede ampliar el cómo ejecutar y validar cada componente, pero no puede declarar un estado distinto del roadmap maestro.

Reglas:
- especificado ≠ implementado ≠ validado ≠ disponible;
- el estado se atribuye al SHA exacto y a la evidencia CI correspondiente;
- un subbloque no se cierra con scaffolding, documentación o tests superficiales;
- Android ARM64/Bionic cross-compilation y ejecución nativa Termux son gates diferentes;
- los resultados UNKNOWN/DESCONOCIDO no prueban corrección.
