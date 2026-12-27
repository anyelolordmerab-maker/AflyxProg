# Aflyx v6 — Especificación maestra

> **Decisión de dirección (2026-12-27):** Rattle (Anthropic) y Blood (Anomaly) son referencias estratégicas permanentes y competidores directos de diseño para Aflyx en programación de sistemas, seguridad, verificación y productividad del compilador. No se excluyen: deben analizarse explícitamente junto con Rust, Swift, Go, Zig, LLVM/MLIR, SPARK y CompCert. Aflyx estudiará sus ventajas, arquitectura, semántica, límites, madurez y targets con fuentes primarias actualizadas. Adoptar una idea exige especificar su semántica propia, integrarla en el pipeline y demostrarla con pruebas; nunca atribuir a Aflyx las garantías ni los benchmarks de esos proyectos.

> Gobierno documental: el alcance, el orden de dependencias y los estados reales viven únicamente en [ROADMAP_MASTER.md](ROADMAP_MASTER.md). Esta especificación define semántica y requisitos técnicos; no mantiene un estado paralelo del lenguaje ni del compilador.

**Estado:** documento normativo de dirección del proyecto.
**Versión:** 1.0-draft
**Fuente de verdad:** este documento fija los objetivos acordados; el código y la evidencia CI del SHA exacto determinan qué está realmente implementado.
**Regla fundamental:** especificación ≠ implementación ≠ validación.

Este documento consolida las decisiones de Aflyx v5/v6, las ideas seleccionadas de Rattle y Blood, las decisiones de plataforma acordadas durante el desarrollo y la arquitectura del optimizador/backend. No declara que las características futuras ya existan.

## 1. Visión del producto

Aflyx será un lenguaje de programación generalista, multiparadigma, legible y de alto rendimiento, memory-safe por defecto y con verificación estática de propiedades importantes.

Ámbitos previstos:
- scripting y automatización;
- aplicaciones CLI y TUI;
- UI/UX declarativa y aplicaciones gráficas;
- web, frontend y backend;
- servicios, redes y sistemas;
- datos, bases de datos y procesamiento;
- multimedia;
- IA/ML e IoT, cuando existan runtimes y bibliotecas adecuados.

UI/UX es un dominio de primera clase del lenguaje y de su ecosistema, no una sintaxis improvisada ni un lenguaje separado. Los dominios avanzados se incorporarán por etapas después de estabilizar el núcleo.

Objetivos de calidad:
1. Seguridad por construcción y diagnósticos útiles.
2. Rendimiento competitivo mediante optimizaciones propias y medibles.
3. Semántica explícita y portable entre targets.
4. Buenas herramientas: compilador, formatter, checker, tests, debugger y tooling incremental.
5. Ecosistema y biblioteca estándar coherentes.
6. Capacidad de interoperar con C y otros sistemas.
7. Auto-hospedaje como objetivo de madurez, no requisito inicial.

## 2. Influencias: adoptar principios, no copiar lenguajes

Las referencias son fuentes de ideas, no contratos de compatibilidad ni promesas de clonar sus implementaciones.

| Referencia | Ideas que Aflyx quiere adoptar |
|---|---|
| Rattle / verificación formal | Contratos, obligaciones de prueba, refinamientos, pruebas estáticas y resultados explicables |
| Blood | Efectos tipados, errores declarados, concurrencia estructurada y compilación incremental |
| Rust | Ownership/borrowing, seguridad de memoria, tipos algebraicos y ausencia de data races seguras |
| Swift | Ergonomía, inferencia controlada, enums/resultados y APIs expresivas |
| Zig | Control explícito, compilación predecible, interoperabilidad C y errores visibles |
| Go | Concurrencia estructurada y experiencia sencilla de desarrollo |
| Haskell / ML | Inmutabilidad, funciones puras, pattern matching y composición |
| Python | Legibilidad, productividad y experiencia de scripting |
| C / LLVM toolchains | Interoperabilidad y aprovechamiento de toolchains existentes, sin delegarles la semántica de Aflyx |

No se incorporará una característica solo por estar de moda. Cada característica debe tener semántica definida, interacción con seguridad/efectos, pruebas y justificación de coste.

## 3. Arquitectura del compilador: frontend/IR/backend propios

La arquitectura final de Aflyx es independiente del proveedor de código máquina:

