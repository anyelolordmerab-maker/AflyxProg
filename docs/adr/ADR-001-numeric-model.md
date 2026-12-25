# ADR-001 — Modelo numérico compartido y contratos

- **Estado:** S1 EN CURSO. La decisión anterior de excluir runtime/backend numérico de S1 queda reemplazada.
- **Alcance:** S1 completa, desde la semántica fuente hasta la ejecución numérica, los contratos y la verificación sound de los fragmentos soportados.
- **Fecha:** 2026-12-25.

## Objetivo vinculante

Un dominio numérico no se considera implementado por existir en el catálogo, en AST/HIR/MIR o en un constructor. Para declarar soporte completo debe disponer de representación runtime, operaciones, conversiones, comportamiento de error, lowering ejecutable y pruebas end-to-end. El checker debe modelar la semántica real o devolver UNKNOWN.

## Dominios

Aflyx mantiene un catálogo único en `src/numeric.rs`: enteros fijos con y sin signo I/U8–128 (en fuente, `Entero8/16/32/64/128`, `U8/U16/U32/U64/U128` y alias `Natural*`), BigInt, racionales, Decimal32/64, IEEE-754 F16/BF16/F32/F64, complejos C64/C128, intervalos y dtypes cuantizados QInt4/QInt8/QUInt8.

### Requisitos por dominio

- **Enteros fijos:** límites matemáticos exactos, operaciones checked por defecto y políticas wrapping/saturating/trap explícitas. División, resto, división euclidiana, shifts y conversiones tienen semántica definida y nunca dependen del overflow indefinido de C.
- **BigInt:** precisión arbitraria limitada solo por recursos configurables; parsing radix, suma, resta, multiplicación, división, resto, comparación, bitwise, shifts y conversiones checked.
- **Rational:** numerador/denominador arbitrarios, denominador no nulo y positivo, normalización por gcd, operaciones exactas, comparación sin convertir a float y división por cero explícita.
- **Decimal32/64:** formatos decimales IEEE con precisión y exponentes del formato (7 y 16 dígitos significativos respectivamente), representación decimal exacta, signed zero y valores especiales; contexto explícito de precisión, exponentes, redondeo, flags/señales y traps. No son alias de binarios ni un decimal arbitrario sin límites.
- **IEEE-754 binario:** F16/BF16/F32/F64; NaN, infinities, signed zero, subnormales, conversiones, modos de redondeo y excepciones. El optimizador debe preservar las garantías del modo elegido y no asumir asociatividad por defecto.
- **Complex:** operaciones cartesianas básicas, división numéricamente estable, igualdad, funciones elementales soportadas y comportamiento ante valores especiales; no se define orden total.
- **Interval:** endpoints con redondeo dirigido hacia fuera, inclusión garantizada, operaciones básicas, división solo si el divisor excluye cero, intervalos vacíos/degenerados y estado/decoraciones para resultados parciales. No se puede llamar certificado a un cálculo con redondeo ordinario.
- **Quantized:** raw dtype, escala positiva finita, zero-point/rango, cuantización y dequantización, redondeo, saturación, operaciones, acumulación ampliada y kernels CPU de referencia. `DivisionMode::Exact` rechaza una división cuya requantización no sea exacta; `QuantizationResult` expone `inexact` y `saturated`. En las operaciones de alto nivel del intérprete, la escala y zero-point de salida actuales son los del operando izquierdo; `NumericContract` permite fijar escala y zero-point de salida, validados contra el dtype y aplicados por el runtime. La sintaxis fuente para seleccionar esos parámetros sigue pendiente. Los metadatos aislados no constituyen soporte. La escala f32 se interpreta como el racional binario exacto que codifican sus bits; las operaciones y requantizaciones deben conservar racionales exactos hasta el único redondeo de salida. El acumulador de dot products es i64 con overflow checked, y `dot_requantize` no puede pasar por f64.

## Promoción y conversiones

Las reglas de promoción son únicas y compartidas por semantic, HIR, MIR y runtime. Cada conversión se ejecuta y se clasifica como exacta, checked, redondeada, potencialmente con pérdida o no soportada. Las conversiones que pierden información nunca ocurren implícitamente. Se documentan precisión de almacenamiento, acumulación y resultado por separado.

