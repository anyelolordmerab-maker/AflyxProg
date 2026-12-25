# Aflyx v6 — Rendimiento del compilador y del código generado

**Autoridad:** [ROADMAP_MASTER.md](ROADMAP_MASTER.md).  
**Principio:** velocidad muy alta sin eliminar características ni garantías.  
**Estado:** arquitectura y primeras mejoras parciales; no hay baseline cuantitativo ni compilación incremental terminada.

## 1. Dos objetivos distintos

### 1.1 Compilador rápido
Medir latencia de CLI, throughput lexer/parser, resolución, tipos/efectos/contratos, lowering AST→HIR→MIR, verificación/VCs, codegen/linking, memoria máxima, compilación fría/caliente e incremental.

### 1.2 Programas Aflyx rápidos
Medir latencia, throughput, escalabilidad, memoria, asignaciones, tamaño, loops, llamadas, colecciones, strings, concurrencia, kernels científicos, tensores y cargas IA por target. No confundir mejora del compilador con mejora del programa.

## 2. Arquitectura de rendimiento
Pipeline: source → lex/parse → AST → resolución → semántica → CFG/HIR → MIR → verificación → optimización → MIR re-verificada → LIR → codegen → objeto → linker.

Reglas:
1. Cada etapa produce un artefacto reutilizable.
2. Evitar clones profundos y conversiones de formato innecesarias.
3. Recorridos source/tokens/IR O(n) o cercanos, salvo algoritmos documentados.
4. Separar diagnósticos del camino exitoso.
5. Sustituir estructuras hash por vectores/índices densos solo si benchmark lo demuestra.
6. Reutilizar análisis por módulo/función con invalidación correcta.
7. Paralelizar solo unidades independientes y ordenar resultados determinísticamente.

## 3. Compilación incremental
La idea original de Aflyx v5 proponía cachear definiciones por hashes para no reanalizar ni regenerar funciones que no cambiaron. Aflyx v6 exige:
- hash de contenido normalizado por módulo/definición y dependencias semánticas;
- claves con versión del compilador/IR, target, flags, features, NumericPolicy y configuración de verificación;
- grafo de imports, símbolos, tipos, efectos, contratos, genéricos y constantes;
- invalidación transitiva de consumidores de interfaces públicas;
- caché por etapa (parse, resolución, HIR/MIR, VCs/proofs, codegen);
- almacenamiento atómico, formato versionado, checksums y tolerancia a corrupción;
- spans ligados a revisión del source; nunca reutilizar spans obsoletos;
- cache hit y clean build producen el mismo resultado semántico y artefacto.

Añadir un hash o un directorio no demuestra incrementalidad. Cierre exige invalidación, dependencias transitivas, concurrencia, corrupción, cambios de target/flags y equivalencia con clean build.

## 4. Optimizador y semántica
O0 es la referencia. B14:
- O1: CFG simplification, constant folding, SCCP, DCE, copy propagation, local CSE.
- O2: GVN, range analysis, alias/escape, LICM y eliminación de checks PROVEN.
- O3: inlining, specialization, vectorization y PGO con evidencia.
- Os/Oz: optimización de tamaño.

Preservar contratos, efectos, capacidades, errores, spans necesarios, overflow checked/wrapping/saturating, precisión, redondeo, IEEE flags, traps, unidades/dimensiones y tolerancias. UNKNOWN nunca habilita transformaciones que requieren prueba. Cada transformación necesita verifier y differential tests contra O0/intérprete.

## 5. Fast paths sin pérdida de capacidades
- Enteros fijos: instrucciones nativas solo cuando coincidan exactamente con NumericContract.
- I/U128: pares de palabras/helpers cuando la ISA no ofrezca semántica equivalente.
- BigInt/racionales/Decimal: mantener exactitud y optimizar implementación/asignaciones sin cambiar resultados.
- IEEE: preservar signed zero, NaN, Inf, subnormales, flags y rounding mode.
- Intervalos: conservar outward rounding y soundness.
- Cuantizados: preservar escala, zero-point, saturación y acumulación definida.
- Ciencia/IA: kernels especializados solo con shape/layout/device/precisión/error validados.
- Contratos: eliminar checks dinámicos solo si PROVEN; UNKNOWN conserva el check o rechaza según política.

## 6. Primeras mejoras en B09

