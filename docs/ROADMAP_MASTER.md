# Aflyx — Roadmap maestro único
**Versión:** 1.0  
**Rama auditada:** `work/congruence-analysis`  
**HEAD base de esta auditoría:** `f06b0e915d58d227684f8360f7a93995fdc98500`  
**Actualización documental/correctiva:** commits posteriores en la misma rama; el HEAD exacto se registra en GitHub.  
**Estado global:** EN DESARROLLO. Aflyx todavía no es un lenguaje de uso general funcional de extremo a extremo.  
**Autoridad:** este documento es la única fuente de verdad para alcance, orden, criterios de cierre y estado de bloques.

> Regla innegociable: especificado ≠ implementado ≠ validado ≠ disponible. Un módulo, tipo, token, IR, test escrito o cross-check de compilación no demuestra por sí solo que el usuario pueda compilar, enlazar y ejecutar un programa Aflyx en el target.

---

## 0. Objetivo final y definición de éxito

Aflyx será un lenguaje generalista, multiparadigma, legible, seguro por defecto, eficiente, verificable y multiplataforma. Debe cubrir primero las tareas normales que cualquier lenguaje debe poder realizar y, después, ofrecer capacidades diferenciales en verificación, sistemas numéricos/científicos, IA, UI/UX y multimedia.

### 0.1 Producto final

Un usuario debe poder, sin herramientas privadas ni pasos manuales ocultos:

1. instalar el compilador y comprobar su versión;
2. crear un proyecto reproducible;
3. escribir código fuente Aflyx;
4. formatearlo y obtener diagnósticos útiles;
5. comprobar tipos, nombres, efectos, contratos y seguridad;
6. compilar a un ejecutable nativo;
7. enlazar bibliotecas propias y externas;
8. ejecutar el programa y propagar correctamente argumentos, salida y código de salida;
9. crear, importar, probar, documentar, empaquetar y distribuir módulos;
10. depurar y perfilar programas;
11. reutilizar una biblioteca estándar estable;
12. ejecutar el mismo programa con semántica definida en los targets declarados.

### 0.2 Principios no negociables

- Compilador inicial escrito en Rust.
- Semántica, AST, HIR, MIR, análisis y optimizaciones pertenecen a Aflyx.
- HIR y MIR no se sustituyen por el generador de código.
- El backend consume MIR verificada; nunca genera directamente desde AST.
- La arquitectura de codegen, su ABI, sus reglas de lowering y su integración con runtime son propias de Aflyx.
- Se permite un backend externo temporal (Cranelift) como puente AOT y referencia diferencial. No será la semántica ni el diseño definitivo de Aflyx.
- Objetivo de madurez: backend de máquina propio en Rust, con selección de instrucciones, asignación de registros, frames, ABI, relocaciones y emisión de objetos implementados y probados por Aflyx.
- No reimplementar un linker en la primera etapa: usar LLD/linker del target mediante una interfaz de toolchain estable.
- Código seguro sin punteros crudos ni gestión manual de memoria; cualquier frontera insegura futura debe quedar explícita, mínima y auditada.
- Android ARM64/Bionic nativo es target obligatorio. Proot/glibc no cuenta como sustituto.
- GitHub es fuente de verdad. Termux es target de compatibilidad/ejecución nativa; no se exige ejecutar Actions desde el teléfono.
- Los resultados UNKNOWN/DESCONOCIDO nunca autorizan quitar checks, asumir corrección o realizar optimizaciones no demostradas.

### 0.3 Estados oficiales

| Estado | Significado |
|---|---|
| NO INICIADO | No hay implementación integrada. |
| ESPECIFICADO | Diseño y alcance están documentados; no implica código. |
| PARCIAL | Hay código, pero falta parte del alcance funcional o integración. |
| EXPERIMENTAL | Existe un prototipo conectado o aislado, con límites relevantes. |
| IMPLEMENTADO | Alcance del subbloque está completo en código y tiene pruebas pertinentes. |
| VALIDADO | Implementado y todos los gates pertinentes pasan en el SHA indicado. |
| BLOQUEADO | No puede cerrarse hasta resolver una dependencia o defecto concreto. |
| CERRADO | Cumple todos los criterios, tiene evidencia reproducible y no quedan límites obligatorios abiertos. |

Un bloque solo se cierra cuando todos sus subbloques obligatorios están CERRADOS. No se usa un porcentaje estimado para ocultar un gate pendiente.

---

## 1. Arquitectura y pipeline definitivos