- Compilador anfitrión: inicialmente Rust.
- Frontend, AST, resolución, tipos, checker y diagnósticos: propios de Aflyx.
- IR: HIR/MIR tipadas y propias; LIR propia y neutral respecto al target.
- Optimizador: pases propios sobre MIR, con invariantes y pruebas de preservación.
- Backend final: selección/emisión de instrucciones, asignación de registros, frames, ABI, relocations y objetos nativos implementados en Rust por Aflyx.
- Proveedor temporal: Cranelift AOT puede acelerar el primer ejecutable nativo y servir de referencia diferencial, pero no define la semántica ni cuenta como backend Aflyx propio.
- Linker: LLD/linker del target como herramienta externa; no se reimplementa en el primer hito.
- Runtime: propio y modular; helpers externos solo mediante ABI explícita y versionada.
- C: frontera de interoperabilidad ABI cuando se necesite; no es el backend normativo.

Pipeline definitivo:

```text
Aflyx source → Lexer/Parser/AST → resolución/tipos/efectos/contratos
             → CFG/HIR → MIR tipada + SSA → verificador
             → VCs/análisis → optimizador Aflyx → MIR re-verificada
             → LIR propia → backend Aflyx del target
             → objeto ELF → linker + runtime Aflyx → ejecutable nativo
```

HIR conserva estructura semántica de alto nivel; MIR expresa flujo de control, valores, operaciones y efectos para análisis/verificación; LIR prepara instrucciones del target. El codegen consume LIR/MIR verificada. Ninguna IR se reemplaza por otra.

## 4. Núcleo del lenguaje: objetivos semánticos

### 4.1 Sintaxis y legibilidad

- Sintaxis legible, con palabras clave españolas como base actual del frontend.
- Bloques estructurados y diagnósticos con spans de origen.
- Sintaxis consistente para declaraciones, funciones, módulos, expresiones y control de flujo.
- La sintaxis definitiva se versionará; no se cambiará silenciosamente por conveniencia del parser.
- Formatter oficial y reglas de estilo reproducibles.

La sintaxis actual implementada es una fracción inicial; no debe confundirse con la gramática final.

### 4.2 Tipos

Objetivos:
- enteros con ancho y signo explícitos;
- tipos numéricos decimales con semántica definida;
- Booleano, cadenas y bytes;
- tuplas, arrays, slices y colecciones;
- structs, enums/variantes y pattern matching;
- funciones, tipos función y closures;
- genéricos con restricciones/traits;
- tipos opcionales y tipos de resultado;
- aliases y tipos refinados;
- tipos de referencia y vistas con reglas de vida;
- tipos de tareas/futuros y canales si la concurrencia lo requiere.

El sistema de tipos debe evitar conversiones implícitas peligrosas. Inferencia de tipos donde sea local y predecible; anotaciones explícitas cuando mejoren legibilidad, ABI o verificación.

### 4.3 Memoria y ownership

- Safe Aflyx no expone punteros crudos ni gestión manual de memoria.
- Ownership y borrowing deben impedir use-after-free, double-free y data races en código seguro.
- La semántica de asignación/copia/movimiento debe quedar definida por tipo; no prometer que toda colección se copia físicamente en cada asignación.
- Los punteros crudos y FFI insegura, si se habilitan, quedan confinados a bloques/módulos `unsafe` explícitos, auditables y mínimos.
- Runtime con asignación controlada, destrucción determinista donde aplique y políticas claras para ciclos/recursos.
- No declarar “cero unsafe” como garantía global hasta definir FFI/runtime y auditar sus fronteras.

### 4.4 Funciones, módulos y abstracciones

Objetivos:
- funciones con parámetros y retorno tipados;
- módulos e imports con resolución reproducible;
- visibilidad y encapsulación;
- structs, enums, traits/interfaces y genéricos;
- métodos y extensiones según decisión de diseño;
- closures y funciones de orden superior;
- documentación integrada y tests de módulo;
- ABI estable/versionada para interoperabilidad.

### 4.5 Errores y control de flujo

- Errores recuperables expresados en tipos de resultado, no excepciones ocultas como mecanismo universal.
- Propagación concisa de errores, con tipos declarados.
- Panics/traps reservados para errores irrecuperables o invariantes internas.
- `si/sino si/sino`, bucles, `romper`, `continuar` y retorno están en la base actual.
- `para`, iteradores, pattern matching y control asíncrono se incorporarán con semántica formal.
- Cada operación peligrosa (índice, división, conversión, asignación) debe tener comportamiento definido.

