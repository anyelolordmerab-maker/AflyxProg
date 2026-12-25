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
| Checker matemático | Intervalos + DBM + congruencias sobre CFG; SAT proposicional; contratos tipados MIR; generador experimental de VCs por rutas acíclicas | Sin descarga SMT, invariantes de bucle, contraejemplos generales, certificados ni kernel; generación MIR aún no integrada al CLI |
| CLI/CI | `aflyx check` ejecuta semántica, HIR, MIR y CFG; Linux y Android ARM64/Bionic cross-check | Cross-check Android no demuestra ejecución nativa Termux |

**Último CI completo del generador VC:** GitHub Actions #51711956308 (#532) pasó Linux x86_64 y Android ARM64/Bionic sobre `cfc95cedc439485526f8521d0dc0432e13747dbb`. El run #51712081962 (#535) también pasó completo sobre `e53b928b9a4d6c55ee44fc6d6fe37cd3c4c94f05` (documentación y README). El run #51711562233 (#520) falló por tres diferencias rustfmt y un import no usado; tests, release build, CLI smoke, whitespace y Android cross-check pasaron. El run #51711708862 (#523) detectó el import necesario solo para tests y un ajuste de formato; Android cross-check pasó, pero Linux falló al compilar tests. Se corrigió en `a0c46e1af207b700d28ccd0bda7dbc0b24fe94a3`. El run #51711843235 (#527) falló solo por orden de imports rustfmt; Android cross-check pasó. Se corrigió en `90369566540a15d173eb74d8d452317d47f3ff2b` y se añadió una prueba de propagación de argumentos SSA en joins. **El run #51711956308 (#532) pasó completo** sobre `cfc95cedc439485526f8521d0dc0432e13747dbb`: rustfmt, Clippy, tests, release build, CLI smoke, whitespace y Android cross-check. Esto valida el generador de VCs experimental, no su descarga con solver ni la verificación de bucles. El bloque 1.21 añade el comando `aflyx vc` y pruebas CLI. Run #51712255116 (#541) falló en rustfmt y Clippy (`items_after_test_module`); tests, release build, CLI smoke, whitespace y Android cross-check pasaron. Display se movió antes de tests y se corrigió formato. Run #51712418190 (#546) falló solo por una línea vacía final; Clippy, tests, release build, CLI smoke, whitespace y Android cross-check pasaron. Se corrigió en `d19bbf1c4e7c08c937045df58039ec8b2102c913`. El run #51712532173 (#549) pasó completo sobre `20f9e77ddc451aa4d7c82edf1157ec910c6520ae`: formato, Clippy, tests, release build, CLI smoke, whitespace y Android cross-check. El run #51712650159 (#551) también pasó completo sobre `7e5d5559c7dc00f5048528c628dfbd76b847ff18`. El bloque 1.21 queda validado como generador/inspector, no como solver. El bloque 1.22 añade descarga proposicional conservadora y pruebas CLI. Run #51712894504 (#559) falló solo por formato en `src/mir/vc.rs`; Clippy, tests, release build, CLI smoke, whitespace y Android cross-check pasaron. Se corrigió en `4e2c2d52c6d6980ee002b620d4003f28f12176d7`. El run #51713028696 (#562) pasó completo sobre `3c5a7db292fa41930a33175637392082cf962505`: formato, Clippy, tests, release build, CLI smoke, whitespace y Android cross-check. El bloque 1.22 queda validado como descarga proposicional conservadora; no es SMT aritmético ni prueba de rutas con ciclos. El run #51713108177 (#564) también pasó completo sobre `5c146444d34649d45e06c6b53de48f481756e1ee` (solo documentación). El run #51713221707 (#566) también pasó completo sobre `5a4785c114804114e18106aba4b7aba7daf2945c`. Android es cross-check de compilación, no ejecución nativa Termux.

Un gate solo cambia a **Validado** cuando CI pasa sobre el SHA exacto. MIR/SSA ya está implementada y conectada al CLI; su validación debe seguir ligada al SHA. Siguen pendientes contratos verificables completos, ownership/borrowing/lifetimes, backend/runtime C, módulos/paquetes ejecutables, concurrencia, optimizador, UI-IR/IDE y auto-hospedaje. El estudio bibliográfico por bloque está en [docs/09_REFERENCE_STUDY.md](09_REFERENCE_STUDY.md).

## Extensión científica e IA

El catálogo de dominios, reglas numéricas, tensores, autodiferenciación, GPU e interoperabilidad se mantiene en `docs/08_SCIENTIFIC_COMPUTING_AND_AI.md`. Los módulos `math`, `symbolic`, `science` y `units` son fundamentos experimentales: requieren integración progresiva con tipos fuente, HIR/MIR, runtime y backends. La presencia de targets CUDA/ROCm/Metal/Vulkan/WebGPU en metadatos no equivale a codegen ni ejecución de kernels.
