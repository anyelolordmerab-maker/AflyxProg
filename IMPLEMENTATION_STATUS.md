# Aflyx — Estado de implementación

Un descriptor de tipo no implica runtime ni disponibilidad en programas fuente.

| Área | Estado | Evidencia / límite |
|---|---|---|
| Modelo numérico común | Implementado (catálogo y contratos) | src/numeric.rs; pruebas de dominios, promociones, conversiones y contratos |
| Literales enteros radix/separadores | Implementado | numeric::parse_integer_literal compartido por semantic y HIR |
| Enteros fijos en frontend | Implementado | Entero8/16/32/64/128 y Natural conectados a Semantic/HIR/MIR |
| BigInt | Experimental | EnteroArbitrario en firmas y HIR/MIR; literales arbitrarios con contexto explícito y +, -, *, / tipados/bajados; runtime pendiente |
| Racionales | Experimental | Racional(numerador, denominador) exacto tipado/bajado; +, -, *, / tipados; math::Rational exacto en Rust; runtime pendiente |
| Decimales | Experimental (frontend/HIR/MIR) | Decimal32/64 con sufijos d32/d64, casts explícitos y literales preservados en MIR; runtime, rango decimal y ejecución pendientes |
| IEEE-754 fuente | Experimental | Real32/Real64 admiten literales decimales/científicos; +, -, *, /, comparaciones y casts tipados; Real16/BFloat16 y runtime pendientes |
| Complejos | Experimental (frontend/HIR/MIR) | Complejo64/128 con constructor de dos componentes tipados; runtime y kernels aritméticos pendientes |
| Intervalos | Experimental (frontend/HIR/MIR) | Intervalo32/64 con constructor de extremos y orden estático de constantes; runtime y redondeo dirigido pendiente |
| Cuantizados | Experimental (frontend/HIR/MIR) | Constructores CuantizadoInt4/Int8/Natural8 con raw, scale y zero-point constantes y rango comprobado; aritmética y kernels pendientes |
| Promoción científica | Implementado | science::NumericType delega en catálogo común; mezclas inseguras rechazan |
| Contratos de precisión/overflow | Parcial | NumericContract incluye rango, acumulación, redondeo, división, finitud y cotas racionales; requiere/garantiza aceptan finito y abs; la prueba formal sigue limitada al VC experimental |
| Checker de tipos numéricos | Parcial | Propaga promociones seguras en semantic/HIR/MIR; admite casts Tipo(valor) clasificados; rechaza conversiones no soportadas y aritmética cuantizada |
| Checker de contratos numéricos | Parcial | Cláusulas fuente se bajan a contratos MIR; VCs acíclicas conservadoras, sin SMT aritmético general ni invariantes de bucle |
| Pruebas diferenciales/property-based | Parcial | Promoción entera exhaustiva, racionales contra referencia, IEEE-754, sufijos decimales, constructores complejos/intervalares/cuantizados y contratos fuente; runtime diferencial de estos últimos pendiente |
| Runtime numérico | Pendiente | No hay lowering de estos dominios a runtime/backend |
| Android Termux/Bionic nativo | Pendiente de validación | CI cross-check no equivale a ejecución nativa dentro de Termux |

Validación: pendiente del CI único sobre el SHA final de PR #11. No marcar como Validado hasta que ese run pase.