```text
archivo .aflyx
  → lexer con spans
  → parser recuperable
  → AST
  → resolución de módulos, nombres y símbolos
  → tipos, flujo, efectos, ownership y contratos
  → CFG / análisis de datos
  → HIR tipada
  → MIR tipada + CFG explícito + SSA
  → verificador MIR
  → VCs / análisis matemático
  → optimizador Aflyx sobre MIR
  → MIR optimizada y re-verificada
  → LIR propia y neutral respecto al target
  → backend Aflyx del target
  → objeto nativo ELF/COFF/Mach-O según target
  → linker del target + runtime Aflyx
  → ejecutable, biblioteca o artefacto solicitado
```

**HIR** conserva estructura de alto nivel y significado semántico útil para diagnósticos y transformaciones. **MIR** expresa flujo de control, valores, operaciones, efectos y contratos en forma explícita para análisis, verificación y optimización. **LIR** prepara operaciones para el target. **Codegen** convierte LIR en instrucciones y objetos de máquina. Ninguna de estas capas reemplaza a las anteriores.

### 1.1 Backend propio: decisión

El producto final tendrá backend propio de Aflyx. El plan de implementación es incremental:

1. backend Aflyx AOT con interfaz propia y Cranelift como proveedor temporal;
2. definir LIR y modelo de instrucciones Aflyx sin filtrar tipos internos de Cranelift;
3. implementar backend AArch64 propio y probarlo diferencialmente contra Cranelift;
4. implementar x86-64 propio;
5. retirar Cranelift del camino de producción cuando los backends Aflyx cumplan paridad, estabilidad y rendimiento;
6. conservar Cranelift/LLVM como referencias opcionales de pruebas si aportan valor.

El primer hito de ejecutables nativos puede usar Cranelift AOT; eso no se debe presentar como backend de máquina propio terminado. El hito de backend propio exige emitir instrucciones y objetos sin delegar la selección/emisión de instrucciones a Cranelift o LLVM.

---

## 2. Estado real auditado por bloques

Los estados siguientes describen lo que la rama y la documentación de implementación permiten afirmar. Las correcciones de compilación aplicadas durante esta actualización documental aún no están validadas por CI; por tanto no cambian ningún estado a VALIDADO.

| ID | Bloque | Estado real | Resultado pendiente para cierre |
|---|---|---|---|
| B00 | Arquitectura y especificación | PARCIAL | Resolver contradicciones históricas y mantener este roadmap como única fuente de alcance/estado. |
| B01 | Lexer, parser y AST | PARCIAL | Gramática completa, recuperación robusta, Unicode y corpus adversarial cerrado. |
| B02 | Símbolos, scopes y tipos | PARCIAL | Tipos algebraicos, genéricos, traits, inferencia y reglas de coerción completas. |
| B03 | CFG y análisis de flujo | PARCIAL | Integrar y validar todos los análisis; no confundirlo con ownership. |
| B04 | HIR y módulos | PARCIAL | Módulos ejecutables, imports, interfaces y resolución reproducible. |
| B05 | MIR/SSA y verificador | EXPERIMENTAL | Validación completa, memoria/efectos/ownership y garantías estructurales. |
| B06 | Checker matemático/contratos | EXPERIMENTAL | Aritmética sound, invariantes de bucle, contraejemplos y certificados/kernel de confianza según niveles. |
| B07 | S1 numérica y runtime | EXPERIMENTAL / BLOQUEADO | Compilación/tests, cerrar semántica de todos los dominios anunciados, sintaxis de contratos y ejecución diferencial. |
| B08 | Runtime general y memoria | PARCIAL | Ownership, borrowing, lifetimes, destrucción, colecciones y recursos. |
| B09 | Backend AOT y codegen | NO IMPLEMENTADO | MIR→LIR→objeto ELF→linker→ejecutable; Cranelift temporal y backend Aflyx propio posterior. |
| B10 | CLI/toolchain | PARCIAL | `build`, `run` nativo, `test`, `fmt`, `clean`, target/config y códigos de salida consistentes. |
| B11 | Biblioteca estándar | NO INICIADO como biblioteca de producto | I/O, archivos, procesos, colecciones, texto, errores, tiempo, filesystem y test API estables. |
| B12 | Módulos, paquetes y dependencias | NO INICIADO | Gestor de paquetes, lockfile, resolución, caché y distribución. |
| B13 | Tests, fuzzing y calidad | PARCIAL | Suite completa, property tests, fuzz, diferencial, regresiones y CI verde sobre HEAD final. |
| B14 | Optimizador | NO INICIADO como optimizador de producto | Pases MIR O1/O2/O3/Os/Oz, preservación semántica y benchmarks. |
| B15 | Ownership y seguridad | NO INICIADO como sistema completo | Borrow checker, lifetimes, aliasing, FFI segura y ausencia de data races seguras. |
| B16 | Efectos y errores | PARCIAL | Efectos completos, capacidades, propagación y errores de librería/runtime. |
| B17 | Concurrencia y async | NO INICIADO como runtime completo | Tareas estructuradas, cancelación, canales, sincronización y modelo de memoria. |
| B18 | Matemática/ciencia/IA | EXPERIMENTAL por módulos | Integración fuente, storage/runtime, kernels, AD tensorial y ecosistema. |
| B19 | UI/UX, gráficos y multimedia | ESPECIFICADO / PARCIAL por prototipos | UI-IR, runtime, renderers, accesibilidad y tooling. |
| B20 | IDE, LSP y debugger | NO INICIADO como producto | `aide` TUI, LSP, debugger, profiler y experiencia integrada. |
| B21 | Targets multiplataforma | PARCIAL | Linux y Android ejecutables reales; luego Windows/macOS/iOS/Web según gates. |
| B22 | Auto-hospedaje | NO INICIADO | Compilador Aflyx escrito en Aflyx y bootstrap reproducible. |
| B23 | Ecosistema y madurez | NO INICIADO | Documentación, estabilidad, versionado, seguridad de cadena de suministro y comunidad. |