### 4.6 Efectos tipados — influencia Blood

Las firmas podrán declarar:
- `necesita`: capacidades/servicios requeridos (por ejemplo Fs, Net, Clock, Process);
- `falla`: errores que una función puede devolver;
- pureza/efectos observables;
- mutación y acceso a estado cuando sea relevante.

El checker comprobará que las llamadas no excedan los efectos permitidos por el contexto. Efectos desconocidos se tratarán conservadoramente como impuros. El modelo de capacidades debe evitar permisos globales implícitos.

### 4.7 Concurrencia estructurada — influencia Blood/Go

Objetivo: tareas ligadas a un ámbito padre; el padre no puede abandonar el ámbito dejando tareas hijas huérfanas. Cancelación, propagación de errores, join y ownership deben estar definidos.

Canales, locks, atomics y paralelismo se diseñarán sobre un modelo de memoria formal. El primer runtime C podrá usar primitivas portables disponibles en el target; pthreads no se asumirá universalmente sin una capa de plataforma.

## 5. Aflyx Checker — comprobador central estilo Rattle

El checker es una pieza central del lenguaje, no una opción cosmética. Debe informar qué se demostró, qué se refutó y qué quedó sin demostrar.

### 5.1 Contratos

**Requisito de lenguaje:** toda función definida por el usuario debe declarar explícitamente `requiere` y `garantiza`. Si no tiene una precondición o postcondición adicional, debe expresarlo con `verdadero`; no se omiten silenciosamente. Las funciones externas/intrínsecas deben aportar contratos en sus declaraciones o manifiestos confiables. Esta regla se aplicará cuando el parser y el checker de contratos estén implementados; el frontend actual todavía no la aplica.

Sintaxis objetivo orientativa:

```aflyx
funcion dividir(a: Entero64, b: Entero64) -> Resultado<Entero64, ErrorDivision>
    requiere b != 0
    garantiza resultado * b == a
    necesita Ninguno
    falla ErrorDivision
    retornar a / b
```

La sintaxis final depende de la semántica de tipos y errores. El ejemplo ilustra intención, no una promesa de que el programa sea demostrable con aritmética de máquina sin condiciones adicionales (overflow incluido).

- `requiere`: precondición.
- `garantiza`: postcondición, con resultado y parámetros disponibles en el contexto definido.
- `invariante`: propiedad que debe mantenerse en cada iteración.
- refinamiento: predicado que restringe valores de un tipo base.
- llamadas: deben satisfacer precondiciones a partir de hechos demostrados o comprobaciones explícitas.

### 5.2 Resultados de prueba

Cada obligación debe terminar en uno de estos estados:
- **PROBADO:** el motor dispone de una demostración válida bajo la semántica declarada.
- **REFUTADO:** se encontró un contraejemplo concreto válido.
- **DESCONOCIDO:** no se pudo demostrar ni refutar.
- **ERROR:** el programa está mal formado o viola una regla estática.

No confundir DESCONOCIDO con correcto. El diagnóstico debe indicar qué propiedad falta, ubicación y, si existe, contraejemplo o ruta.

### 5.3 Motores

Evolución prevista:
1. análisis de flujo y constantes;
2. dominio de intervalos y rangos;
3. propagación de restricciones y refinamientos;
4. generación de verification conditions;
5. solver SMT opcional/integrable (por ejemplo Z3), aislado tras una interfaz;
6. pruebas asistidas más expresivas cuando el coste y el ecosistema lo permitan.

No se exigirá AnTT ni un solver externo para compilar el núcleo. El checker básico debe ser útil sin red ni servicios cloud.

Si una propiedad no se demuestra estáticamente, Aflyx podrá conservar una comprobación runtime cuando sea segura y semánticamente equivalente. Solo se elimina una comprobación cuando existe prueba suficiente. Un resultado desconocido jamás autoriza eliminarla.

### 5.4 Tipos refinados

Ejemplo objetivo:

```aflyx
tipo Edad = Entero32 donde valor >= 0 y valor <= 150
```

El constructor, parseo, FFI y mutaciones deben preservar el refinamiento. No basta con comprobarlo en un único punto y asumirlo para siempre.

## 6. Seguridad y garantías

