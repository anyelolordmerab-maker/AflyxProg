# Dominio abstracto de congruencias enteras

## Representación

Una congruencia representa el conjunto:

`{ r + k·m | k ∈ ℤ }`

con residuo normalizado y módulo no negativo:

- `m = 0`: constante exacta `r`.
- `m = 1`: TOP, todos los enteros.
- `m > 1`: todos los enteros con el mismo residuo módulo `m`.

El dominio complementa los intervalos: puede expresar paridad, múltiplos y residuos aunque no conozca límites superiores o inferiores.

## Operaciones

- **Join:** `gcd(m₁, m₂, |r₁-r₂|)`.
- **Suma/resta:** el residuo es la suma/resta de residuos y el módulo es `gcd(m₁,m₂)`.
- **Multiplicación:** para `(a + mℤ)(b + nℤ)`, el subgrupo de diferencias está generado por `a·n`, `b·m` y `m·n`; el módulo resultante es el máximo común divisor de esos generadores.

La implementación utiliza operaciones comprobadas de `i128`. Si una operación interna desborda, devuelve TOP. Esto pierde precisión, pero no introduce una conclusión más fuerte que la justificada.

## Límites deliberados

Esta entrega es un dominio abstracto independiente. No está conectado al CFG/HIR, no refina condiciones del programa, no genera verification conditions y no demuestra contratos. La integración futura debe combinarlo con intervalos mediante un producto abstracto y demostrar soundness frente a la semántica de enteros de Aflyx, incluidos los límites de cada tipo fijo.

Las pruebas actuales son regresiones unitarias y comprobaciones de inclusión sobre rangos finitos; no constituyen una prueba matemática formal del código del dominio.