### 2.1 Frontend, semántica e IR

- Lexer/parser: existen archivos y gramática funcional para un subconjunto del lenguaje; faltan construcciones de la especificación final. Los tokens matemáticos reconocidos no implican que tengan gramática o semántica fuente.
- Símbolos y semántica: resolución léxica, SymbolId, scopes, tipos base, inicialización definida, efectos básicos y diagnósticos; genéricos/traits/structs/enums completos no están cerrados.
- CFG/dataflow: CFG, dominadores, liveness, reaching definitions e inicialización definida existen parcialmente; no prueban ownership ni ausencia de data races.
- HIR: lowering y verificador estructural/semántico existen; resolución y ejecución integral de módulos faltan.
- MIR/SSA: MIR tipada, lowering HIR→MIR, CFG explícito, parámetros de bloque SSA y verificador existen; intérprete MIR se añadió como prototipo, pero su HEAD actual necesita validación.
- CLI: `check`, `vc`, `verify` y `run` tienen alcance parcial/experimental. `run` actual usa intérprete MIR; no es prueba de compilación nativa. No existen todavía `build` y `emit-obj` funcionales como pipeline AOT completo.

### 2.2 Checker y verificación

Existe análisis de intervalos, DBM/cotas de diferencias, congruencias y SAT proposicional; hay generación de VCs y descarga conservadora para casos proposicionales. No equivale a SMT aritmético completo, prueba formal general ni kernel de confianza.

Estados de resultado obligatorios: PROBADO, REFUTADO, DESCONOCIDO y ERROR. Los ciclos sin invariantes, las llamadas opacas y teorías no soportadas permanecen DESCONOCIDO. Ninguna optimización puede usar DESCONOCIDO como prueba.

---

## 3. S1 — fundamentos numéricos, contratos y ejecución

**Estado actual: EXPERIMENTAL / BLOQUEADO. S1 NO ESTÁ CERRADA.**  
**Razón principal:** el runtime/intérprete numérico y sus pruebas están escritos en gran parte, pero no se ha validado el HEAD actual y no existe backend AOT que produzca ejecutables nativos. El generador de máquina no está implementado.

### 3.1 Alcance obligatorio de S1

S1 incluye todo el camino numérico de Aflyx: literal fuente → tipo → contrato → HIR → MIR → runtime → salida observable. No basta con tener tipos declarados o operaciones en Rust aisladas.

