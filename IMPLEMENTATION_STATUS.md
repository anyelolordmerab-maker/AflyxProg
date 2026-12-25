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
| Runtime/MIR | Intérprete MIR acotado (`src/mir/execute.rs`): valida MIR, ejecuta SSA/CFG, llamadas, contratos, operaciones y constructores numéricos; limita pasos, profundidad y bits; incluye preflight de crecimiento BigInt/Rational antes de operaciones expansivas. **Aún sin build/tests verificados.** | Compilar y ejecutar todas las rutas fuente→MIR→runtime; comprobar que el preflight no sobre-rechaza, no permite asignaciones excesivas y cubre operandos mixtos |
| Backend | Cranelift AOT seleccionado y especificado en docs/11_NATIVE_CODEGEN.md; integración no implementada | MIR verificada→Cranelift IR→ELF→linker/runtime; ejecución Linux y Termux/Bionic y equivalencia diferencial con el intérprete |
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


## Auditoría incremental de S1 — HEAD posterior al run #518036

Se corrigió también un hueco de seguridad de recursos que las pruebas posteriores deben cubrir:
- Interval32::checked_mul ahora trata explícitamente punto-cero × intervalo no acotado, igual que Interval64; se unificó la expectativa contradictoria de la prueba F64 y se añadió prueba F32.
- El intérprete preevalúa cotas superiores de crecimiento para BigInt y Rational antes de ejecutar multiplicación, potencia y shift izquierdo, para evitar crear primero un valor arbitrariamente grande y comprobar el presupuesto solo después.
- Se añadió NumericRuntimeError::NumericBitBudgetExceeded para distinguir el agotamiento del presupuesto de un error de precisión matemática.
- Commits de esta corrección incremental: cff1ba410d6e2308906d31dd495e0f35a3262292, 1732c7d9d984476c819716e1f4a2f2f9fec6528d, daaa8edd6c921a02bdee5f3f7359f431a009d74a, d7780ec5bd0703470378605012ebfade05ca2aed y bc9bc699e99b69e0c4b26a7c02d80bbfaffeb571.
- No validado: estos cambios no se han compilado ni ejecutado en el SHA actual. No cambian el estado de S1 a Validado ni cierran el gate.


## Auditoría S1 — ampliación runtime posterior al último run

Código auditado hasta el SHA 68a3f416857ef0ee721dc4e60ac727d830cc8213; no existe CI para este SHA. No existe un run de CI para este SHA; todos los commits incrementales usan [skip ci] para reservar una única validación final.

Cambios de implementación y pruebas añadidos desde la última auditoría:
- Matriz de coherencia clasificador↔runtime para conversiones entre los 25 dominios numéricos; corrección de conversiones explícitas de enteros, racionales y decimales a complejos.
- Conversiones float/decimal→Rational y float/decimal→Interval se clasifican como checked cuando NaN/Inf puede impedir la conversión; NaN→Interval y no finitos→Rational devuelven errores explícitos.
- Aritmética IEEE finita usa racionales exactos como intermediario para aplicar redondeo dirigido en add/sub/mul/div/rem/floor-div y potencias enteras acotadas. Potencia no entera con redondeo dirigido y redondeo complejo no implementado se rechazan explícitamente, no se ignoran.
- Se añadieron pruebas de redondeo dirigido F16/BF16/F32/F64, overflow/underflow, signed zero y flags de funciones trascendentales; el intérprete registra invalid, division-by-zero, overflow, underflow, inexact y subnormal donde se puede determinar.
- Prueba exhaustiva de las 65.536 combinaciones de suma I8 para checked/wrapping/saturating; pruebas de ejecución fuente→MIR de overflow y flags IEEE.
- Preflight de crecimiento BigInt/Rational y cota decimal de literales más ajustada; Interval32 cero×no acotado exacto.

Límites que impiden cerrar S1: no existe aún sintaxis fuente para seleccionar todos los campos NumericContract; operaciones complejas con redondeo dirigido y potencias flotantes no enteras con redondeo dirigido siguen explícitamente no soportadas; intervalos exp/ln/sin/cos conservan cotas amplias sound; backend Cranelift AOT no está integrado, Cargo.toml/Cargo.lock no incluyen Cranelift, no existen aflyx build/emit-obj ni ejecución ELF nativa. Estos cambios siguen sin compilarse ni ejecutarse en el SHA actual. No declarar S1 validada.


### Auditoría adicional — cuantización exacta (pendiente de validación)

- Quantized::quantize y checked_add/sub/mul/div/requantize ahora operan con Rational exacto derivado de los bits IEEE de las escalas f32; el redondeo y la saturación se calculan sobre el cociente racional, no sobre un f64 intermedio.
- dot_requantize conserva exactamente el producto de escalas y el acumulador i64 antes de la cuantización de salida.
- abs/negate cuantizados usan la representación racional exacta. Se añadió una regresión donde una contribución de escala muy pequeña debe mover un empate de 2.5 a 3; la implementación f64 anterior perdía ese término.
- No validado en CI ni localmente; requiere pruebas de regresión y Clippy sobre el SHA indicado.


