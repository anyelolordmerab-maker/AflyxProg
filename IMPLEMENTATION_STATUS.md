# Aflyx — Estado de implementación

Un descriptor de tipo, una operación MIR o una prueba aislada no implican que exista una capacidad ejecutable de extremo a extremo.

## S1 — fundamentos numéricos y contratos

**Estado: EN CURSO — no declarar cerrada hasta cumplir todos los criterios de aceptación de esta sección.**

S1 incluye el modelo numérico completo desde los literales y tipos fuente hasta la ejecución y verificación de operaciones numéricas. No se limita a semantic/HIR/MIR.

| Área | Estado observado en HEAD | Criterio obligatorio para cerrar S1 |
|---|---|---|
| Catálogo numérico y contratos | Parcialmente implementado en `src/numeric.rs` | Un único catálogo normativo compartido por lexer/parser, semantic, HIR, MIR, runtime y backend; políticas consumidas realmente por las operaciones |
| Enteros fijos | Frontend/HIR/MIR | Aritmética ejecutable para I/U8/16/32/64/128, overflow checked/wrapping/saturating/trap explícito, división y shifts definidos, conversiones y límites |
| BigInt | Literales y lowering experimental | Implementación arbitraria ejecutable, parseo radix/decimal, operaciones, división, resto, comparación, bitwise, conversiones, límites de recursos y pruebas diferenciales |
| Racionales | Tipado/lowering; `math::Rational` está limitado a i128/u128 | Numerador/denominador arbitrarios, normalización, operaciones exactas, comparación, división por cero y conversiones redondeadas explícitas |
| Decimal32/64 | Sufijos y lowering; runtime pendiente | Semántica decimal conforme a IEEE 754/general decimal arithmetic: precisión y exponentes del formato, contexto, modos de redondeo, valores especiales, señales/trampas, conversiones exactas y pruebas de conformidad |
| IEEE-754 F16/BF16/F32/F64 | F32/F64 parcialmente tipados; runtime parcial | Operaciones, conversiones, NaN, infinitos, signed zero, subnormales, overflow/underflow, excepciones y reglas de optimización definidas; F16/BF16 incluidos |
| Complejos C64/C128 | Constructores tipados | Suma, resta, multiplicación, división estable, comparación de igualdad, funciones elementales base, casos especiales y conversiones |
| Intervalos | Constructores y chequeo estático limitado | Operaciones con redondeo dirigido hacia fuera, división si el divisor excluye cero, conjuntos/intervalos vacíos, decoraciones/estado, funciones elementales soportadas y garantías de inclusión |
| Cuantizados QInt4/QInt8/QUInt8 | Constructores con parámetros constantes | Representación ejecutable con escala/zero-point, cuantizar/decuantizar, saturación, operaciones, acumulación ampliada, overflow y kernels de referencia CPU |
| Promociones y conversiones | Catálogo y clasificación parcial | Cada conversión debe ejecutarse; distinguir exacta, checked, redondeada, con pérdida potencial e imposible; nunca truncar silenciosamente |
| Precisión y error | Descriptores de contrato | Precisión de almacenamiento/acumulación/salida, tolerancias absolutas/relativas, propagación y distinción entre estimación y cota certificada |
| Contratos numéricos | Metadatos HIR/MIR y VCs conservadoras | Overflow, finitud, división por cero, rango, precisión y cotas deben generar checks/obligaciones correctas; ninguna política declarada puede ser ignorada |
| Checker | SAT proposicional y análisis abstractos parciales | Teorías aritméticas conectadas de forma sound; SAT/UNSAT/UNKNOWN con límites explícitos; UNKNOWN no autoriza optimizaciones; bucles con invariantes/obligaciones o rechazo conservador |
| Runtime/MIR | Se añadió un intérprete MIR acotado (`src/mir/execute.rs`): valida MIR, ejecuta SSA/CFG, llamadas, contratos y despacha operaciones numéricas; CLI `run` conectado. **Aún sin build/tests verificados.** | Validar compilación, ejecución de todos los dominios, límites, contratos, errores y ejecución fuente→MIR→runtime; completar operaciones/capacidades que fallen en pruebas |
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
- En el HEAD auditado no había intérprete MIR integrado. En la rama de trabajo posterior se añadió un intérprete acotado y su conexión CLI; hasta que el SHA actual pase build/tests, debe tratarse como **experimental/no validado**, no como capacidad disponible.
- Los runs históricos validan exclusivamente sus SHA y no demuestran la corrección del intérprete añadido después.

## Otras áreas

Los módulos científicos, simbólicos, unidades, autodiferenciación, estadísticas y formas tensoriales tienen estados propios y no se consideran runtime completo por existir como módulos. Su integración científica más amplia permanece separada de S1, salvo que una funcionalidad sea necesaria para completar un dominio numérico incluido arriba.