## Contratos

NumericContract debe controlar realmente las operaciones y expresar, según el dominio: rango, overflow, división por cero, finitud, redondeo, precisión, tipo de acumulación, tolerancia absoluta/relativa, error y excepciones. Una política almacenada pero no aplicada no satisface el contrato. `OverflowMode::Trap` solo se acepta donde existe una semántica definida y se aplica también a conversiones que desbordan; las combinaciones no soportadas se rechazan. La selección completa de políticas desde sintaxis Aflyx sigue siendo un requisito pendiente, no una capacidad declarada.

Los contratos generan checks dinámicos u obligaciones estáticas sound. Un resultado UNKNOWN conserva los checks y nunca autoriza una optimización insegura. Los invariantes de bucle y los caminos con ciclos deben probarse o permanecer explícitamente no demostrados.

## Verificación y límites

- Diferenciar aritmética de enteros, bit-vectors, racionales/reales y IEEE-754; no traducir todas a átomos proposicionales.
- SAT/UNSAT/UNKNOWN con límites de recursos, supuestos y teoría identificados.
- No afirmar prueba formal si no hay certificado/kernel o una justificación sound del fragmento.
- Los intervalos certificados requieren redondeo dirigido real.
- Las llamadas opacas, teorías no soportadas y ciclos no demostrados quedan UNKNOWN.
- El checker no debe confundir estimación, tolerancia, error observado y cota matemática certificada.

## Integración y aceptación

S1 exige el recorrido fuente → AST → semantic → HIR → MIR → runtime para todos los dominios listados, además de pruebas directas de cada operación y conversiones. El camino de ejecución debe estar preparado para el backend portable y conservar semántica en todas las plataformas soportadas.

Pruebas obligatorias: límites y casos especiales; unitarias; property-based; fuzz/adversariales; diferenciales contra referencias independientes; regresiones; reproducibilidad entre targets; tests de integración fuente-a-runtime; y benchmarks para detectar regresiones graves.

Android ARM64/Bionic requiere compilación y ejecución nativa de los tests numéricos en Termux, sin proot/glibc. El cross-check de CI no sustituye esta validación.

## Arquitectura y peso

El núcleo conserva semántica y operaciones fundamentales sin cargar bibliotecas científicas completas. La implementación runtime puede usar componentes puros Rust compatibles con los targets requeridos. Bibliotecas especializadas y aceleradores se cargan/enlazan solo cuando se usan. El coste de BigInt, Decimal, Interval y Quantized es explícito y no se impone a programas que no los utilizan.

## Fuentes normativas y técnicas

- IEEE 754-2019: formatos binarios/decimales, operaciones y excepciones.
- General Decimal Arithmetic Specification: contexto, precisión, redondeo y señales.
- ISO/IEC 10967-1 y -3: aritmética entera/flotante y operaciones complejas.
- IEEE 1788.1-2017: subconjunto práctico de aritmética de intervalos.
- SMT-LIB 2.7: teorías de enteros, reales, bit-vectors y punto flotante.
- NIST DLMF §3.1: aritmética de intervalos y cómputo validado.

Estas referencias orientan la semántica y las pruebas; no implican conformidad automática. Cada garantía se demuestra mediante implementación y tests específicos.


## Políticas que no pueden fingirse

- `DivisionMode::Exact` es verificable en enteros, racionales, Decimal y cuantizados. En Decimal se consulta la señal `inexact`; en cuantizados se comprueba el denominador de la escala racional exacta antes del redondeo.
- `OverflowMode::Trap` y `trap_fp_exceptions` solo se aceptan cuando el camino acumulación→resultado permite observar las señales; combinaciones que ocultarían overflow/flags se rechazan durante la validación del contrato.
- Las cotas absoluta/relativa de error no están definidas para resultados intervalares y se rechazan, en vez de comparar endpoints como si fueran escalares.
- Las políticas se pueden construir mediante la API `NumericContract`; la sintaxis Aflyx para seleccionar políticas por dominio sigue pendiente y no se presenta como capacidad disponible.
