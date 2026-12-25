# Aflyx — Estado de implementación

Un descriptor de tipo, una operación MIR o una prueba aislada no implican que exista una capacidad ejecutable de extremo a extremo.

## S1 — fundamentos numéricos y contratos

**Estado: EN CURSO — no declarar cerrada hasta cumplir todos los criterios de aceptación de esta sección.**

S1 incluye el modelo numérico completo desde los literales y tipos fuente hasta la ejecución y verificación de operaciones numéricas. No se limita a semantic/HIR/MIR.

| Área | Estado observado en HEAD | Criterio obligatorio para cerrar S1 |
|---|---|---|
| Catálogo numérico y contratos | Parcialmente implementado en `src/numeric.rs` | Un único catálogo normativo compartido por lexer/parser, semantic, HIR, MIR, runtime y backend; políticas consumidas realmente por las operaciones |
| Enteros fijos | Tipos fuente `Entero8/16/32/64/128`, `U8/U16/U32/U64/U128` y alias Natural; runtime MIR con aritmética checked/wrapping/saturating/trap, división, shifts y conversiones implementados. **Pendiente de build/tests.** | Verificar límites de cada ancho, conversiones mixtas y políticas en ejecución fuente→MIR→runtime |
| BigInt | Runtime arbitrario basado en `BigInteger`, operaciones aritméticas/bitwise, conversiones y presupuesto de bits del intérprete; literales fuente decimales/binarios/octales/hexadecimales. **Pendiente de validación.** | Comprobar todas las operaciones y límites, y añadir pruebas diferenciales/propiedades |
| Racionales | `numeric_runtime::Rational` usa enteros arbitrarios y normalización exacta; suma/resta/multiplicación/división/potencias, comparación y conversiones redondeadas implementadas. El módulo legado `math::Rational` conserva su límite i128/u128. **Pendiente de validación.** | Unificar/eliminar la divergencia del módulo legado y completar pruebas diferenciales de fracciones extremas |
| Decimal32/64 | Runtime con contextos de formato, redondeo, parseo, operaciones, conversiones exactas y flags de estado (invalid/div0/overflow/underflow/inexact/rounded/subnormal); MIR/CLI reporta flags y contratos pueden atraparlos. **Pendiente de validación/conformidad.** | Verificar límites de exponente/precisión y vectores de conformidad independientes; comprobar flags de todas las conversiones |
| IEEE-754 F16/BF16/F32/F64 | Runtime `BinaryFloat` y operaciones/conversiones para F16/BF16/F32/F64; NaN/Inf, signed zero y subnormales representados; `FloatStatus` agrega invalid/div0/overflow/underflow/inexact/rounded/subnormal y marca incertidumbre cuando una operación no puede clasificarse; `trap_fp_exceptions` aplica políticas conservadoras. **Pendiente de validación IEEE exhaustiva.** | Vectores IEEE de conformidad, casos de doble redondeo/overflow/underflow y estado de excepciones observable |
| Complejos C64/C128 | Constructores fuente y runtime MIR; suma/resta/multiplicación/división estable, potencia, igualdad y funciones exp/ln/sqrt/sin/cos/tan/sinh/cosh/tanh/conjugado. **Pendiente de validación.** | Vectores diferenciales para ramas, singularidades, NaN/Inf y conversiones C64↔C128 |
| Intervalos | Interval32/64 con vacíos, decoraciones IEEE (ill/trv/def/dac/com), aritmética outward, potencia entera y sqrt; exp/ln/sin/cos ofrecen cotas conservadoras amplias. Constructores y conversiones fuente conectados. **Pendiente de validación.** | Validar inclusión en extremos/unbounded, divisores con cero, degradación de decoración y tightness; añadir funciones elementales con cotas certificadas más estrechas |
| Cuantizados QInt4/QInt8/QUInt8 | Constructores fuente/runtime, escala/zero-point, cuantizar/decuantizar, suma/resta/multiplicación/división, orden, abs/negación firmada, saturación checked/saturating explícita y dot product CPU de referencia con acumulador i64 + requantización. **Pendiente de validación.** | Validar escalas mixtas, límites/saturación y precisión del acumulador; añadir comparación diferencial con kernels de referencia |
| Promociones y conversiones | Matriz de conversiones ejecutable para enteros, BigInt, racional, decimal, IEEE, complejos, intervalos y cuantizados; redondeo racional→entero exacto y cuantización parametrizada. **Pendiente de matriz completa validada.** | Verificar todas las parejas fuente/destino y que clasificación/implementación coincidan; documentar incompatibles |
| Precisión y error | Descriptores de contrato | Precisión de almacenamiento/acumulación/salida, tolerancias absolutas/relativas, propagación y distinción entre estimación y cota certificada |
| Contratos numéricos | Metadatos HIR/MIR y VCs conservadoras | Overflow, finitud, división por cero, rango, precisión y cotas deben generar checks/obligaciones correctas; ninguna política declarada puede ser ignorada |
| Checker | SAT proposicional + cotas de diferencias (DBM) + congruencias/residuos integradas a VCs; pruebas de implicaciones modulares y caminos incompatibles añadidas. **Pendiente de validación.** | Ampliar vectores aritméticos, mantener soundness/UNKNOWN conservador y rechazo de bucles sin invariantes |
| Runtime/MIR | Intérprete MIR acotado (`src/mir/execute.rs`): valida MIR, ejecuta SSA/CFG, llamadas, contratos, operaciones y constructores numéricos; limita pasos, profundidad y tamaño BigInt/Decimal; `execute_detailed` reporta flags IEEE-754 y decimales; CLI `run`. **Aún sin build/tests verificados.** | Compilar y ejecutar todas las rutas fuente→MIR→runtime; resolver cualquier fallo, verificar spans/errores y confirmar que ninguna operación catalogada quede sin implementación |
| Backend | Backend de producción aún no existe | La semántica numérica debe preservarse en el camino de ejecución disponible y quedar preparada para backend portable; no asumir comportamiento indefinido de C |
| Android | Cross-check de compilación Bionic | Compilar y ejecutar pruebas numéricas nativas en Termux Android ARM64/Bionic, sin proot/glibc |
| Pruebas | Se añadieron tests del intérprete: llamadas, contratos, ramas SSA, bucles, presupuesto de ejecución y operaciones BigInt/Rational/Decimal/IEEE/Complex/Interval/Quantized. **Pendientes de ejecutar y corregir.** | Unitarias, property-based, fuzz/adversariales, diferenciales contra referencias independientes, límites, regresiones, reproducibilidad y benchmarks |
| Documentación | Hay ADRs y estado disperso | Especificación normativa de cada tipo/operador, ejemplos ejecutables, errores, garantías, límites y matriz de soporte actualizada |