| Subbloque | Alcance que debe quedar completo | Estado actual |
|---|---|---|
| S1.01 Catálogo numérico | Una única fuente de verdad de tipos, rangos, promociones, operadores y conversiones consumida por frontend, HIR, MIR, runtime y backend. | PARCIAL |
| S1.02 Enteros fijos | I8/16/32/64/128 y U8/16/32/64/128; límites, signedness, checked/wrapping/saturating/trap, división, shifts, bitwise, conversiones. | EXPERIMENTAL |
| S1.03 BigInt | Precisión arbitraria, parseo radix, operaciones, límites de recursos, conversiones y errores. | EXPERIMENTAL |
| S1.04 Racionales | Numerador/denominador arbitrarios normalizados, operaciones exactas, potencias, comparación, redondeos y conversión. Unificar con el módulo racional legado. | PARCIAL |
| S1.05 Decimal32/64 | Formatos acotados, precisión/exponente, rounding modes, contexto, flags, traps, parseo y conformidad. | EXPERIMENTAL |
| S1.06 IEEE F16/BF16/F32/F64 | Representación exacta, NaN/Inf, signed zero, subnormales, operaciones, conversión, redondeo y flags. | EXPERIMENTAL |
| S1.07 Complejos C64/C128 | Operaciones, funciones elementales, ramas, singularidades, conversiones y casos no finitos. | EXPERIMENTAL |
| S1.08 Intervalos | Extremos abiertos/cerrados, vacío, infinito, decoraciones, outward rounding y contención demostrada. | EXPERIMENTAL |
| S1.09 Cuantizados | QInt4/QInt8/QUInt8, escala, zero-point, saturación, acumulación, requantización y dot product. | EXPERIMENTAL |
| S1.10 Promociones/conversiones | Matriz tipo×tipo completa; exacta/checked/rounded/lossy; NaN/Inf, overflow, subnormales y rechazos explícitos. | PARCIAL |
| S1.11 Contratos | Sintaxis fuente para overflow, división, redondeo, precisión, finitud, rangos, traps y cotas de error; todas las políticas deben afectar realmente al runtime. | PARCIAL |
| S1.12 Operadores | Matriz tipo×operador integrada idénticamente en semantic, HIR, MIR, intérprete y backend. | PARCIAL |
| S1.13 Runtime MIR | Ejecutar funciones, llamadas, CFG/SSA, operaciones y contratos con límites de pasos, profundidad y memoria/bit budget. | EXPERIMENTAL |
| S1.14 Runtime ABI | Helpers y representación estable para cada dominio que no pueda bajar directamente a instrucciones de CPU. | NO INICIADO |
| S1.15 Codegen AOT | MIR verificada→LIR→Cranelift temporal→objeto ELF→linker→ejecutable. | NO IMPLEMENTADO |
| S1.16 Backend propio | Modelo de instrucciones, selección, registros, stack/frame, ABI, relocations y emisión ELF por Aflyx. | NO INICIADO |
| S1.17 Diferencial | Mismo corpus ejecutado por intérprete MIR y ejecutable nativo; resultados/errores/flags idénticos según semántica. | NO INICIADO |
| S1.18 Validación | Unit/property/fuzz/diferencial, CI Linux, cross-check Android y ejecución real Termux/Bionic. | BLOQUEADO |

### 3.2 Definición exacta de terminado S1

S1 solo se declara CERRADA cuando se cumplen todos estos gates:

1. Cada dominio anunciado tiene representación, constructores fuente, operadores permitidos, conversiones, errores y reglas documentadas.
2. La matriz de conversión se prueba para todas las parejas admitidas y rechaza explícitamente las no admitidas.
3. No existe política de NumericContract que se acepte pero se ignore. Las políticas no aplicables producen error.
4. Sintaxis Aflyx permite declarar/seleccionar las políticas obligatorias; no basta con API Rust interna.
5. Decimal32/64 pasa vectores de conformidad de formato y flags.
6. IEEE pasa vectores de redondeo, overflow/underflow, signed zero, NaN/Inf y subnormales.
7. Intervalos demuestran inclusión outward; una cota amplia puede ser sound, pero no se llama precisa ni certificada sin prueba.
8. Cuantizados pasan pruebas de escalas, zero-points, overflow, acumulación, saturación y requantización contra referencia independiente.
9. Checker y contratos conservan soundness; UNKNOWN no elimina checks.
10. El pipeline de fuente a MIR runtime pasa todo el corpus.
11. `aflyx build` produce objeto y ejecutable nativos reales, enlazados con el runtime correcto.
12. El ejecutable nativo coincide con el intérprete MIR en el corpus de equivalencia.
13. Linux x86_64 ejecuta el corpus.
14. Android ARM64/Bionic se compila y ejecuta nativamente en Termux, sin proot/glibc.
15. Formato, Clippy estricto, tests completos, release build, CLI smoke, diff check y CI pasan sobre el SHA final.
16. Benchmarks base y documentación de límites/soporte quedan publicados.

### 3.3 Orden determinista para cerrar S1

- S1-A: corregir errores de compilación/format/clippy sin cambiar semántica.
- S1-B: ejecutar tests existentes y clasificar cada fallo por dominio; no eliminar ni rebajar pruebas para obtener verde.
- S1-C: corregir runtime y regresiones; añadir casos de borde que falten.
- S1-D: cerrar catálogo, operadores, conversiones y contratos desde sintaxis fuente.
- S1-E: integrar y validar intérprete MIR; establecer corpus dorado.
- S1-F: integrar backend AOT temporal Cranelift tras la interfaz de backend Aflyx; producir ELF y runtime ABI.
- S1-G: ejecutar diferencial MIR↔nativo en Linux.
- S1-H: compilar y ejecutar en Android/Termux Bionic real.
- S1-I: completar documentación y pruebas, revisar diff completo y lanzar una sola validación final de CI sobre el SHA final.
- S1-J: registrar resultados, SHA, toolchain, targets y limitaciones residuales. Si queda un gate obligatorio abierto, S1 sigue abierta.