- Safe-by-default como requisito de diseño.
- Sin data races en código seguro.
- Límites de arrays/slices y conversiones comprobables.
- Overflow explícito: checked, wrapping o saturating según operación/tipo; nunca depender del comportamiento indefinido de C.
- División por cero y casos extremos definidos.
- FFI con contratos, ownership y validación de fronteras.
- Efectos/capacidades explícitos para I/O y recursos.
- Diagnósticos accionables, no solo “tipo incorrecto”.
- El checker separa errores del programa de propiedades no demostradas.
- El codegen Aflyx no puede introducir comportamiento distinto de la semántica del lenguaje ni depender de UB del host.
- No se afirma verificación formal completa del compilador ni del runtime sin pruebas específicas.

## 7. Optimizador propio de Aflyx

Aflyx debe tener optimizaciones propias sobre MIR. No delegará toda la inteligencia al proveedor de codegen; Cranelift/LLVM son puentes o referencias, no el diseño semántico.

### 7.1 Requisitos de la IR

MIR debe ser tipada y explícita:
- CFG con bloques, terminadores y aristas;
- valores SSA o modelo equivalente con parámetros de bloque;
- tipos con ancho, signo y reglas de overflow;
- operaciones de memoria/alias y efectos;
- llamadas con efectos declarados;
- operaciones de error/trap visibles;
- spans y procedencia de fuente;
- invariantes verificables por pase.

### 7.2 Pases por madurez

**Base (O1):**
- simplificación de CFG y bloques inalcanzables;
- propagación de constantes;
- SCCP;
- DCE consciente de efectos;
- copy propagation;
- simplificación algebraica solo con semántica válida;
- CSE local;
- simplificación de ramas.

**Global (O2):**
- GVN;
- liveness y reaching definitions;
- análisis de rangos/intervalos;
- dominadores, postdominadores y loops;
- análisis de efectos y pureza;
- alias/escape analysis;
- eliminación de comprobaciones demostrablemente redundantes.

**Rendimiento (O3):**
- LICM;
- induction-variable simplification y strength reduction;
- inlining guiado por coste;
- devirtualización/especialización segura;
- scalar replacement y stack-slot coloring;
- vectorización cuando alias y dependencias estén probados;
- tail calls cuando ABI y semántica lo permitan.

**Tamaño y perfil:**
- `-Os`/`-Oz`;
- PGO opcional y reproducible;
- layout guiado por perfiles;
- caché incremental por hashes de unidades, dependencias, flags y versión del compilador.

### 7.3 Reglas de preservación

- DCE no elimina I/O, mutaciones, sincronización, errores ni liberaciones observables.
- No reordenar efectos ni operaciones que puedan fallar sin prueba.
- LICM no mueve traps fuera de caminos que no los ejecutaban.
- Bounds-check elimination requiere demostrar el rango en todos los caminos.
- Vectorización exige ausencia demostrada de dependencias conflictivas o guardas con fallback equivalente.
- El overflow nunca se trata como UB de C.
- Cada pase valida precondiciones/postcondiciones de MIR.
- Optimización conservadora cuando el análisis sea desconocido.

### 7.4 Herramientas del optimizador

Objetivos CLI:
- `-O0`, `-O1`, `-O2`, `-O3`, `-Os`, `-Oz`;
- `--emit-mir`, `--verify-mir`;
- `--explain-opt` para explicar qué cambió y por qué;
- `--opt-stats` para conteos y tiempos por pase.

Una optimización solo se considera implementada con pruebas de preservación semántica, tests negativos, pruebas diferenciales y benchmarks reproducibles. No anunciar mejoras de velocidad sin mediciones.

## 8. Backend nativo Aflyx y runtime

El backend final es propio de Aflyx, implementado en Rust y alimentado por MIR verificada mediante LIR propia. No genera directamente desde AST y no sustituye HIR/MIR. Debe implementar selección de instrucciones, asignación de registros, stack frames, ABI, relocations y emisión de objetos ELF. El linker del target/LLD se usa como herramienta externa.

Cranelift puede actuar como proveedor AOT temporal y referencia diferencial, detrás de una interfaz Aflyx estable. No será la semántica ni el backend final. El código C solo se permite como frontera ABI explícita de interoperabilidad o helpers externos, nunca como backend normativo.

El runtime debe ser modular, seguro por defecto y preservar NumericContract. Los helpers numéricos usan ABI versionada, handles opacos o layouts repr(C) documentados; no exponen layouts internos de Rust ni permiten unwinding a través de FFI.

