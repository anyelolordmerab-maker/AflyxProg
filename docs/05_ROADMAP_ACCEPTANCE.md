# Aflyx v6 — Roadmap y criterios de aceptación

## Orden de construcción

1. Frontend robusto: lexer/parser, recuperación, AST y spans.
2. Semántica: símbolos, scopes, tipos, flujo y errores.
3. CFG/dataflow: dominadores, liveness, reaching definitions e inicialización definida con identidad de símbolo.
4. HIR y resolución completa de módulos.
5. MIR tipada, SSA/modelo de valores y verificador de invariantes.
6. Checker: intervalos, contratos, refinamientos, verification conditions y contraejemplos.
7. Ownership/borrowing, efectos y capacidades.
8. Backend nativo en Rust desde MIR (Cranelift AOT; JIT opcional y fuera del gate inicial); ABI C solo como frontera estable para helpers/runtime cuando sea necesario.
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
| MIR/SSA | MIR tipada, lowering HIR→MIR, CFG explícito, parámetros de bloque SSA, verificador y un intérprete MIR invocado por `aflyx run` | No genera código máquina/nativo; faltan memoria, ownership, efectos en MIR y spans completos; intérprete pendiente de validación en el HEAD actual |
| Backend AOT | Decisión: Cranelift en Rust; especificación normativa en `docs/11_NATIVE_CODEGEN.md` | No implementado: no emite todavía objetos ELF ni ejecutables; faltan lowering MIR→Cranelift IR, runtime ABI, linker/sysroot y ejecución nativa Linux/Android |
| Checker matemático | Intervalos + DBM + congruencias sobre CFG; SAT proposicional; contratos tipados MIR; generador experimental de VCs por rutas acíclicas | Sin descarga SMT, invariantes de bucle, contraejemplos generales, certificados ni kernel; generación MIR aún no integrada al CLI |
| CLI/CI | `aflyx check` ejecuta semántica, HIR, MIR y CFG; Linux y Android ARM64/Bionic cross-check | Cross-check Android no demuestra ejecución nativa Termux |

**Último CI completo del generador VC:** GitHub Actions #51711956308 (#532) pasó Linux x86_64 y Android ARM64/Bionic sobre `cfc95cedc439485526f8521d0dc0432e13747dbb`. El run #51712081962 (#535) también pasó completo sobre `e53b928b9a4d6c55ee44fc6d6fe37cd3c4c94f05` (documentación y README). El run #51711562233 (#520) falló por tres diferencias rustfmt y un import no usado; tests, release build, CLI smoke, whitespace y Android cross-check pasaron. El run #51711708862 (#523) detectó el import necesario solo para tests y un ajuste de formato; Android cross-check pasó, pero Linux falló al compilar tests. Se corrigió en `a0c46e1af207b700d28ccd0bda7dbc0b24fe94a3`. El run #51711843235 (#527) falló solo por orden de imports rustfmt; Android cross-check pasó. Se corrigió en `90369566540a15d173eb74d8d452317d47f3ff2b` y se añadió una prueba de propagación de argumentos SSA en joins. **El run #51711956308 (#532) pasó completo** sobre `cfc95cedc439485526f8521d0dc0432e13747dbb`: rustfmt, Clippy, tests, release build, CLI smoke, whitespace y Android cross-check. Esto valida el generador de VCs experimental, no su descarga con solver ni la verificación de bucles. El bloque 1.21 añade el comando `aflyx vc` y pruebas CLI. Run #51712255116 (#541) falló en rustfmt y Clippy (`items_after_test_module`); tests, release build, CLI smoke, whitespace y Android cross-check pasaron. Display se movió antes de tests y se corrigió formato. Run #51712418190 (#546) falló solo por una línea vacía final; Clippy, tests, release build, CLI smoke, whitespace y Android cross-check pasaron. Se corrigió en `d19bbf1c4e7c08c937045df58039ec8b2102c913`. El run #51712532173 (#549) pasó completo sobre `20f9e77ddc451aa4d7c82edf1157ec910c6520ae`: formato, Clippy, tests, release build, CLI smoke, whitespace y Android cross-check. El run #51712650159 (#551) también pasó completo sobre `7e5d5559c7dc00f5048528c628dfbd76b847ff18`. El bloque 1.21 queda validado como generador/inspector, no como solver. El bloque 1.22 añade descarga proposicional conservadora y pruebas CLI. Run #51712894504 (#559) falló solo por formato en `src/mir/vc.rs`; Clippy, tests, release build, CLI smoke, whitespace y Android cross-check pasaron. Se corrigió en `4e2c2d52c6d6980ee002b620d4003f28f12176d7`. El run #51713028696 (#562) pasó completo sobre `3c5a7db292fa41930a33175637392082cf962505`: formato, Clippy, tests, release build, CLI smoke, whitespace y Android cross-check. El bloque 1.22 queda validado como descarga proposicional conservadora; no es SMT aritmético ni prueba de rutas con ciclos. El run #51713108177 (#564) también pasó completo sobre `5c146444d34649d45e06c6b53de48f481756e1ee` (solo documentación). El run #51713221707 (#566) también pasó completo sobre `5a4785c114804114e18106aba4b7aba7daf2945c`. Android es cross-check de compilación, no ejecución nativa Termux.

