# Aflyx — Estado de implementación

Un descriptor de tipo no implica runtime ni disponibilidad en programas fuente.

| Área | Estado | Evidencia / límite |
|---|---|---|
| Modelo numérico común | Implementado (catálogo y contratos) | src/numeric.rs; pruebas de dominios, promociones, conversiones y contratos |
| Literales enteros radix/separadores | Implementado | numeric::parse_integer_literal compartido por semantic y HIR |
| Enteros fijos en frontend | Implementado | Entero8/16/32/64/128 y Natural conectados a Semantic/HIR/MIR |
| BigInt | Experimental | EnteroArbitrario en firmas y HIR/MIR; literales, runtime y aritmética pendientes |
| Racionales | Experimental | Racional en firmas y HIR/MIR; math::Rational exacto en Rust; expresiones/operaciones pendientes |
| Decimales | Especificado | Decimal32/64 reconocidos en firmas y HIR/MIR; literales/aritmética/runtime pendientes |
| IEEE-754 fuente | Experimental | Real16/BFloat16/Real32/Real64 reconocidos en firmas y HIR/MIR; literales/operaciones/runtime pendientes |
| Complejos | Experimental | Tipos Complejo64/128 reconocidos en firmas y HIR/MIR; operaciones/runtime pendientes |
| Intervalos | Especificado | Tipos Intervalo32/64 reconocidos en firmas y HIR/MIR; contrato dirigido; aritmética certificada/runtime pendientes |
| Cuantizados | Especificado | Tipos CuantizadoInt4/Int8/Natural8 en firmas y HIR/MIR; escala, zero-point y kernels pendientes |
| Promoción científica | Implementado | science::NumericType delega en catálogo común; mezclas inseguras rechazan |
| Contratos de precisión/overflow | Implementado (modelo) | NumericContract incluye rango, acumulación, redondeo, división, finitud y cotas racionales; aún no se adjunta automáticamente a funciones fuente |
| Checker de tipos numéricos | Parcial | Conserva dominios en firmas, declaraciones, retornos y HIR/MIR; rechaza aritmética sin semántica ejecutable |
| Checker de contratos numéricos | Parcial | NumericContract valida rango y políticas; aún no se adjunta a cláusulas fuente |
| Pruebas diferenciales/property-based | Parcial | Promoción entera exhaustiva por tipos, propiedades racionales contra referencia y widening y suma IEEE-754; otros dominios pendientes |
| Runtime numérico | Pendiente | No hay lowering de estos dominios a runtime/backend |
| Android Termux/Bionic nativo | Pendiente de validación | CI cross-check no equivale a ejecución nativa dentro de Termux |

Validación: pendiente del CI único sobre el SHA final de PR #11. No marcar como Validado hasta que ese run pase.