El backend propio de Aflyx (S1.16) se desarrolla como bloque posterior de backend de producción, pero la interfaz, el contrato de LIR y la independencia respecto a Cranelift se fijan en S1. La primera entrega de lenguaje nativo puede usar el proveedor Cranelift temporal; no se debe afirmar que el backend propio está terminado hasta cumplir S1.16.

---

## 4. Bloques de lenguaje necesarios para que Aflyx sea un lenguaje funcional

Estos bloques no son extras: sin ellos Aflyx puede ser un prototipo de compilador, pero no un lenguaje generalista utilizable.

### B01 — Frontend y gramática completa
Subbloques:
- lexer con Unicode, spans, comentarios, escapes, literales y errores recuperables;
- parser con precedencia, asociatividad, recuperación y múltiples diagnósticos;
- AST completo y versionado;
- formatter canónico y parser/formatter idempotentes;
- corpus de sintaxis válida, inválida y adversarial.
Cierre: gramática publicada, sin panic por entrada de usuario, diagnósticos estables y round-trip formatter.

### B02 — Tipos y semántica
Subbloques:
- tipos primitivos y numéricos;
- arrays, slices, strings, bytes y colecciones;
- tuplas, structs, enums/variantes y pattern matching;
- funciones, closures y funciones de orden superior;
- genéricos, traits/interfaces y restricciones;
- inferencia local, conversiones explícitas y aliases;
- módulos, visibilidad y reglas de inicialización.
Cierre: cada construcción tiene semántica, errores estáticos, lowering y tests fuente→runtime.

### B03 — Control de flujo y análisis
Subbloques:
- ramas, loops, break/continue, return;
- pattern matching exhaustivo;
- CFG, dominadores, liveness, reaching definitions;
- inicialización definida, unreachable y retornos;
- propagación de constantes y hechos de flujo.
Cierre: todos los caminos tienen retorno correcto y análisis coherentes con MIR.

### B04 — HIR/MIR y verificación estructural
Subbloques:
- HIR semántica y preservación de procedencia;
- MIR tipada, CFG y SSA;
- memoria, llamadas, errores, efectos y operaciones observables;
- verificador de tipos, dominancia, terminadores, valores y invariantes;
- serialización/debug dump versionado para tests.
Cierre: toda MIR aceptada satisface invariantes; MIR inválida se rechaza antes de ejecutar o codegen.

### B05 — Memoria, ownership y seguridad
Subbloques:
- modelo de valores, copia/move y destrucción;
- ownership y borrowing compartido/mutable;
- lifetimes y análisis de escape;
- colecciones y slices seguros;
- RAII/destructores y recursos;
- atomics y modelo de memoria;
- FFI con contratos de ownership/ABI;
- frontera unsafe explícita, aislada y auditada si se necesita.
Cierre: tests compile-fail de use-after-free, double-free, aliasing mutable y data races; garantías limitadas a código safe.

### B06 — Errores, efectos y capacidades
Subbloques:
- Option/Result y errores algebraicos;
- propagación de errores y conversión;
- panic/trap claramente separado;
- efectos `necesita` y errores `falla`;
- capacidades Fs/Net/Clock/Process/etc.;
- pureza, mutación y efectos de llamadas;
- contratos de intrínsecas y FFI.
Cierre: efectos comprobados en toda llamada; no hay permisos implícitos o errores silenciosos.

### B07 — Runtime general
Subbloques:
- strings/bytes y memoria;
- allocator y recursos;
- colecciones;
- I/O, archivos, stdin/stdout/stderr;
- argumentos de proceso, entorno y exit codes;
- filesystem, tiempo, aleatoriedad y procesos;
- panic/error reporting;
- ABI estable y helpers numéricos.
Cierre: programas de ejemplo reales pueden ejecutarse sin depender de un intérprete experimental.

### B08 — Backend y linker
Subbloques:
- target description, data layout y ABI;
- LIR neutral;
- selección de instrucciones;
- asignación de registros;
- stack frames, prologue/epilogue;
- llamadas, retornos, relocations y object writer;
- runtime linking, sysroot y linker driver;
- debug info y stack traces.
Cierre: compilar, enlazar, ejecutar y depurar binarios reales en targets declarados. Backend Aflyx propio es el objetivo de madurez.

### B09 — Toolchain y CLI
Subbloques:
- `aflyx new`, `check`, `build`, `run`, `test`, `fmt`, `doc`, `clean`;
- perfiles debug/release y flags;
- targets, configuración y toolchain detection;
- caché incremental;
- salida de diagnósticos estructurada;
- códigos de salida y señales correctos.
Cierre: flujos documentados funcionan de principio a fin en proyecto limpio.

