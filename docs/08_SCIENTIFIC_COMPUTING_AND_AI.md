# Aflyx v6 — Matemática, computación científica e IA

**Estado:** arquitectura y capacidades experimentales. Los dominios escalares enteros, racionales, decimales, IEEE-754, complejos, intervalos y cuantizados tienen integración tipada en semantic/HIR/MIR; su ejecución numérica en runtime/backend sigue pendiente. Esto no implica que la sintaxis tensorial o científica completa esté disponible.

## Objetivo

Aflyx debe poder expresar algoritmos matemáticos, científicos y de ingeniería, y servir como lenguaje de alto nivel para construir, entrenar, evaluar y desplegar sistemas de IA. El diseño no debe limitarse a copiar la API de Python, CUDA o PyTorch. Debe definir semántica propia, una IR portable y backends especializados.

## 1. Dominios matemáticos que debe cubrir

### Fundamentos y matemática discreta
- Lógica proposicional y de predicados; cuantificadores; satisfacibilidad y demostración.
- Teoría de conjuntos, relaciones, funciones, órdenes, equivalencias y cardinalidad.
- Aritmética exacta, enteros de precisión fija y arbitraria, racionales, divisibilidad, congruencias y teoría de números.
- Combinatoria, permutaciones, combinaciones, recurrencias, grafos, árboles y algoritmos discretos.
- Álgebra booleana, bitvectors, codificación, teoría de la información y complejidad.

### Álgebra
- Álgebra elemental y polinomios.
- Grupos, anillos, cuerpos, espacios vectoriales y módulos.
- Matrices, determinantes, rango, espacios nulos, factorizaciones LU/QR/Cholesky/SVD y valores propios.
- Álgebra multilineal, tensores, productos tensoriales, formas bilineales y formas diferenciales.
- Álgebra abstracta y estructuras parametrizadas por tipos.

### Análisis y cálculo
- Números reales y complejos, sucesiones, series, límites y continuidad.
- Cálculo diferencial e integral de una y varias variables.
- Derivadas parciales, gradiente, jacobiano, hessiano, divergencia, rotacional e integrales múltiples.
- Ecuaciones diferenciales ordinarias y parciales, transformadas de Fourier/Laplace y análisis espectral.
- Análisis numérico: estabilidad, condicionamiento, error de truncamiento, redondeo, convergencia y métodos iterativos.

### Probabilidad, estadística y optimización
- Variables aleatorias, distribuciones, esperanza, varianza, covarianza y procesos estocásticos.
- Inferencia, estimación, intervalos, contrastes, regresión, muestreo y diseño experimental.
- Optimización convexa/no convexa, restricciones, programación lineal/cuadrática, gradiente, Newton, métodos proximales y optimización combinatoria.
- Teoría de la información: entropía, divergencias, información mutua y codificación.

### Matemática aplicada
- Geometría euclidiana, analítica, diferencial y computacional.
- Topología computacional, mallas, geometría discreta y métodos de elementos finitos.
- Física e ingeniería mediante unidades dimensionales, magnitudes, sistemas dinámicos y simulación.
- Señales, imágenes, audio, control, robótica y simulación multiphysics.

## 2. Tipos numéricos y reglas

El sistema de tipos debe separar:
- Enteros con signo y sin signo de ancho fijo, enteros arbitrarios y bitvectors.
- Racionales exactos y decimales de precisión configurable.
- IEEE-754 binarios (F16, BF16, F32, F64) con NaN, infinitos, subnormales, redondeo y excepciones claramente definidos.
- Complejos (C64, C128), números duales, intervalos y tipos simbólicos.
- Tipos cuantizados para IA (QInt8, QUInt8, QInt4, escalas y zero-points).
- Magnitudes físicas Cantidad<T, Unidad> con dimensiones verificadas.

Ninguna promoción numérica debe perder precisión silenciosamente. Las conversiones entre enteros, floats, complejos y cuantizados deben tener reglas explícitas. Las reducciones de baja precisión pueden acumular en un tipo más ancho, documentando el tipo de salida y el orden de reducción.

## 3. Semántica tensorial

El tipo tensorial debe incluir:
- rango y dimensiones estáticas, simbólicas o dinámicas;
- dtype y reglas de promoción;
- layout, strides, alineación y contigüidad;
- dispositivo/espacio de memoria;
- mutabilidad, aliasing, ownership y efectos;
- restricciones de forma y procedencia para diagnósticos.

Operaciones que requieren inferencia formal de formas:
- broadcasting y operaciones elemento a elemento;
- producto matricial y batch matmul;
- reducción, softmax y normalización;
- reshape, transpose, slicing, gather/scatter y concatenación;
- convolución, pooling, atención y productos tensoriales;
- sparse tensors, ragged tensors y secuencias de longitud variable.

Una dimensión dinámica no significa cero ni autoriza a omitir validaciones: debe producir una restricción runtime o un resultado simbólico.

## 4. Autodiferenciación y entrenamiento