## 9. Compilación incremental y experiencia de desarrollo

- Caché incremental por hash de definiciones, dependencias, opciones y versión del compilador.
- Invalidación precisa y reproducible.
- Diagnósticos con códigos estables, spans, sugerencias y notas.
- Formatter oficial.
- Tests unitarios, de integración, golden, fuzz y property-based.
- LSP, debugger y test runner después de estabilizar el protocolo de diagnósticos/IR.
- CLI clara: `check`, `build`, `run`, `fmt`, `test`, `explain` (comandos finales sujetos a versionado).
- Documentación de lenguaje y biblioteca estándar.

## 10. UI/UX de primera clase

La UI declarativa será parte de Aflyx:
- árbol de componentes y layout;
- estado reactivo con reglas de actualización definidas;
- estilos y temas;
- eventos y acciones;
- accesibilidad;
- navegación;
- async y cancelación;
- renderers desacoplados por plataforma.

El UI-IR y renderers no deben contaminar la semántica del núcleo. El runtime UI se diseñará después del core y tendrá targets terminal/TUI y gráficos/web según la fase.

## 11. Plataformas y entorno de trabajo

### 11.1 Entorno de desarrollo

GitHub es el entorno de trabajo, revisión, historial y fuente de verdad del código. GitHub Actions ejecuta las validaciones automatizadas. No se requiere ejecutar Actions dentro del teléfono.

### 11.2 Targets iniciales

- Linux x86_64 GNU: runner de CI y plataforma inicial de pruebas.
- Android ARM64 / Bionic: compatibilidad obligatoria que se preserva.
- Rust target: `aarch64-linux-android`.
- Android ABI: `arm64-v8a`.
- Runtime C: Bionic.
- No asumir glibc, proot, rutas GNU/Linux ni APIs desktop-only.
- No declarar una comprobación cruzada como ejecución nativa Termux.

El código debe seguir siendo compatible con Android/Bionic, pero la validación del dispositivo no es bloqueo para avanzar en el desarrollo normal. El job Android de GitHub valida el target de compilación que esté configurado; no debe sobreinterpretarse como prueba de runtime nativo si no ejecuta un binario Android real.

Windows 10 puede ser un target secundario posterior. Windows 7 permanece experimental y no se promete hasta validar toolchain/runtime/binarios reales.

### 11.3 Política CI

Antes de push/PR:
1. leer workflow y comandos reales;
2. inspeccionar todos los archivos modificados y sus dependencias;
3. ejecutar/verificar formato exacto con la versión de Rust fijada;
4. compilar y probar offline cuando esa sea la política CI;
5. revisar warnings/clippy si está configurado;
6. revisar `git diff --check`;
7. revisar tests afectados y casos negativos;
8. comprobar el target Android configurado;
9. comprobar que los checks cubren el SHA exacto del PR.

No se puede garantizar de antemano un run verde: solo se puede reducir el riesgo y esperar el resultado real del head exacto. No hacer push especulativo para descubrir errores de formato o compilación. Agrupar cambios coherentes.

CI actual en la base revisada:
- Linux: `cargo fmt --all -- --check`, `cargo test --locked --offline`, `cargo build --release --locked --offline`, smoke CLI y `git diff --check`.
- Android: `cargo check --target aarch64-linux-android --locked --offline`.
- Los paths `docs/**` y `README.md` están en `paths-ignore` del workflow actual; los cambios exclusivamente documentales no deberían disparar CI. Confirmar esta política antes de depender de ella.

## 12. Calidad, pruebas y rendimiento

Cada característica requiere:
- semántica documentada;
- tests de unidad y de integración;
- diagnósticos positivos y negativos;
- regresiones para casos extremos;
- tests diferenciales cuando exista otra ruta de ejecución;
- fuzz/property tests en parsers, checker y runtime según madurez;
- benchmarks con dataset, hardware, flags y commit registrados;
- documentación actualizada;
- CI verde en el commit exacto cuando cambie código cubierto por CI.

Benchmarks compararán builds equivalentes y medirán tiempo, memoria, tamaño binario y, cuando aplique, compilación incremental. No seleccionar casos que favorezcan artificialmente a Aflyx.

## 13. Roadmap maestro

El orden determinista, los alcances por bloque/subbloque y los criterios de aceptación están centralizados en [ROADMAP_MASTER.md](ROADMAP_MASTER.md). Esta especificación no mantiene una lista alternativa de fases ni estados.