### B10 — Biblioteca estándar
Subbloques mínimos:
- core/prelude;
- texto, Unicode y bytes;
- colecciones y algoritmos;
- archivos y streams;
- I/O y procesos;
- errores, resultados y opciones;
- tiempo, reloj y aleatoriedad;
- rutas/filesystem;
- sincronización y tareas;
- test/assert/benchmark.
Cierre: no depender de escribir wrappers ad hoc para tareas comunes.

### B11 — Paquetes y módulos
Subbloques:
- imports locales y públicos;
- resolución de módulos/ciclos;
- paquetes y manifiesto;
- lockfile reproducible;
- versionado semántico;
- registry y fuentes privadas/locales;
- checksum, firma y auditoría de dependencias;
- build graph y caché.
Cierre: crear, importar, versionar y distribuir librerías reproduciblemente.

### B12 — Testing, debugging y tooling
Subbloques:
- unit/integration/golden tests;
- property-based y fuzzing;
- compile-fail tests;
- debugger y stack traces;
- profiler CPU/memoria;
- formatter;
- LSP y editor support;
- docs generator.
Cierre: ciclo profesional de desarrollo y depuración.

---

## 5. Bloques diferenciales y avanzados

Estos bloques hacen a Aflyx más capaz, pero no deben bloquear la primera versión funcional del lenguaje.

### B13 — Checker matemático estilo Rattle
- contratos requiere/garantiza/invariantes;
- refinamientos;
- VCs por caminos;
- aritmética de enteros, bitvectors, rangos, congruencias y floats con teorías explícitas;
- integración SMT opcional;
- contraejemplos;
- certificados y kernel de confianza como etapa superior;
- optimizaciones justificadas por pruebas.
Cierre por niveles: análisis sound básico; luego SMT; luego certificados/kernel. No afirmar prueba formal completa antes del último nivel.

### B14 — Optimizador Aflyx
- O1: CFG, constantes, SCCP, DCE, copy propagation, CSE local;
- O2: GVN, rangos, alias/escape, LICM y eliminación de checks probados;
- O3: inlining, especialización, vectorización y optimizaciones guiadas por perfil;
- Os/Oz: tamaño;
- PGO y caché incremental.
Cierre: pruebas de preservación/diferencial O0 vs optimizado, benchmarks reproducibles y no regresión.

### B15 — Concurrencia y async
- tareas estructuradas y scope;
- async/await y executor;
- cancelación y propagación de fallos;
- canales tipados;
- locks/RWLocks/atomics;
- Send/Sync o propiedades equivalentes;
- modelo de memoria y ausencia de data races en safe.
Cierre: tests deterministas, stress, cancelación, deadlocks documentados y validación de memoria.

### B16 — Matemática, ciencia y unidades
- aritmética exacta, conjuntos, lógica y teoría de números;
- álgebra lineal y tensores;
- cálculo numérico y simbólico;
- probabilidad, estadística y optimización;
- unidades/dimensiones SI y contratos de precisión;
- ODE/PDE, simulación y métodos científicos.
Cierre: integración de sintaxis, tipos, runtime, tests de referencia y documentación; los módulos Rust aislados no cuentan como características fuente.

### B17 — IA/ML
- Tensor<T, Shape, Layout, Device>;
- inferencia de formas estáticas/dinámicas;
- broadcasting, matmul, conv, reductions, attention;
- autodiferenciación forward/reverse y VJP/JVP;
- datasets, loaders, modelos, capas, pérdidas y optimizadores;
- entrenamiento, evaluación, checkpoints y reproducibilidad;
- cuantización y export/import de modelos;
- CPU primero, GPU después;
- adaptadores Python/NumPy/PyTorch sin copiar APIs enteras.
Cierre: entrenamiento e inferencia reales con pruebas de gradiente, precisión, rendimiento y reproducibilidad. Shape inference no equivale a ejecutar tensores.

### B18 — GPU y aceleradores
- interfaz de dispositivos y memoria;
- runtime host/device;
- backend CUDA y kernels;
- después ROCm, Metal, Vulkan/WebGPU según demanda;
- compilación/fat binaries, detección de capacidades y fallback;
- tests de hardware y benchmarks.
Cierre por target independiente; nunca afirmar soporte GPU solo por reconocer el nombre del target.

### B19 — UI/UX y multimedia
- UI-IR y árbol de componentes;
- layout, estilos, temas, estado y eventos;
- accesibilidad y navegación;
- runtime TUI primero;
- renderers desktop/web/mobile;
- 2D/3D, GPU, imágenes, audio, vídeo y animación;
- interoperabilidad y exportación.
Cierre: aplicaciones reales ejecutables con renderers probados y semántica UI documentada.

### B20 — IDE Aflyx
- `aide` TUI nativo Termux;
- proyecto/archivos, terminal, diagnóstico;
- navegación símbolos, formatter y refactors;
- LSP;
- debugger/profiler;
- offline-first y extensiones.
Cierre: editar, compilar, probar y depurar un proyecto sin salir del entorno.

