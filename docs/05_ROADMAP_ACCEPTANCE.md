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


## Estado de gates existentes — revisión 1.8

| Gate | Estado de implementación | Límite explícito |
|---|---|---|
| Frontend | Lexer/parser con spans, recuperación, límites de profundidad y corpus adversarial | Gramática v6 aún parcial; Unicode NFC pendiente |
| Semántica y símbolos | SymbolId, scopes, enteros/unidad/texto, inferencia de retorno, efectos y errores; contratos parseados, tipados y preservados en HIR | Sin obligatoriedad contractual, genéricos, structs/enums/traits completos ni decimales |
| CFG/dataflow | CFG, dominadores, liveness, reaching definitions, inicialización definida y aristas factibles | No equivale a ownership ni prueba formal |
| HIR | Lowering tipado y verificador estructural/semántico | Módulos ejecutables y tipos avanzados pendientes |
| MIR/SSA | MIR tipada, lowering HIR→MIR, CFG explícito, parámetros de bloque SSA y verificador invocado por CLI | No genera código ejecutable; faltan memoria, ownership, efectos en MIR y spans completos |
| Checker matemático | Intervalos + DBM + congruencias sobre CFG; reducción parcial DBM↔congruencias; SAT proposicional; verificador HIR conservador y contratos como metadatos tipados MIR | Sin VCs generales por ruta, SMT aritmético, contraejemplos generales, certificados ni kernel; reducción parcial |
| CLI/CI | `aflyx check` ejecuta semántica, HIR, MIR y CFG; Linux y Android ARM64/Bionic cross-check | Cross-check Android no demuestra ejecución nativa Termux |

**Última validación de código previa al bloque 1.19:** GitHub Actions #51701133102 pasó Linux x86_64 y Android ARM64/Bionic sobre `00468ed53808b340aa7e63fddb8a697c6365c05b`. El run #51709970645 también pasó sobre `169cce1407dd20f30239241c21c5a6b9b871cc01`, que solo actualizó README. Ninguno valida el nuevo lowering de contratos del bloque 1.19; ese gate queda pendiente hasta CI del SHA integrado. Android sigue siendo cross-check de compilación, no ejecución nativa Termux.

Un gate solo cambia a **Validado** cuando CI pasa sobre el SHA exacto. MIR/SSA ya está implementada y conectada al CLI; su validación debe seguir ligada al SHA. Siguen pendientes contratos verificables completos, ownership/borrowing/lifetimes, backend/runtime C, módulos/paquetes ejecutables, concurrencia, optimizador, UI-IR/IDE y auto-hospedaje. El estudio bibliográfico por bloque está en [docs/09_REFERENCE_STUDY.md](09_REFERENCE_STUDY.md).