La arquitectura debe distinguir:
- autodiferenciación forward-mode y reverse-mode;
- grafo de cómputo, tape, checkpoints y liberación de activaciones;
- gradientes, jacobianos, productos Jacobiano-vector y vector-Jacobiano;
- reglas para operaciones no diferenciables y gradientes subdiferenciales;
- acumulación de gradientes, clipping, loss scaling y optimizadores;
- entrenamiento distribuido, reducción colectiva, paralelismo de datos/modelo/tensores;
- reproducibilidad, semillas, determinismo, checkpoints y recuperación.

La derivada simbólica no reemplaza reverse-mode para redes grandes. Los kernels deben declarar si tienen regla de gradiente; una operación sin regla no puede fingir gradiente válido.

## 5. IA y ecosistema

Aflyx debe ofrecer una capa de alto nivel para:
- tensores, datasets, loaders, transformaciones y pipelines;
- modelos, capas, funciones de pérdida, métricas y optimizadores;
- entrenamiento, validación, evaluación, fine-tuning y cuantización;
- exportación de modelos, inferencia y serving;
- autodiferenciación y compilación de grafos;
- interoperabilidad con formatos y runtimes existentes.

Python/NumPy/PyTorch y CUDA/cuDNN deben abordarse mediante adaptadores explícitos, FFI seguro, import/export de modelos y formatos interoperables. No se debe prometer compatibilidad total con sus APIs. Los backends CUDA, ROCm, Metal, Vulkan y WebGPU son objetivos distintos: cada uno necesita codegen, runtime, kernels, detección de capacidades, gestión de memoria, pruebas en hardware y benchmarks propios.

El backend host de Termux/Android debe seguir funcionando sin CUDA ni GPU dedicada. La ausencia de backend no puede cambiar silenciosamente la semántica del programa.

## 6. Primitivas ya añadidas en el compilador

### Autodiferenciación reverse-mode — módulo autodiff
- Tape escalar de operaciones diferenciables con acumulación de gradientes sobre DAGs.
- Suma, resta, producto, división, negación, exp, ln, tanh, ReLU y potencia real para bases positivas.
- Comprobación de dominio, finitud y pertenencia de handles a su tape.
- Aún no es autodiferenciación tensorial ni backpropagation de redes; faltan vector-Jacobian products sobre tensores, checkpointing y reglas GPU.

### Optimización y entrenamiento — módulo optimization
- Pérdida MSE, entropía cruzada binaria desde logits, softmax y entropía cruzada categórica.
- Gradientes analíticos de las pérdidas y clipping por norma global.
- SGD con momentum y Adam sobre vectores F64, con actualización validada antes de mutar parámetros.
- Son primitivas numéricas; aún no existe grafo de modelos, backpropagation de redes, batches/datasets, scheduler ni loop de entrenamiento integrado.

### Estadística y probabilidad — módulo statistics
- Estadística descriptiva online mediante Welford: media, varianza muestral/poblacional, desviación típica, mínimos y máximos.
- Fusión de acumuladores mediante Chan y covarianza/correlación online para pares.
- Distribuciones Bernoulli y Normal (PDF y CDF aproximada); no incluye todavía muestreo aleatorio, inferencia ni distribuciones multivariantes.

### Álgebra lineal — módulo linear_algebra
- Matrices densas F64 con validación de dimensiones y valores finitos.
- Suma, transposición y multiplicación matricial checked.
- Factorización LU con pivoteo parcial, determinante y resolución de sistemas lineales cuadrados.
- QR mediante Gram–Schmidt modificado para matrices de rango completo; no sustituye Householder/SVD en problemas mal condicionados.
- No hay todavía matrices/tensores de precisión configurable ni kernels SIMD/GPU.

### Matemática exacta y discreta — módulo math
- Racionales normalizados con operaciones checked sobre i128/u128.
- Conjuntos finitos y operaciones de unión, intersección, diferencia, pertenencia y subconjunto.
- Divisibilidad, congruencia modular, cuantificadores finitos.
- GCD, LCM, factorial, coeficientes binomiales, primalidad para u64 y potencias enteras checked.

### Cálculo simbólico — módulo symbolic
- Árboles escalares para constantes racionales, variables, suma, resta, producto, división, potencia entera, negación, seno, coseno, exponencial, logaritmo y raíz.
- Simplificación conservadora, derivación simbólica y evaluación con comprobación de dominios.
- Constantes racionales exactas; evaluación trascendental en f64.
- No es todavía un CAS completo: no hay integración simbólica, resolución general de ecuaciones, álgebra polinómica avanzada ni demostrador de identidades.

### Ciencia, tensores y diferenciación — módulo science
- Tipos numéricos de metadatos: bool, enteros, F16/BF16/F32/F64 y C64/C128.
- Shape inference para broadcasting, batch matmul, convolución NCHW, reducción, reshape, transpose, concatenación y softmax.
- Dimensiones dinámicas y targets de cómputo Host/CUDA/ROCm/Metal/Vulkan/WebGPU como metadatos.
- Reglas de acumulación de baja precisión en F32 y C64 en C128.
- Números duales para autodiferenciación escalar forward-mode.
- Aritmética compleja escalar básica.
- No hay almacenamiento tensorial, kernels GPU, reverse-mode, optimizadores de redes, entrenamiento ni bindings Python/PyTorch implementados.