### B21 — Multiplataforma
Orden:
1. Linux x86_64 GNU;
2. Android ARM64/Bionic;
3. Windows 10 x86_64;
4. macOS/Apple Silicon;
5. WebAssembly si la semántica/runtime lo permite;
6. iOS y otras plataformas según toolchain y pruebas.
Windows 7 es experimental hasta prueba real. Cada target necesita ABI, linker, runtime, stdlib y ejecución; cross-compilation aislada no demuestra compatibilidad total.

### B22 — Auto-hospedaje y bootstrap
- subset Aflyx suficiente para escribir frontend/compiler;
- compilador donante Rust compila compilador Aflyx;
- compilador Aflyx compila su propio source;
- bootstrap stage0→stage1→stage2;
- comparación reproducible y auditoría de diferencias.
Cierre: bootstrap repetible, artefactos comparables y proceso documentado.

### B23 — Ecosistema y calidad de producto
- especificación estable y versionado;
- documentación y tutoriales;
- paquetes oficiales;
- política de seguridad y advisories;
- compatibilidad semver;
- benchmarks públicos;
- reproducible builds y supply-chain security;
- comunidad y contribución.
Cierre: releases mantenibles, soporte y migración sin romper usuarios arbitrariamente.

---

## 6. Referencias y qué debe adoptar Aflyx

| Referencia | Fortaleza que se adopta | Lo que Aflyx debe construir además |
|---|---|---|
| Rattle | contratos, VCs, pruebas y optimizaciones justificadas | UX cotidiana, runtime/stdlib/paquetes y targets productivos completos |
| Blood | efectos, errores declarados, ownership/CFG, concurrencia e incrementalidad | especificación estable, ecosistema amplio y validación por target |
| Rust | ownership/borrowing, traits, tipos algebraicos, tooling y seguridad | ergonomía más simple, contratos matemáticos integrados y UI/ciencia de primera clase |
| Python | legibilidad, scripting, ecosistema y productividad | compilación nativa, seguridad estática, tipos/ownership y rendimiento predecible |
| PyTorch | tensores, autograd, modelos, entrenamiento y ecosistema ML | semántica de lenguaje general, runtime y compilación portable, verificación |
| CUDA | modelo explícito de ejecución/dispositivos y kernels especializados | host language general, seguridad, portabilidad y fallback |
| TensorFlow/XLA | IR de grafos, optimización y backends | integración de primera clase en un lenguaje general y semántica clara |
| LLVM/Cranelift | codegen/targets como tecnología de backend | frontend, IR, contratos, optimizador y arquitectura propios de Aflyx |
| Swift/Zig/Go/Haskell/ML | ergonomía, control, concurrencia, pureza, composición y pattern matching | escoger características coherentes, no copiar sintaxis sin semántica |

Aflyx no será “mejor” por acumular más features. Debe demostrar ventajas medibles: seguridad y diagnósticos, corrección de contratos, tiempo de compilación, rendimiento, uso de memoria, tamaño de binarios, portabilidad y experiencia de desarrollo. Comparaciones deben usar benchmarks equivalentes, versiones fijadas y código reproducible.

---

## 7. Qué falta para que Aflyx haga lo que hace cualquier lenguaje

**Bloqueador para ser un lenguaje compilado utilizable:** cerrar B01–B12 en su versión mínima coherente. En particular, el estado actual carece de compilación nativa AOT completa, runtime/stdlib general, ownership, módulos/paquetes utilizables y tests validados de extremo a extremo.

MVP funcional obligatorio:
- sintaxis y tipos suficientes para programas reales;
- funciones, control de flujo, colecciones y errores;
- módulos/imports;
- runtime seguro;
- backend AOT que emita y enlace ejecutables;
- CLI `new/check/build/run/test/fmt`;
- stdlib mínima de I/O/texto/colecciones/archivos;
- tests y CI verdes en Linux;
- Android Bionic como target validado con ejecución nativa;
- ejemplos no triviales (CLI de archivos, servidor simple si hay red, parser de datos y librería reutilizable).

No se necesita esperar a tener IA, GPU, UI 3D, un solver formal completo o auto-hospedaje para lanzar ese MVP. Esos bloques se construyen después sobre una base estable.

---

## 8. Plan de ejecución determinista y dependencias

No iniciar trabajo avanzado si falta el prerequisito directo. Orden obligatorio:

