# Aflyx — Estado de implementación

Un descriptor de tipo no implica runtime ni disponibilidad en programas fuente.

| Área | Estado | Evidencia / límite |
|---|---|---|
| Modelo numérico común | Implementado (catálogo y contratos) | src/numeric.rs; pruebas de dominios, promociones, conversiones y contratos |
| Literales enteros radix/separadores | Implementado | numeric::parse_integer_literal compartido por semantic y HIR |
| Enteros fijos en frontend | Implementado | Entero8/16/32/64/128 y Natural conectados a Semantic/HIR/MIR |
| BigInt | Experimental | EnteroArbitrario en firmas y HIR/MIR; literales arbitrarios con contexto explícito y +, -, *, / tipados/bajados; runtime pendiente |
| Racionales | Experimental | Racional(numerador, denominador) exacto tipado/bajado; +, -, *, / tipados; math::Rational exacto en Rust; runtime pendiente |
| Decimales | Especificado | Decimal32/64; +, -, *, / tipados; casts explícitos desde Real64 con redondeo; literales nativos/runtime pendientes |
| IEEE-754 fuente | Experimental | Real32/Real64 admiten literales decimales/científicos; +, -, *, /, comparaciones y casts tipados; Real16/BFloat16 y runtime pendientes |
| Complejos | Experimental | Complejo64/128; +, -, *, / y negación tipados; embedding explícito Real→Complejo; literales de dos componentes/runtime pendientes |
| Intervalos | Especificado | Intervalo32/64; +, -, *, / y negación tipados; cast escalar a intervalo puntual; literales de extremos/ejecución certificada pendientes |
| Cuantizados | Especificado | Tipos CuantizadoInt4/Int8/Natural8 en firmas y HIR/MIR; aritmética rechazada hasta definir escala/zero-point y kernels |
| Promoción científica | Implementado | science::NumericType delega en catálogo común; mezclas inseguras rechazan |
| Contratos de precisión/overflow | Parcial | NumericContract incluye rango, acumulación, redondeo, división, finitud y cotas racionales; HIR/MIR derivan defaults, sin cláusulas fuente personalizadas |
| Checker de tipos numéricos | Parcial | Propaga promociones seguras en semantic/HIR/MIR; admite casts Tipo(valor) clasificados; rechaza conversiones no soportadas y aritmética cuantizada |
| Checker de contratos numéricos | Parcial | NumericContract valida rango y políticas; aún no se adjunta a cláusulas fuente |
| Pruebas diferenciales/property-based | Parcial | Promoción entera exhaustiva, racionales contra referencia, widening/suma IEEE-754, literales reales, casts y aritmética tipada bajada a MIR; otros dominios pendientes |
| Runtime numérico | Pendiente | No hay lowering de estos dominios a runtime/backend |
| Android Termux/Bionic nativo | Pendiente de validación | CI cross-check no equivale a ejecución nativa dentro de Termux |

Validación: pendiente del CI único sobre el SHA final de PR #11. No marcar como Validado hasta que ese run pase.