### Auditoría cuantizada y presentación numérica

- `NumericValue::quantize_to` ya no convierte a F64 antes de cuantizar: consume `exact_real_rational`, conserva el valor exacto de enteros, racionales y decimales, y devuelve el indicador de saturación.
- `Quantized::quantize`, aritmética, requantización, abs/negate y dot requantize trabajan con racionales exactos; las escalas f32 se reconstruyen desde sus bits IEEE.
- El intérprete incluye una prueba fuente→MIR de suma cuantizada; la regresión directa verifica que un término pequeño no se pierda antes de redondear.
- La conversión numérica a cadena ya cubre complejos, intervalos y cuantizados, además de dominios escalares.
- Estado: código y pruebas añadidos, aún no compilados ni ejecutados en el SHA indicado. El gate de CI permanece pendiente.


### Auditoría de políticas de overflow

- `OverflowMode::Trap` ya no queda silenciosamente ignorado: se aplica a operaciones y conversiones de enteros fijos, cuantizados, IEEE float/complex y Decimal; para BigInt, Rational e intervalos se rechaza como política no aplicable.
- Las conversiones explícitas a Float/Complex/Decimal detectan overflow finito y devuelven `NumericRuntimeError::Overflow` bajo Trap; IEEE infinity/NaN de entrada no se confunde con overflow nuevo.
- Se añadieron pruebas para overflow de operación F64, overflow decimal, conversiones BigInt→F32/Decimal32/C64 y rechazo de Trap en Rational/Interval.
- El trap de overflow en funciones unarias trascendentales y la selección de políticas desde sintaxis Aflyx siguen pendientes.
- Estado: implementado con pruebas nuevas, sin ejecución local/CI en el SHA actual.


### Auditoría de traps de excepciones Decimal

- `NumericContract.trap_fp_exceptions` activa también traps Decimal para inexact y underflow, además de los traps estándar de invalid, division-by-zero y overflow del contexto decimal.
- Se añadió regresión de 1/3 Decimal64 con trap de inexactitud. La política completa de flags por fuente todavía requiere sintaxis de contrato; el runtime API ya aplica el campo.
- Pendiente de ejecución: no hay CI ni build local para el SHA 31901f2.


### Auditoría de matriz de operadores

- `NumericType::supports_binary_operator` define qué operadores admite cada dominio; semantic, lowering HIR y verificadores HIR/MIR usan la misma matriz.
- `%`, `//` y `**` ya no se restringen artificialmente a enteros: se admiten en float, Decimal y Rational según runtime; `**` también en Complex e Interval. Bitwise/shifts siguen limitados a enteros. Cuantizados admiten +, -, *, /, no potencia ni remainder.
- Se añadieron pruebas semánticas para operadores float y rechazo de operadores no soportados, más ejecución fuente→HIR→MIR de `%`, `//` y `**` en Real64, Rational y Decimal64.
- Estado: integrado en los cuatro niveles, pero sin build/CI del SHA 04ca6e8.


### Auditoría de conversiones a intervalos

- Las conversiones desde valores reales finitos fuera del rango de F64 ahora producen envolventes extendidas sound `[MAX, +∞]` o `[-∞, -MAX]`, en vez de un falso punto infinito.
- Añadidas regresiones con BigInt de 1001 dígitos en ambos signos. Se mantiene el redondeo hacia fuera para valores finitos representables y subnormales.
- Estado: código y prueba añadidos; pendientes compilación y ejecución en el SHA actual.


### Auditoría de división exacta y políticas de error

- `DivisionMode::Exact` se aplica ahora a divisiones Decimal y cuantizadas: se rechaza una requantización no exacta con `InexactDivision`; enteros y racionales mantienen su enforcement existente.
- `QuantizationResult` expone `inexact` además de `saturated`; la inexactitud se calcula antes del redondeo mediante el denominador racional exacto, no por comparación F64.
- `NumericContract` rechaza cotas absolutas/relativas sobre intervalos mientras no exista una semántica sound para ellas; evita aceptar una política que el runtime no puede evaluar.
- Los traps FP se admiten también cuando el tipo de resultado se convierte a Float/Complex/Decimal, no solo cuando la acumulación es FP.
- Pruebas nuevas para divisiones exactas Decimal/quantized, flags de cuantización y políticas de error no aplicables. Sin build/CI del SHA 36382f3.


### Cobertura de dominios avanzados y enforcement de políticas

- La prueba fuente→HIR→MIR→runtime cubre ahora multiplicación y potencia compleja, potencia intervalar, operaciones `%`/`//`/`**` en float, Rational y Decimal, y suma cuantizada.
- `trap_fp_exceptions` y `OverflowMode::Trap` se rechazan cuando la combinación acumulación→resultado no permite aplicar esas señales sin ocultarlas; no se acepta una política que el runtime no pueda cumplir.
- Estado: pruebas y validadores añadidos; pendientes compilación, ejecución y CI para el SHA 68a3f41.
