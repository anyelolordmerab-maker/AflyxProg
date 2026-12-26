# Aflyx — Arquitectura de la plataforma matemática y científica

**Estado:** objetivo normativo de arquitectura y roadmap. No declara las capacidades futuras como implementadas.
**Relación:** complementa `00_MASTER_SPEC.md`, `07_MATHEMATICS_AND_FORMAL_VERIFICATION.md` y `08_SCIENTIFIC_COMPUTING_AND_AI.md`.

## 1. Objetivo

Aflyx debe permitir desde aritmética exacta y algoritmos discretos hasta análisis, física, simulación, estadística e IA. La meta no es reimplementar cada disciplina dentro del compilador, sino ofrecer una semántica común, tipos que expresen propiedades relevantes, contratos verificables y bibliotecas especializadas interoperables.

No existe una implementación que cubra literalmente toda la matemática ni un solver que decida toda verdad matemática. La cobertura crecerá por dominios y con límites declarados.

## 2. Arquitectura por capas

| Capa | Responsabilidad | Regla de peso |
|---|---|---|
| Núcleo | Tipos, operadores, conversiones, genéricos, efectos y contratos | Pequeño; sin dependencia científica externa |
| Biblioteca matemática estándar | Números, funciones elementales, complejos, unidades y álgebra lineal común | Modular; solo enlazar lo usado |
| Bibliotecas científicas | CAS, análisis, estadística, física, geometría, optimización, tensores e IA | Opcionales y separables |
| Runtime/backend | CPU, SIMD, paralelismo y GPU | Proveedor seleccionable por target |

El compilador conoce la semántica de los tipos y operaciones que forman parte del lenguaje, pero no necesita ejecutar un CAS ni cargar un runtime tensorial para compilar un programa CLI sencillo. Los solvers y análisis con coste elevado tendrán presupuestos configurables. El linker incluirá solo dependencias alcanzables, salvo inclusión explícita.

Perfiles previstos (a definir con métricas, no nombres vacíos):
- **mínimo:** núcleo y runtime mínimo;
- **estándar:** biblioteca común;
- **científico:** módulos numéricos/científicos seleccionados;
- **acelerado:** perfil científico más backend de hardware disponible.

Los perfiles no pueden cambiar el resultado semántico de un programa; solo disponibilidad y rendimiento.

S1 cubre el catálogo numérico, contratos, constructores fuente, lowering HIR/MIR y ejecución verificable de los dominios admitidos. La implementación integrada incluye el intérprete MIR acotado y `aflyx run`, límites de pasos/profundidad/presupuesto de bits, flags IEEE-754 y decimales, intervalos con extremos abiertos/cerrados y cuantizados con acumulación/requantización. S1 quedó CERRADA e integrada mediante PR #11 en merge `970697ebeb88bdfa9623f194c593f28a6afbc483`; CI #880 validó el HEAD de PR #11 y CI #881 validó el merge en `main` (680 tests). Este documento conserva los requisitos matemáticos; el trabajo posterior de B09 no está validado por esos runs. Kernels científicos/GPU y backend nativo de producción siguen fuera del alcance de S1.

## 3. Mapa de cobertura

### 3.1 Matemática discreta y fundamentos
Aritmética, teoría de números, divisibilidad, congruencias, combinatoria, recurrencias, lógica, conjuntos, relaciones, funciones, grafos, árboles, álgebra booleana, teoría de la información, complejidad y algoritmos.

### 3.2 Álgebra
Álgebra elemental y polinómica; grupos, anillos, cuerpos, espacios vectoriales y módulos; álgebra lineal y multilineal; matrices, determinantes, rango, espacios nulos, LU, QR, Cholesky, SVD, autovalores, tensores, productos tensoriales y formas bilineales.

### 3.3 Geometría y topología computacional
Geometría euclidiana, analítica, computacional, diferencial y discreta; coordenadas, transformaciones, intersecciones, mallas, geometría de sólidos y topología computacional.

### 3.4 Análisis y cálculo
Límites, continuidad, sucesiones y series; cálculo diferencial e integral en una y varias variables; cálculo vectorial; análisis real y complejo; ecuaciones diferenciales ordinarias y parciales; Fourier, Laplace, análisis espectral y funcional mediante bibliotecas especializadas.

### 3.5 Numérico y optimización
Métodos directos/iterativos, estabilidad, condicionamiento, propagación de error, redondeo, intervalos, cotas certificadas, integración adaptativa; optimización convexa/no convexa, lineal, cuadrática, variacional y combinatoria.

### 3.6 Probabilidad y estadística
Distribuciones, variables aleatorias, procesos estocásticos, muestreo, Monte Carlo, estimación, inferencia, contrastes, regresión, intervalos, diseño experimental y teoría de la información.

### 3.7 Física, ingeniería y ciencias
Mecánica clásica, cinemática, dinámica, fluidos, termodinámica, transferencia de calor, electromagnetismo, circuitos, ondas, óptica, acústica, relatividad, mecánica cuántica, física estadística, química computacional, señales, control, robótica y simulación multiphysics. Cada modelo debe documentar hipótesis, unidades, dominio de validez, solver y error.