## 14. Estado actual verificado del repositorio (snapshot revisado)

La rama `main` revisada contiene:
- lexer con spans UTF-8 y diagnósticos recuperables;
- parser de expresiones y programas;
- funciones, declaraciones `let/var`, asignaciones, retornos y control `si/sino si/sino`, `mientras`, `romper`, `continuar`;
- análisis semántico básico y tipos Entero8/16/32/64/128, Natural, Cadena/Texto y Booleano;
- CFG con sucesores/predecesores, alcanzabilidad, dominadores y validación estructural;
- módulo `dataflow` con liveness, reaching definitions y análisis de inicialización según limitaciones del AST.

Límites expresamente pendientes en el snapshot:
- declaración sin inicializador y diagnóstico completo de uso antes de inicialización;
- identidad de símbolo para shadowing en dataflow y scopes arbitrarios;
- HIR/MIR;
- checker de contratos y refinamientos;
- ownership/borrowing;
- módulos/imports completos;
- structs/enums/traits/generics;
- backend nativo Aflyx general y runtime: hay selector/encoder leaf y ELF64 ET_REL experimental en B09, pero ABI general, relocations, linker, ejecutables y ejecución real siguen pendientes;
- optimizador;
- UI runtime/IDE;
- compilación incremental y self-hosting.

Este apartado es una instantánea histórica del branch base; el estado actual y sus evidencias se mantienen exclusivamente en `docs/ROADMAP_MASTER.md`.

## 15. Criterios para declarar algo terminado

Una feature solo pasa a “implementada” si:
1. está implementada en código;
2. tiene tests que cubren éxito, error y límites;
3. tiene semántica y diagnósticos documentados;
4. no contradice esta especificación;
5. pasa formato, build y tests pertinentes;
6. pasa las comprobaciones de plataforma afectadas;
7. la CI del SHA exacto está verde;
8. se actualiza el estado de implementación con commit/run y límites conocidos.

Una feature no es “terminada” por existir una estructura de datos, un prototipo, una propuesta, una documentación o un run de un commit anterior.

## 16. Decisiones que requieren ADR antes de fijarse

No inventar respuestas silenciosamente. Crear Architecture Decision Record con alternativas, consecuencias y pruebas para:
- semántica final de overflow por tipo/operación;
- representación de decimales y precisión;
- ownership, préstamos, lifetimes y ciclos;
- ABI y estándar C mínimo;
- modelo de errores y sintaxis definitiva de contratos;
- SMT solver y política de confianza;
- modelo de concurrencia/memoria;
- sintaxis final de módulos/generics/traits;
- UI-IR y targets de renderizado;
- política de package manager y dependencias.

---

**Resumen vinculante:** Aflyx será un lenguaje generalista, seguro por defecto, verificable, con efectos tipados y concurrencia estructurada; su compilador inicial estará escrito en Rust, el backend final generará código máquina desde LIR propia, su MIR será independiente del backend y contará con optimizaciones propias. Cranelift solo podrá ser puente temporal; C queda restringido a interoperabilidad ABI explícita. GitHub es el entorno de desarrollo y fuente de verdad; Android ARM64/Bionic es una compatibilidad que debemos preservar, no un requisito para ejecutar el flujo de trabajo. Ninguna capacidad se anunciará como implementada sin código, pruebas y CI del commit exacto.


## 17. Plataforma matemática y científica — requisito normativo

Aflyx debe evolucionar hacia una plataforma general para expresar, analizar y ejecutar matemáticas, física, ingeniería, estadística y computación científica. Este objetivo amplía el lenguaje y su biblioteca; **no obliga a introducir todos los algoritmos, solvers o runtimes en el núcleo ni en cada ejecutable**. La cobertura se implementará por capas y fases, con semántica y coste explícitos.

### 17.1 Separación obligatoria por capas

1. **Núcleo semántico:** tipos numéricos fundamentales, operadores con semántica definida, conversiones explícitas, genéricos/traits, efectos, contratos y mecanismos de representación de restricciones. No dependerá de bibliotecas científicas externas.
2. **Biblioteca matemática estándar:** operaciones comunes y portables; módulos independientes para números exactos, complejos, funciones elementales, colecciones matemáticas, unidades y álgebra lineal básica.
3. **Bibliotecas científicas especializadas:** análisis simbólico, cálculo avanzado, probabilidad/inferencia, optimización, física, geometría, señales, simulación, tensores, IA y solucionadores. Serán seleccionables y componibles.
4. **Runtime y backends:** implementaciones CPU, SIMD, paralelas y aceleradores por separado. CUDA, ROCm, Metal, Vulkan y WebGPU son proveedores opcionales, nunca dependencias universales del lenguaje.