### Reglas de cierre

1. Todo tipo numérico anunciado como disponible debe tener representación, operaciones, conversiones y comportamiento de error ejecutables. Si una capacidad no está lista, no se presenta como implementada ni se considera S1 cerrada.
2. No se exige reimplementar algoritmos científicos avanzados ni un CAS/solver universal dentro del núcleo. Sí se exige que todos los dominios numéricos incluidos en S1 tengan runtime funcional y semántica completa.
3. Los solvers avanzados pueden ser proveedores opcionales, pero las teorías soportadas, el resultado UNKNOWN y la soundness del checker deben estar definidos.
4. Los intervalos solo se llaman certificados cuando se demuestra redondeo dirigido y contención; una operación con `f64` ordinario no basta.
5. Decimal32/64 no son alias de binarios ni de un decimal arbitrario sin límites de formato.
6. Las operaciones cuantizadas deben aplicar escala, zero-point, rango, saturación y acumulación, no limitarse a transportar metadatos.
7. No se aceptan operaciones numéricas declaradas en el catálogo que el runtime no pueda ejecutar.
8. S1 requiere pruebas de integración fuente → AST → semantic → HIR → MIR → runtime, además de pruebas directas de cada dominio.
9. La validación CI final debe corresponder al SHA definitivo; Android cross-compilation no sustituye pruebas nativas en Termux.

## Estado histórico de S1 (no equivale a cierre)

- Catálogo compartido, reglas de promoción y contratos declarativos: implementados parcialmente.
- Literales y constructores de BigInt, racionales, decimales, complejos, intervalos y cuantizados: integrados parcialmente a semantic/HIR/MIR.
- La rama incorpora el intérprete MIR, ejecución de constructores de todos los dominios, contratos, reporte decimal, límites y análisis de congruencias para VCs. Todo ello sigue **experimental/no validado** hasta pasar compilación, tests y ejecución nativa; no se declara capacidad estable.
- Los runs históricos validan exclusivamente sus SHA y no demuestran la corrección del intérprete añadido después.

## Otras áreas

Los módulos científicos, simbólicos, unidades, autodiferenciación, estadísticas y formas tensoriales tienen estados propios y no se consideran runtime completo por existir como módulos. Su integración científica más amplia permanece separada de S1, salvo que una funcionalidad sea necesaria para completar un dominio numérico incluido arriba.