### 3.8 IA y computación científica
Vectores/tensores, autodiferenciación, álgebra lineal de alto rendimiento, datasets, batching, modelos, pérdidas, optimizadores, entrenamiento, validación, checkpoints, cuantización, inferencia y ejecución acelerada.

## 4. Modelo numérico

Aflyx debe distinguir enteros fijos y arbitrarios, racionales exactos, decimales con precisión configurable, IEEE-754, complejos, intervalos, duales, simbólicos y cuantizados. Las reglas deben definir overflow, redondeo, NaN, infinitos, signed zero, subnormales, conversiones y acumulación.

No se permite:
- promoción que pierda precisión silenciosamente;
- tratar overflow como comportamiento indefinido de C;
- aplicar identidades algebraicas incompatibles con IEEE-754 o con el modo exacto;
- confundir aproximación numérica con igualdad exacta;
- presentar una estimación como cota certificada.

La precisión de almacenamiento, acumulación y salida puede diferir, pero debe ser visible en tipos/API/contratos.

## 5. Contratos científicos

Las funciones científicas deben expresar lo que aplique en sus contratos:

| Dimensión contractual | Ejemplos |
|---|---|
| Dominio | finito, no nulo, positivo, intervalo permitido, invertibilidad |
| Forma | rango, ejes, dimensiones estáticas/dinámicas y restricciones |
| Unidades | dimensiones compatibles, unidad de salida y conversiones |
| Error | tolerancia absoluta/relativa, cota, condicionamiento y convergencia |
| Álgebra | simetría, ortogonalidad, positividad, conservación |
| Diferenciación | variable, dominio, JVP/VJP y puntos no diferenciables |
| Efectos | asignación, mutación, dispositivo, sincronización, aleatoriedad e I/O |
| Modelo | hipótesis físicas, condiciones iniciales/frontera y dominio de validez |

Los contratos de forma/unidad deben poder participar en el checker y producir diagnósticos precisos. Las obligaciones no soportadas quedan UNKNOWN; no se convierten en éxito. Las comprobaciones runtime se mantienen cuando no haya prueba estática suficiente.

## 6. Unidades y magnitudes físicas

Una cantidad debe conservar magnitud y dimensión. Producto/cociente componen exponentes dimensionales; suma/resta exige dimensiones compatibles. Las unidades afines requieren escala y origen: temperatura absoluta y diferencia de temperatura son conceptos distintos. Celsius/Fahrenheit no se modelan como conversión lineal desde cero.

La biblioteca podrá crecer hacia SI, unidades derivadas, sistemas coherentes, conversiones y constantes físicas con fuente/versión. La semántica de unidades debe estar disponible para contratos y checker, no limitarse a imprimir sufijos.

## 7. Tensores y diferenciación

Un tensor debe especificar dtype, shape, layout, strides, dispositivo, mutabilidad, aliasing y ownership. Broadcasting, matmul, reducciones, reshape, slicing, convolución y atención deben tener reglas de forma. Dimensiones dinámicas crean restricciones runtime o simbólicas.

La AD separa forward/reverse, JVP/VJP y reglas de gradiente. Operaciones no diferenciables deben declarar su comportamiento; ausencia de regla no puede producir un gradiente ficticio. Entrenamiento requiere además datasets, batching, pérdidas, optimizadores tensoriales, métricas, validación, reproducibilidad y checkpoints.

## 8. Estrategia de rendimiento y portabilidad

- Núcleo y runtime mínimo independientes de GPU.
- Bibliotecas con dependencias explícitas y linking por uso.
- CPU como backend funcional de referencia.
- SIMD/paralelismo con reglas explícitas de aliasing, reducción y determinismo.
- Backends GPU independientes, con kernels y validación real en hardware.
- Android ARM64/Bionic debe funcionar con backend CPU nativo; no se sustituye por proot ni glibc.
- Registrar tiempo de compilación, memoria pico, tamaño binario y dependencias para perfiles mínimo/estándar/científico.

## 9. Secuencia de integración

1. Cerrar modelo numérico y contratos de precisión.
2. Integrar tipos numéricos y cantidades al AST/HIR/MIR/checker.
3. Integrar unidades, restricciones dimensionales y física base.
4. Conectar matemática exacta/discreta y fragmentos simbólicos.
5. Construir runtime CPU para vectores/matrices/tensores y algoritmos estables.
6. Implementar análisis numérico, cálculo, ODE/PDE y simulación.
7. Ampliar estadística, probabilidad, inferencia y optimización.
8. Implementar AD tensorial y pipeline de entrenamiento.
9. Añadir paralelismo, SIMD y aceleradores opcionales.
10. Ampliar verificación científica con certificados y cotas verificadas.

## 10. Criterios de aceptación

Una capacidad exige especificación, integración real, casos positivos/negativos/extremos, pruebas de propiedades/diferenciales, análisis de estabilidad/error, benchmarks reproducibles y validación de targets. No basta con tokens, nombres de tipos, metadatos de dispositivos, shape inference ni una implementación aislada en Rust que el lenguaje fuente no pueda usar.

Los estados **Especificado**, **Implementado**, **Validado**, **Experimental** y **Pendiente** se mantienen separados. Un cross-check Android no equivale a ejecución nativa Termux/Bionic.
