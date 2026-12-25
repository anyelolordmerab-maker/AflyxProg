# Aflyx — Matemáticas, cálculo y verificación formal

**Estado:** especificación objetivo. Lo descrito aquí no se considera implementado hasta existir código, pruebas y CI.

## 1. Principio
Aflyx debe expresar modelos matemáticos, ejecutar algoritmos numéricos y demostrar propiedades dentro de teorías explícitas. No existe un verificador capaz de decidir toda verdad matemática: hay límites de decidibilidad y complejidad.

Toda consulta devuelve PROVEN (prueba aceptada por kernel), REFUTED (contraejemplo válido), UNKNOWN (teoría no soportada o recursos agotados) o INVALID (especificación inconsistente). UNKNOWN nunca autoriza eliminar comprobaciones ni optimizaciones inseguras. Cada resultado registra supuestos, dominio, precisión, solver, presupuesto y evidencia.

## 2. Cobertura matemática objetivo

### Aritmética y números
- Enteros con y sin signo, anchos fijos y big integers opcionales.
- Operaciones checked, saturating y wrapping explícitas; overflow nunca silencioso.
- Racionales exactos normalizados; decimales fijos/arbitrarios con redondeo explícito.
- IEEE-754 con NaN, infinitos, signed zero y errores de redondeo modelados.
- Complejos, intervalos, unidades físicas y cantidades dimensionales.

### Álgebra y matemáticas discretas
Polinomios, ecuaciones, desigualdades, factorización, divisibilidad, congruencias, matrices, álgebra lineal, tensores, combinatoria, teoría de números, grafos y estructuras algebraicas como abstracciones de biblioteca.

### Cálculo diferencial e integral
- Límites, continuidad, derivadas, diferenciales, gradiente, Jacobiano y Hessiano.
- Reglas de producto, cociente, cadena, derivación implícita y funciones compuestas.
- Integrales indefinidas/definidas y múltiples, sustitución, partes y teoremas fundamentales.
- Sucesiones, series, Taylor, Fourier y transformadas.
- Ecuaciones diferenciales ordinarias/parciales como bibliotecas numéricas.
- Optimización continua/discreta, convexidad, restricciones y métodos variacionales.

No toda función tiene primitiva elemental. El motor simbólico debe preservar condiciones de dominio, singularidades y ramas. Diferenciación automática forward/reverse debe distinguir puntos no diferenciables y operaciones discontinuas.

### Probabilidad y estadística
Distribuciones, variables aleatorias, esperanza, varianza, covarianza, inferencia, intervalos de confianza, tests, regresión, procesos estocásticos y simulación reproducible con semillas explícitas.

### Cálculo numérico fiable
Estabilidad, condicionamiento, propagación de error, intervalos con redondeo dirigido, métodos adaptativos y cotas de error. Diferencias finitas son una comprobación numérica independiente, no una prueba formal de derivadas. Separar aproximación, estimación y cota certificada.

## 3. Lógica y verificación

### Lógicas y solvers
Lógica proposicional y de primer orden, cuantificadores, igualdad, aritmética, arrays, bit-vectors, enteros, reales, cadenas y tipos algebraicos. SAT/SMT con SAT/UNSAT/UNKNOWN y modelos/certificados cuando estén disponibles.

### Contratos y obligaciones
Requiere, garantiza, invariantes, aserciones y variantes de terminación. Traducir funciones a obligaciones: precondición, preservación de invariantes, postcondición, ausencia de overflow/división por cero y seguridad de memoria. Los contratos no probados deben conservar comprobaciones dinámicas cuando sea seguro.

### Tipos y análisis abstracto
Tipos refinados y dependientes de forma gradual; separar proposiciones/pruebas de valores computacionales. Dominios: constantes, intervalos, congruencias, DBM, octágonos, igualdades afines y posteriormente poliedros. Productos reducidos con operadores sound, análisis de flujo/ramas/bucles/alias/efectos y widening/narrowing con convergencia documentada.

### Kernel de confianza
Un solver externo puede encontrar pruebas, pero un kernel pequeño debe validar certificados. Separar parser, solver, checker y generación de certificados. No confiar ciegamente en heurísticas, IA ni salida textual del solver.

## 4. Aplicación a cualquier programa
Las propiedades matemáticas también comprueban límites de índices, tamaños, unidades, invariantes, overflow, protocolos, concurrencia, memoria y cotas de coste. Siempre dependen de un modelo y supuestos; no prueban cualquier intención humana.

## 5. Hoja de ruta
1. Semántica numérica y aritmética checked.
2. Integrar DBM al CFG y ramas; pruebas de soundness.
3. Producto reducido intervalos + congruencias + DBM.
4. Racionales exactos y unidades dimensionales.
5. AST simbólico, simplificación justificada y derivación simbólica.
6. Diferenciación automática, gradiente y Jacobiano.
7. Integración adaptativa y cotas de error.
8. IR de obligaciones de verificación y contratos.
9. Backend SMT opcional, offline-friendly, con certificados y kernel.
10. Cuantificadores, tipos refinados y verificación modular.
11. Octágonos, poliedros y análisis de coste/terminación.

Cada fase exige tests unitarios, property-based, fuzzing, casos adversariales, comparación diferencial y benchmarks.

## 6. Inspiración sin copiar defectos
- Rattle: contratos y pruebas como parte del desarrollo; no fingir que existe un AnTT completo.
- Blood: efectos explícitos, concurrencia estructurada e incrementalidad; evitar mecanismos opacos.
- Rust: ownership, borrowing, traits, enums y seguridad; vigilar complejidad de tipos y tiempos de compilación.
- Kotlin: ergonomía, null-safety, coroutines y multiplataforma; no exigir una VM.
- Python: legibilidad y ecosistema científico; no usar dinamismo para debilitar garantías.
- Haskell/OCaml/F#: tipos algebraicos, inferencia y composición funcional.
- Ada/SPARK: contratos, rangos, overflow y verificación crítica.
- Lean/Coq: pruebas construidas y kernel pequeño; no exigir prueba interactiva para cada programa.
- Julia/Fortran: rendimiento numérico y especialización sin fragmentar la semántica.

Son fuentes de ideas, no promesas de compatibilidad ni superioridad global.

## Fuentes técnicas

La base bibliográfica por fase, las limitaciones de las referencias y los ejemplos comparados están en [Estudio de fuentes y ejemplos de lenguajes](09_REFERENCE_STUDY.md). Las fuentes no implican que las capacidades descritas estén implementadas.