### Unidades físicas — módulo units
- Dimensiones SI de siete magnitudes base.
- Composición dimensional checked, unidades base/derivadas y conversiones lineales.
- Suma/resta solo entre dimensiones compatibles.
- Temperatura tratada como intervalo lineal en kelvin; conversiones afines Celsius/Fahrenheit aún no están implementadas.

### Lexer y semántica de enteros
- Literales hexadecimales, binarios, octales, separadores _, decimales y exponentes se reconocen léxicamente.
- El análisis semántico de enteros reconoce radix y separadores.
- Parser y checker soportan potencia entera, división de piso, shifts y operaciones bitwise; división de piso negativa sigue la regla euclidiana.
- El lexer reconoce notación de lógica, conjuntos, cálculo, álgebra lineal y conjuntos numéricos, pero no todos esos símbolos tienen gramática o semántica fuente conectada.

## 7. Modelo numérico compartido y contratos

El catálogo común vive en src/numeric.rs y es consumido por science, HIR y MIR. Define dominios enteros, BigInt, racionales, decimales, IEEE-754, complejos, intervalos y cuantizados; centraliza rangos enteros, lectura de literales radix, promociones seguras y clasificación de conversiones. NumericContract separa almacenamiento, acumulación y resultado, valida rangos enteros, overflow, redondeo, división, finitud y excepciones IEEE, y admite cotas absolutas/relativas racionales exactas. HIR/MIR derivan contratos por tipo; las cláusulas fuente aún no permiten personalizarlos. Los intervalos requieren redondeo hacia afuera y división dirigida.

Los nombres fuente EnteroArbitrario, Racional, Decimal32/64, Real16/BFloat16/Real32/64, Complejo64/128, Intervalo32/64, U8/U16/U32/U64/U128 (alias Natural8/Natural16/Natural32/Natural64/Natural) y CuantizadoInt4/Int8/Natural8 se reconocen en declaraciones, parámetros, retornos y HIR/MIR. Los operadores +, -, * y / se tipan y bajan con promoción segura para los dominios admitidos; comparaciones ordenables, negación y casts Tipo(valor) también se tipan. Los casts distinguen conversiones exactas, comprobadas, redondeadas o potencialmente lossy; en contratos solo se permite la conversión exacta. Los literales decimales/científicos Real32 y Real64 ya se aceptan; Racional(numerador, denominador) ya construye racionales exactos; Decimal32/64 admiten casts desde Real64; Complejo64/128 e Intervalo32/64 admiten embeddings escalares; faltan literales de dos componentes/extremos y cuantizados; el intérprete MIR acotado se ha incorporado en la rama de trabajo, con constructores y operaciones de todos los dominios S1, pero su build y pruebas integrales siguen pendientes; BigInt requiere contexto EnteroArbitrario, y la aritmética cuantizada se rechaza sin escala/zero-point. El estado detallado está en IMPLEMENTATION_STATUS.md y la decisión normativa en docs/adr/ADR-001-numeric-model.md.

## 8. Reglas de seguridad numérica y científica

- No usar overflow indefinido de C como semántica del lenguaje.
- Definir checked/wrapping/saturating por tipo u operación, sin comportamiento accidental.
- Las reducciones paralelas pueden cambiar el orden de suma: el modo determinista debe ser explícito.
- Separar precisión de almacenamiento, acumulación y salida.
- Los índices y dimensiones se validan antes de acceder a memoria.
- Los kernels GPU deben respetar aliasing, sincronización y lifetimes.
- Los algoritmos numéricos documentan tolerancias, estabilidad y condicionamiento.
- Los resultados no demostrados o dimensiones no resueltas se marcan como desconocidos/restricciones, nunca como pruebas.

## 9. Secuencia de integración

1. Cerrar la semántica de literales, tipos numéricos, promociones y overflow; integrar enteros radix en todos los caminos.
2. Integrar tipos racionales, reales, complejos, conjuntos, unidades y expresiones simbólicas en parser, AST, HIR y MIR.
3. Añadir tipos genéricos, vectores, matrices y tensores en el lenguaje fuente; verificar shape constraints estáticas y runtime.
4. Implementar biblioteca matemática con algoritmos numéricos probados y tests diferenciales.
5. Implementar reverse-mode AD y grafo de cómputo.
6. Implementar backend CPU optimizado y runtime tensorial.
7. Añadir backend GPU por target, con kernels y hardware CI reales.
8. Construir interoperabilidad Python/PyTorch/CUDA y formatos de modelos.
9. Añadir entrenamiento distribuido, checkpoints, profiling y serving.
10. Validar reproducibilidad, rendimiento, seguridad y portabilidad.

Una fase posterior no debe anunciarse como completada por haber añadido nombres de tipos o tokens. Cada operación necesita especificación matemática, reglas de tipos, lowering, implementación, pruebas de borde y validación en los targets declarados.