**Último intento de validación S1:** run #51803685098 sobre `b797bc0b1384fb32d53f94c6398fadd6e05c79dd`. Linux: formato y Clippy fallaron; tests: 288 pasaron y 11 fallaron. También fallaron 2 pruebas de contratos y 1 semántica. Release build, CLI smoke y diff whitespace pasaron. Android ARM64/Bionic cross-check pasó. Las causas funcionales fueron: fixtures con identificadores reservados (`y`, `o`), igualdad/representación decimal, multiplicación intervalo cero×no acotado, saturación de `abs` cuantizado, enforcement de rango entero y una expectativa semántica obsoleta sobre suma cuantizada. Se añadieron correcciones y pruebas en commits posteriores con `[skip ci]`; **ninguna de esas correcciones está validada todavía**. El detalle de fallos no debe confundirse con una validación de los commits actuales.

Un gate solo cambia a **Validado** cuando CI pasa sobre el SHA exacto. MIR/SSA ya está implementada y conectada al CLI; su validación debe seguir ligada al SHA. Siguen pendientes contratos verificables completos, ownership/borrowing/lifetimes, backend/runtime C, módulos/paquetes ejecutables, concurrencia, optimizador, UI-IR/IDE y auto-hospedaje. El estudio bibliográfico por bloque está en [docs/09_REFERENCE_STUDY.md](09_REFERENCE_STUDY.md).

## Extensión científica e IA

El catálogo de dominios, reglas numéricas, tensores, autodiferenciación, GPU e interoperabilidad se mantiene en `docs/08_SCIENTIFIC_COMPUTING_AND_AI.md`. Los módulos `math`, `symbolic`, `science` y `units` son fundamentos experimentales: requieren integración progresiva con tipos fuente, HIR/MIR, runtime y backends. La presencia de targets CUDA/ROCm/Metal/Vulkan/WebGPU en metadatos no equivale a codegen ni ejecución de kernels.


## Extensión del roadmap — profundidad matemática, física y computación científica

Esta extensión es vinculante para el diseño y los contratos del lenguaje. No desplaza los prerequisitos del frontend, HIR/MIR, checker, runtime ni backend; añade una línea de producto que se integra cuando cada prerequisito esté disponible.

### Principios de arquitectura y coste (gates transversales)

- [ ] Mantener núcleo semántico pequeño; matemática avanzada, física, IA y solvers se distribuyen en módulos/bibliotecas opcionales.
- [ ] Imports explícitos, linking por uso y ausencia de dependencias científicas obligatorias en programas que no las utilicen.
- [ ] Definir perfiles reproducibles de build mínimo, estándar y científico.
- [ ] Medir tiempo/memoria de compilación, tamaño de binario y dependencias transitivas; fijar presupuestos antes de optimizar.
- [ ] Separar precisión de almacenamiento, acumulación y salida; declarar redondeo, overflow, NaN, infinitos y determinismo.
- [ ] Toda dimensión dinámica, tolerancia o supuesto científico debe quedar explícito y producir restricciones/runtime checks cuando no se demuestre estáticamente.
- [ ] Android ARM64/Bionic debe ejecutar el backend CPU sin depender de GPU, proot o glibc.

### Fases científicas

**S1 — Fundamentos numéricos y contratos**

**Estado: EN CURSO.** El catálogo compartido, los contratos tipados y el lowering numérico a HIR/MIR son solo una parte del bloque. S1 no se cierra en la frontera semántica/HIR/MIR: requiere ejecución real, conversiones aplicadas, comportamiento de error y pruebas end-to-end para cada dominio. La autoridad de aceptación es `IMPLEMENTATION_STATUS.md` y `docs/adr/ADR-001-numeric-model.md`.