### 6.1 Layout de líneas en una pasada
Antes, apply_layout volvía a contar todos los bytes anteriores para calcular el número de línea de cada línea con tokens. El trabajo acumulado podía crecer cuadráticamente en archivos con muchas líneas. Ahora mantiene un cursor monotónico y deja de volver a contar el prefijo completo del archivo para cada línea; los escaneos de indentación quedan locales a cada línea. Se agregan regresiones para líneas vacías y bloques anidados.

### 6.2 Menos asignaciones y clones en lexer/parser

El lexer compara palabras clave directamente contra el slice del source y solo crea un String cuando el token realmente es un identificador. El parser consume los tokens moviéndolos fuera del buffer y reserva el clon únicamente para EOF, evitando clonar payloads String en cada avance. Una regresión comprueba que nombres y parámetros sobreviven intactos en el AST.

### 6.3 Reutilización de MIR en CLI
Antes, analyze_source bajaba HIR→MIR para validar y descartaba el resultado; run, vc y verify volvían a ejecutar el lowering. Ahora el resultado MIR validado se conserva en AnalyzedProgram y se reutiliza. No se elimina ninguna validación.

### 6.4 Benchmark de pipeline
Se añade cargo bench --bench compiler_pipeline con corpus determinista y mediciones separadas de lexer/parser, resolución/semántica, HIR, MIR/verificación y full-check/CFG. Aún no hay resultados comparativos oficiales. Ejecutar en Linux y Termux y registrar CPU, Rust, flags, energía/temperatura, repeticiones y corpus. El benchmark numérico existente se mantiene.

### 6.5 Backend: coste y corrección del allocator

El allocator inicial trabaja sobre SSA/CFG: calcula use/def y liveness hasta punto fijo con una worklist de predecesores (sólo reevalúa bloques afectados), convierte los rangos vivos en intervalos conservadores y usa linear scan determinista. El coste de asignación es O(V log V) por ordenación, con conjunto activo acotado por los registros físicos; no materializa un grafo de interferencias cuadrático ni crea buffers temporales por valor. Prefiere caller-saved cuando no hay calls y restringe los valores vivos a través de calls a callee-saved; respeta clobbers implícitos de calls y RAX/RDX en división x86. Los intervalos pueden sobreaproximar CFG/backedges y producir spills adicionales a cambio de simplicidad/velocidad. El planificador reserva slots y salva sólo los callee-saved utilizados. No hay medidas comparativas todavía; una alternativa graph-coloring sólo se justificará si benchmarks reales muestran una mejora relevante sin aumentar demasiado el tiempo de compilación.

### 6.6 Benchmark del backend nativo

`cargo bench --bench native_backend` mide por separado selección MIR→target, linear scan, encoder, planificación de frames, ELF writer y MIR→ELF completo para x86_64 y AArch64. Usa el mismo MIR leaf determinista y no publica cifras de referencia hasta ejecutarse en hardware identificado. El benchmark debe compararse antes/después en el mismo dispositivo y registrar p50/p95 y temperatura en Termux; no debe convertirse en gate hasta disponer de baseline estable.

## 7. Metodología
Registrar SHA/árbol limpio, CPU/arquitectura/OS/kernel, Rust/Cargo/target, modo/flags, corpus/checksum, calentamiento, repeticiones, p50/p95/min/max, tiempo de pared/CPU, memoria y allocations si hay profiler.

Medir build frío, CLI fría, proyectos pequeños/medianos/grandes, segundo build sin cambios, cambio local, cambio de interfaz pública, workloads científicos/IA y ejecución nativa por target. No atribuir a Aflyx benchmarks de terceros. No fijar gates hasta tener baseline estable.

## 8. Orden
1. Eliminar trabajo redundante y añadir benchmarks por fase y por backend.
2. Perfilar lexer/parser, resolver, checker, HIR/MIR y diagnósticos.
3. Añadir profiling opcional por etapa.
4. Diseñar cache keys y grafo incremental; iniciar por parse/HIR por módulo.
5. Extender invalidación a semántica, contratos/VCs y codegen.
6. Paralelismo determinista por módulos.
7. Pases B14 con pruebas de preservación.
8. Optimizar codegen por target/workload; PGO/vectorización tras baseline.
9. Publicar comparativas Linux x86_64 y Termux ARM64.

## 9. Criterios de aceptación
Ninguna garantía perdida; pipeline medido por fases; mejoras antes/después en el mismo hardware; sin regresiones en contratos/efectos/overflow/precisión/UNKNOWN; incrementalidad equivalente a clean build; optimizador equivalente a O0; rendimiento nativo medido por target; CI y pruebas Termux sobre SHA exacto.
