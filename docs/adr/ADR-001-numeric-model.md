# ADR-001 — Modelo numérico compartido y contratos

- **Estado:** aceptado para la frontera semántica/HIR/MIR; ejecución en runtime/backend queda fuera de S1 y sigue pendiente.
- **Alcance:** S1.1–S1.4.
- **Fecha:** 2026-12-25.

## Dominios

Aflyx mantiene un catálogo único en src/numeric.rs. Los dominios son enteros fijos (I/U8–128), BigInt, racionales, Decimal32/64, IEEE-754 F16/BF16/F32/F64, complejos C64/C128, intervalos y dtypes cuantizados QInt4/QInt8/QUInt8.

Decimal32 y Decimal64 representan formatos decimales IEEE con 7 y 16 dígitos significativos; no son alias de f32/f64. Los dtypes cuantizados describen almacenamiento: escala y zero-point deben acompañar cada conversión. Los descriptores no implican runtime disponible; los constructores indicados sí están integrados a semantic/HIR/MIR.

Estado fuente: Entero8/16/32/64/128, Natural, EnteroArbitrario, Racional, Decimal32/64, Real32/64, Complejo64/128, Intervalo32/64 y CuantizadoInt4/Int8/Natural8 se conectan a semántica, HIR y MIR. Los decimales usan sufijos d32/d64; Racional(n, d) construye racionales exactos; Complejo64/128(re, im) e Intervalo32/64(lo, hi) conservan sus componentes; los intervalos constantes comprueban lo <= hi; los cuantizados requieren raw, scale y zero_point constantes con rangos válidos. finito(x) y abs(x) permiten cláusulas numéricas fuente. Los operadores/casts soportados se clasifican y bajan con promoción conservadora. La ejecución de estos dominios en runtime/backend, las pruebas diferenciales de ejecución y la aritmética cuantizada siguen pendientes.

## Promoción segura

1. Booleanos y cuantizados no se promueven implícitamente con otros dominios.
2. Enteros del mismo signo eligen el ancho mayor.
3. Enteros mixtos eligen un tipo cuyo rango contiene ambos; I64+U64→I128 e I128+U128→BigInt.
4. Entero→racional es exacto.
5. Decimal→decimal elige precisión mayor. Decimal+entero solo es seguro cuando la precisión decimal contiene todos los dígitos del rango entero.
6. F16+BF16→F32; otros binarios eligen el formato de mayor precisión.
7. Entero/binario, racional/binario, complejo/entero y decimal/binario requieren conversión explícita.
8. Intervalos solo se combinan con intervalos en esta versión.
9. Cuantizados requieren parámetros de cuantización explícitos.

Las conversiones se clasifican como Exact, Checked, Rounded, PotentiallyLossy o Unsupported. La clasificación no ejecuta la conversión.

## Contratos

NumericContract separa tipo de almacenamiento, acumulación y resultado; declara rango entero, overflow (Checked, Wrapping, Saturating, Trap), redondeo, división, finitud y excepciones IEEE. Las cotas absoluta y relativa se expresan como racionales exactos normalizados. Los casts solo se aceptan en contratos cuando la conversión es exacta; los redondeados o comprobados quedan fuera de la prueba automática. Las combinaciones inválidas se rechazan. El descriptor predeterminado es checked; los operadores fuente aún no consumen automáticamente todos estos campos.

- Enteros fijos: overflow checked predeterminado; wrapping/saturating requieren selección explícita futura.
- División entera / y euclidiana // conservan la semántica existente; la división racional exacta es distinta.
- IEEE-754 define NaN, infinitos, signed zero y subnormales; require_finite puede ser precondición contractual.
- No se reordenan operaciones flotantes ni se asume asociatividad sin autorización semántica explícita.

## Integración y límites

El parser conserva lexemas y spans. semantic, HIR y MIR comparten el parser radix/rango de enteros. science::NumericType es alias del catálogo común y usa sus promociones. Runtime BigInt/decimal/complex/interval/quantized, kernels cuantizados y backend numérico C quedan pendientes.