1. **R0 — saneamiento de rama:** compilar, fmt, Clippy y resolver regresiones existentes sin reducir cobertura.
2. **R1 — cerrar S1 runtime:** dominio por dominio, políticas y contratos desde fuente, corpus y diferencial del intérprete.
3. **R2 — AOT inicial:** interfaz backend Aflyx + Cranelift temporal, runtime ABI, ELF, linker y `build/run`.
4. **R3 — equivalencia y targets:** Linux y Android/Termux Bionic ejecutando binarios reales.
5. **R4 — lenguaje núcleo:** completar tipos, memoria/ownership, errores, módulos, colecciones y control de flujo.
6. **R5 — stdlib y paquetes:** API estable, manifiestos, lockfiles, distribución y proyectos reproducibles.
7. **R6 — tooling:** fmt/test/debugger/LSP y compilación incremental.
8. **R7 — checker completo por niveles:** invariantes, solver aritmético y certificados/kernel.
9. **R8 — optimizador:** O1→O2→O3→Os/Oz con preservación y benchmarks.
10. **R9 — concurrencia y async:** modelo de memoria y runtime.
11. **R10 — backend propio:** AArch64, después x86-64; reemplazar proveedor temporal tras paridad.
12. **R11 — ciencia/IA/UI/multimedia:** integrar cada dominio de extremo a extremo, no solo como módulos Rust.
13. **R12 — multiplataforma adicional:** Windows/macOS/Web/iOS por gates independientes.
14. **R13 — auto-hospedaje y release estable:** bootstrap reproducible y proceso de releases.

Cada bloque produce: especificación cerrada, implementación, tests, documentación, estado real, diff revisado y evidencia. Los bloques no se marcan terminados por promesa ni por código que aún no compila.

---

## 9. Política de validación y evidencia

### 9.1 Gates de código

- rustfmt con versión de toolchain fijada;
- Clippy con warnings como errores;
- unit tests, integration tests y compile-fail;
- release build;
- CLI smoke tests;
- tests diferenciales;
- property-based/fuzz en componentes críticos;
- diff whitespace;
- cross-check Android;
- ejecución nativa Android cuando el gate lo requiera.

### 9.2 Gestión de Actions

- No lanzar runs por cambios documentales excluidos del workflow.
- No hacer pushes especulativos para descubrir errores de formato/compilación.
- Agrupar cambios coherentes.
- Ejecutar una validación final sobre el SHA que se pretende declarar validado.
- Si falla, registrar job y causa, corregir y ejecutar la validación necesaria; nunca ocultar fallos.
- Un run verde solo valida el SHA y los jobs que realmente ejecutó.

### 9.3 Evidencia obligatoria por bloque

Registrar en esta misma hoja:
- estado;
- commit SHA;
- targets probados;
- comandos/jobs y resultado;
- cantidad de tests y fallos;
- limitaciones no resueltas;
- fecha de auditoría.

---

## 10. Registro vivo de la rama auditada

**Auditoría de base:** HEAD `f06b0e915d58d227684f8360f7a93995fdc98500`.  
**Correcciones aplicadas durante la actualización:** ubicación de comentario interno de módulo en `numeric_runtime/float.rs`; rutas explícitas a `numeric_runtime::float::FloatFormat` y limpieza de importación redundante en `numeric_runtime/value.rs`.  
**Estado de esas correcciones:** código actualizado en GitHub; no compilado ni validado aún.  
**Estado de CI del HEAD de base:** no se encontró un run asociado al SHA auditado.  
**Historial relevante:** el último gate funcional S1 descrito en la auditoría anterior falló (288 tests pasaron y 11 fallaron, además de 2 pruebas de contratos y 1 semántica; formato/Clippy también fallaron). Correcciones posteriores quedaron sin validar.  
**Backend nativo:** no existe todavía integración Cranelift en Cargo, ni `aflyx build`/ `emit-obj` completos, ni ELF enlazado; por tanto no existe generación de máquina funcional demostrada.  
**Conclusión:** S1 permanece EXPERIMENTAL/BLOQUEADA. No declarar runtime estable, backend nativo, compatibilidad de ejecución Android ni lenguaje completo hasta cerrar sus gates.

---

## 11. Regla de mantenimiento documental

Este archivo reemplaza el uso de `docs/05_ROADMAP_ACCEPTANCE.md` y `IMPLEMENTATION_STATUS.md` como roadmaps independientes. Esos archivos, junto con `docs/00_MASTER_SPEC.md`, `docs/11_NATIVE_CODEGEN.md`, `docs/08_SCIENTIFIC_COMPUTING_AND_AI.md`, `docs/09_REFERENCE_STUDY.md` y los documentos especializados, pasan a ser referencias técnicas subordinadas: pueden explicar semántica o decisiones, pero no mantener estados alternativos ni contradecir el orden/alcance de este roadmap.

Toda actualización futura de estado debe editar primero este documento. Los documentos técnicos pueden ampliar el cómo; no pueden redefinir el qué, el cuándo ni el estado de cierre.