- [x] Definir el catálogo y la semántica normativa de enteros I/U8–128, BigInt, racionales, Decimal32/64, IEEE-754 F16/BF16/F32/F64, complejos C64/C128, intervalos y cuantizados QInt4/QInt8/QUInt8.
- [x] Conectar tipos, literales y contratos numéricos a semantic/HIR/MIR en los casos actualmente soportados.
- [ ] Completar representación runtime y operaciones de todos los dominios; no aceptar tipos catalogados sin operaciones ejecutables.
- [ ] Completar conversiones reales y checked, incluidas reglas de precisión, redondeo, overflow, NaN, infinitos, subnormales y errores.
- [ ] Validar y completar el intérprete MIR acotado añadido en `src/mir/execute.rs`: valores numéricos, control de flujo SSA, llamadas, contratos y propagación determinista de errores. El prototipo y el CLI `run` ya están en la rama; aún no están validados por build/tests.
- [ ] Implementar backend AOT que traduzca MIR verificada a código máquina real mediante Cranelift; producir objetos ELF y ejecutables enlazados, no ensamblador ilustrativo ni bytecode/interpreter.
- [ ] Exponer `aflyx build archivo.aflyx -o programa` con selección explícita de target, optimización, debug info, linker/sysroot y diagnósticos; `aflyx run` podrá conservar el intérprete como referencia y ofrecer ejecución del binario generado.
- [ ] Primera matriz obligatoria: x86_64-unknown-linux-gnu y aarch64-linux-android; validar ABI, relocations, llamadas, stack alignment, retorno, errores y enlace con glibc/musl/Bionic según target. No inferir compatibilidad Android solo porque exista backend AArch64.
- [ ] Bajar todas las operaciones numéricas S1 a instrucciones nativas cuando la semántica lo permita; para BigInt, Decimal, racionales, complejos, intervalos y cuantizados usar helpers Rust con ABI explícita, sin duplicar ni debilitar NumericContract.
- [ ] Definir runtime ABI versionada, ownership de valores, manejo de errores/flags FP, límites de recursos, símbolos de helpers y compatibilidad binaria; no exponer layout interno Rust como ABI estable.
- [ ] Validar equivalencia diferencial intérprete MIR ↔ ejecutable nativo para cada operación/tipo/conversión, incluyendo overflow, redondeo, traps, NaN, infinitos, intervalos y cuantización.
- [ ] Ejecutar binarios generados en Linux y en Termux Android/Bionic nativo; el cross-compilation, el objeto ELF o el éxito del linker por sí solos no prueban ejecución correcta.
- [ ] Validar NumericContract en cada operación y conversión: rango, overflow, división, finitud, traps/flags IEEE y decimal, redondeo, precisión, tolerancias y cotas de error.
- [ ] Prevalidar el crecimiento de BigInt/Rational antes de asignaciones expansivas y demostrar que el presupuesto no produce falsos rechazos en operaciones dentro de los límites.
- [ ] Integrar políticas NumericContract seleccionables desde el lenguaje fuente; ninguna política de redondeo/overflow puede quedar almacenada sin aplicación efectiva.
- [ ] Completar redondeo dirigido en todas las operaciones reales/complex y demostrar semántica para potencias no enteras; mientras falte, rechazar explícitamente la combinación.
- [ ] Registrar y probar flags IEEE también en funciones trascendentales, conversiones y operaciones especiales; distinguir invalid, division-by-zero, overflow, underflow, inexact y subnormal.
- [ ] Completar la matriz de conversión para NaN/Inf, signed zero, subnormales, overflow y todos los dominios, no solo muestras finitas.
- [ ] Validar y ampliar las teorías aritméticas conectadas al checker: SAT proposicional, DBM y congruencias/residuos; mantener SAT/UNSAT/UNKNOWN sound y sin optimizaciones basadas en UNKNOWN.
- [ ] Validar intervalos vacíos/decorados, redondeo dirigido hacia fuera e inclusión garantizada; mantener funciones exp/ln/sin/cos conservadoras hasta disponer de cotas estrechas certificadas.
- [ ] Validar cuantización con escala, zero-point, saturación checked/saturating, acumulación i64 y kernels CPU de referencia; cubrir escalas mixtas y requantización.
- [ ] Añadir pruebas unitarias, property-based, diferenciales, fuzz/adversariales, límites y fuente→AST→semantic→HIR→MIR→runtime.
- [ ] Validar Linux x86_64 y Android ARM64/Bionic en CI sobre el SHA exacto; ejecutar además las pruebas numéricas nativas en Termux, sin proot/glibc.
- [ ] Publicar matriz de soporte por tipo/operación/conversión y benchmarks reproducibles; medir el coste para que los tipos avanzados no carguen programas que no los usan.

No se considera cerrado S1 mientras quede un tipo numérico solo nominal, una política contractual que el runtime ignore, una conversión no ejecutada, o un test de integración ausente. El cross-check Android de CI no sustituye la ejecución nativa en Termux.