El compilador debe poder comprobar y compilar programas que no importen módulos científicos sin cargar sus runtimes ni enlazar sus dependencias. El linker debe incluir únicamente módulos alcanzables y dependencias requeridas, salvo opciones explícitas del usuario. La compilación incremental debe cachear por módulo, versión, target y opciones relevantes.

### 17.2 Dominios matemáticos objetivo

La cobertura se desarrollará progresivamente, sin prometer decidibilidad universal:

- **Fundamentos y discreta:** aritmética, lógica, conjuntos, relaciones, funciones, combinatoria, recurrencias, grafos, árboles, algoritmos, teoría de números, congruencias, álgebra booleana e información.
- **Álgebra:** elemental, polinómica, abstracta (grupos, anillos, cuerpos, espacios vectoriales y módulos), lineal y multilineal; matrices, determinantes, rango, espacios nulos, factorizaciones LU/QR/Cholesky/SVD, autovalores, tensores y productos tensoriales.
- **Geometría:** euclidiana, analítica, computacional, diferencial, discreta y topología computacional; coordenadas, transformaciones, mallas y geometría de sólidos.
- **Análisis y cálculo:** límites, continuidad, sucesiones, series, cálculo diferencial e integral de una y varias variables, cálculo vectorial, análisis real y complejo, ecuaciones diferenciales ordinarias/parciales, Fourier/Laplace y análisis funcional por bibliotecas.
- **Numérico y optimización:** estabilidad, condicionamiento, error y redondeo, métodos iterativos/adaptativos, intervalos certificados, optimización convexa/no convexa, lineal/cuadrática/combinatoria, métodos de gradiente, Newton y proximales.
- **Probabilidad y estadística:** variables y procesos aleatorios, distribuciones, muestreo, inferencia, estimación, contrastes, regresión, diseño experimental, Monte Carlo e información.
- **Lógica y verificación:** proposicional, primer orden y teorías especializadas (aritmética, bit-vectors, arrays, reales, conjuntos y tipos algebraicos); SAT/SMT, invariantes, terminación y certificados verificados por un kernel pequeño cuando exista soporte.

### 17.3 Tipos numéricos y precisión

La especificación debe distinguir, sin promociones silenciosas:

- enteros fijos con signo/sin signo, big integers y bit-vectors;
- racionales exactos y decimales fijos/arbitrarios con contexto de precisión y redondeo;
- IEEE-754 binarios (incluidos NaN, infinitos, signed zero, subnormales y modos de redondeo definidos);
- complejos, intervalos, duales, simbólicos y tipos cuantizados;
- magnitudes físicas y cantidades con unidades;
- tipos de almacenamiento, acumulación y resultado cuando sean diferentes.

Cada conversión debe declarar si es exacta, checked, redondeada o potencialmente pérdida. La semántica de overflow, división, excepciones flotantes, NaN y comparación debe estar definida por tipo/operación. El compilador no puede aplicar identidades algebraicas que no sean válidas bajo el modelo numérico elegido.

### 17.4 Física y magnitudes dimensionales

Las magnitudes físicas tendrán dimensión, unidad, escala y, cuando corresponda, origen afín. Se comprobarán dimensionalmente operaciones, funciones y contratos. Deben distinguirse temperatura absoluta e intervalo térmico; conversiones Celsius/Fahrenheit no son conversiones lineales ordinarias. Se cubrirán por bibliotecas mecánica, fluidos, termodinámica, electromagnetismo, ondas/óptica, relatividad, cuántica, química computacional, control y simulación multiphysics.

Los nombres de disciplinas no equivalen a modelos físicos implementados. Cada modelo debe declarar supuestos, sistema de unidades, dominio de validez, tolerancias, solver y error estimado.

### 17.5 Tensores, autodiferenciación e IA

Los tipos tensoriales deberán modelar rango, dimensiones estáticas/simbólicas/dinámicas, dtype, layout/strides, dispositivo, mutabilidad, aliasing, ownership y efectos. Las dimensiones dinámicas generan restricciones verificables o comprobaciones runtime; nunca se interpretan como cero ni se omiten.

