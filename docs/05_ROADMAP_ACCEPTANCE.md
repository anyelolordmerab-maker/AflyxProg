# Aflyx v6 — Roadmap y criterios de aceptación

## Orden de construcción

1. Frontend robusto: lexer/parser, recuperación, AST y spans.
2. Semántica: símbolos, scopes, tipos, flujo y errores.
3. CFG/dataflow: dominadores, liveness, reaching definitions e inicialización definida con identidad de símbolo.
4. HIR y resolución completa de módulos.
5. MIR tipada, SSA/modelo de valores y verificador de invariantes.
6. Checker: intervalos, contratos, refinamientos, verification conditions y contraejemplos.
7. Ownership/borrowing, efectos y capacidades.
8. Backend C portable desde MIR y runtime mínimo.
9. Optimizador propio sobre MIR: O1/O2/O3/Os/Oz, explicación y benchmarks.
10. Biblioteca estándar, módulos, paquetes y tooling.
11. Concurrencia estructurada y async.
12. UI-IR, runtime UI, renderers e IDE TUI `aide`.
13. Windows y otros targets después de validación real.
14. Auto-hospedaje y bootstrap reproducible.
15. El lenguaje debe servir incluso para entrenamiento de IA y desarrollo de la IA.

No saltar prerequisitos semánticos para adelantar un backend o una optimización.

## Gates por característica

Cada característica requiere:
- semántica escrita y coherente con la especificación;
- implementación integrada, no un parche aislado;
- tests positivos, negativos y de límites;
- pruebas de regresión;
- spans y diagnósticos correctos;
- formato, build y tests pertinentes;
- compatibilidad de targets afectados;
- CI verde para el SHA exacto cuando cambie código cubierto;
- actualización de `IMPLEMENTATION_STATUS.md`.

## Optimizaciones

Cada pase necesita:
- precondiciones y postcondiciones verificables de MIR;
- pruebas de preservación semántica;
- tests negativos de overflow, alias, efectos y errores;
- comparación diferencial O0 vs optimizado;
- benchmarks reproducibles de tiempo, memoria y tamaño;
- registro del commit, toolchain, hardware y flags.

## Definición de estados

- Especificado: diseño documentado.
- Implementado: código y tests existen.
- Validado: checks pertinentes pasaron en el SHA indicado.
- Experimental: prototipo con limitaciones.
- Pendiente: no anunciar como capacidad disponible.

## CI y prevención de runs rojos

No existe garantía matemática de run verde antes de ejecutarlo. La política es evitar pushes especulativos:
1. leer el workflow real;
2. revisar el diff completo y dependencias;
3. ejecutar localmente el mismo rustfmt/toolchain si el entorno lo permite;
4. ejecutar tests/build offline equivalentes;
5. revisar diff whitespace;
6. verificar target Android;
7. hacer un único PR coherente;
8. comprobar el SHA exacto en GitHub.

Un run anterior nunca valida un commit posterior.