**S2 — Unidades y física dimensional**
- [ ] Integrar `Quantity<T, Unit>` y dimensiones SI en tipos fuente y expresiones.
- [ ] Modelar conversiones lineales y afines, temperatura absoluta e intervalos.
- [ ] Contratos de compatibilidad dimensional y conservación de unidades.
- [ ] Bibliotecas iniciales de mecánica, cinemática y dinámica con unidades y supuestos declarados.

**S3 — Matemática exacta, discreta y simbólica**
- [ ] Conectar racionales, conjuntos, relaciones, cuantificadores finitos, congruencias y polinomios al lenguaje.
- [ ] Extender CAS por etapas: factorización, simplificación con condiciones de dominio, resolución de ecuaciones y derivación/integración donde sea posible.
- [ ] Mantener exactitud simbólica separada de evaluación numérica; no inventar primitivas elementales.
- [ ] Integrar únicamente fragmentos sound al checker y conservar UNKNOWN en teorías no soportadas.

**S4 — Álgebra lineal y análisis numérico**
- [ ] Runtime denso CPU para vectores/matrices con ownership, layout y strides definidos.
- [ ] LU, QR estable (Householder), Cholesky, SVD, autovalores y solvers iterativos.
- [ ] Normas, condicionamiento, estabilidad, tolerancias y estimaciones/cotas de error.
- [ ] Pruebas contra referencias independientes y casos mal condicionados.

**S5 — Cálculo, ecuaciones diferenciales y simulación**
- [ ] Derivadas, integrales numéricas adaptativas y cálculo multivariable.
- [ ] ODE/PDE, métodos explícitos/implícitos, estabilidad y control del error.
- [ ] Fourier/Laplace, señales, sistemas dinámicos y simulación.
- [ ] Contratos para condiciones iniciales/de frontera, conservación y dominio de validez.

**S6 — Probabilidad, estadística e inferencia**
- [ ] Catálogo de distribuciones, generadores aleatorios con semillas/streams explícitos.
- [ ] Inferencia, regresión, pruebas, intervalos, procesos estocásticos y Monte Carlo.
- [ ] Reproducibilidad, calidad de muestreo, supuestos y diagnósticos estadísticos.
- [ ] Separar estimaciones probabilísticas de garantías deterministas.

**S7 — Geometría, optimización e ingeniería**
- [ ] Geometría computacional, mallas, transformaciones, álgebra multilineal y métodos variacionales.
- [ ] Optimización lineal/cuadrática/convexa/no convexa y combinatoria.
- [ ] Mecánica de fluidos, termodinámica, electromagnetismo, óptica, control y robótica por bibliotecas.
- [ ] Validación con benchmarks y problemas de referencia publicados.

**S8 — Tensores, autodiferenciación e IA**
- [ ] Runtime tensorial CPU con almacenamiento real, strides, broadcasting, reductions y matmul.
- [ ] Reverse-mode tensorial con JVP/VJP, reglas de gradiente y checkpointing.
- [ ] Datasets, batching, loaders, modelos, pérdidas, métricas y loop de entrenamiento verificable.
- [ ] SGD/Adam tensoriales, validación, checkpoints y reproducibilidad.
- [ ] Cuantización y ejecución de inferencia; interoperabilidad explícita con formatos y runtimes externos.

**S9 — Paralelismo y aceleradores**
- [ ] SIMD/CPU paralela con determinismo y reducción explícitos.
- [ ] Backends CUDA, ROCm, Metal, Vulkan y WebGPU como módulos independientes.
- [ ] Gestión de memoria, kernels, sincronización, capacidades y pruebas en hardware real por backend.
- [ ] Mantener fallback CPU y validar rendimiento/corrección en cada target.

**S10 — Verificación científica avanzada**
- [ ] Ampliar dominios abstractos y teorías SMT de forma modular.
- [ ] Certificados comprobables por kernel pequeño; no confiar solo en salida del solver.
- [ ] Intervalos con redondeo dirigido, cotas de error y pruebas de invariantes/conservación.
- [ ] Presupuestos de recursos y resultados PROBADO/REFUTADO/DESCONOCIDO/ERROR.

### Criterios de cierre de cada fase

Una casilla no se marca por existir documentación, tokens, tipos nominales o metadatos. Cada fase requiere semántica, integración real, pruebas de borde y negativas, pruebas de propiedades/diferenciales, benchmarks reproducibles, actualización de `IMPLEMENTATION_STATUS.md` y CI del SHA exacto. Las pruebas Android deben distinguir cross-compilation de ejecución nativa Termux/Bionic.