La diferenciación automática debe distinguir forward/reverse, JVP/VJP, reglas de gradiente, puntos no diferenciables, subgradientes, acumulación y checkpointing. Los sistemas de entrenamiento requerirán además datasets, batching, pérdidas, optimizadores, métricas, reproducibilidad, checkpoints y evaluación. Una primitiva escalar no se presentará como entrenamiento de redes.

### 17.6 Contratos matemáticos y científicos

Además de `requiere`, `garantiza` e `invariante`, los contratos y manifiestos de bibliotecas científicas deben poder expresar, cuando aplique:

- **dominio y precondiciones numéricas:** rangos, no-cero, positividad, finitud, invertibilidad, simetría y condiciones de convergencia;
- **dimensiones y unidades:** compatibilidad dimensional, formas tensoriales, ejes, restricciones estáticas y dinámicas;
- **precisión y error:** dtype, precisión de acumulación, tolerancia absoluta/relativa, cota de error y condición de determinismo;
- **propiedades algebraicas:** orden, asociatividad solo cuando sea válida, simetría, positividad definida/semidefinida, ortogonalidad y conservación;
- **diferenciabilidad:** variables diferenciables, regla JVP/VJP disponible, dominio y comportamiento en puntos no diferenciables;
- **efectos y recursos:** asignación, mutación, dispositivo, sincronización, aleatoriedad/semilla, I/O y posibles fallos;
- **resultado científico:** unidades/formas de salida, invariantes preservados, estimación de error y supuestos del modelo.

Los contratos serán verificables solo en las teorías soportadas. Si una propiedad no se demuestra, el resultado será DESCONOCIDO y se conservarán las comprobaciones necesarias. Un solver numérico que converge dentro de una tolerancia no constituye por sí solo una prueba matemática exacta. Los certificados y cotas solo se anunciarán cuando un verificador independiente los valide.

### 17.7 Presupuesto de coste y portabilidad

La profundidad científica no puede convertir el núcleo ni los programas ordinarios en artefactos pesados por defecto. Se exigirán:
- imports y módulos explícitos, dependencias opcionales y linking por uso;
- separación entre compilación del checker y ejecución de bibliotecas;
- límites configurables de tiempo/memoria para análisis simbólico y solvers;
- perfiles de compilación mínima, estándar y científica;
- mediciones de tiempo de compilación, memoria pico, tamaño de binario y dependencias transitivas;
- fallback CPU correcto cuando un acelerador no exista, sin cambiar silenciosamente la semántica;
- soporte nativo Android ARM64/Bionic como target obligatorio, sin proot/glibc sustitutos.

### 17.8 Regla de aceptación

Una capacidad científica solo se considera implementada cuando posee especificación matemática, tipos y diagnósticos, integración fuente→HIR/MIR→runtime/backend (cuando aplique), pruebas positivas/negativas/de borde, pruebas diferenciales o de propiedades, análisis de estabilidad/error, benchmark reproducible y validación de los targets declarados. Los metadatos, tokens, nombres de API y shape inference aislado no bastan.


## Rendimiento y optimización sin pérdida semántica

Aflyx debe ser muy rápido al compilar y al ejecutar, con presupuestos y benchmarks separados. El rendimiento no autoriza a eliminar contratos, efectos, seguridad, precisión numérica, verificabilidad ni capacidades científicas.

- El frontend evita recorridos redundantes y reutiliza resultados tipados dentro de una sesión.
- El análisis del source es O(n) o cercano a O(n) por defecto.
- La compilación incremental usa hashes de contenido y dependencias con invalidación transitiva.
- El paralelismo solo se aplica a unidades independientes y mantiene diagnósticos deterministas.
- El optimizador opera sobre MIR y vuelve a verificar invariantes; O0 es referencia semántica.
- Solo una prueba PROVEN permite eliminar comprobaciones contractuales; UNKNOWN no equivale a verdadero.
- Los fast paths conservan overflow, redondeo, precisión, traps, flags, unidades y cotas de error.
- Cada optimización tiene pruebas diferenciales, benchmarks reproducibles y fallback correcto por target.
- El compilador registra tiempos y memoria por etapa; el código generado se evalúa por target, tamaño, latencia y throughput.
- No se prometen cifras hasta publicar baseline, hardware, corpus, flags, repeticiones y distribución.
