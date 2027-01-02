# B01 — Investigación técnica y plan de cierre del frontend

**Rama de trabajo:** `work/b01-frontend-completion`  
**Base auditada:** `e5df21c55e7895fe74f2114f017fe9b9ead47c8d`  
**Estado:** investigación de diseño; no implica que los componentes descritos estén implementados ni validados.  
**Autoridad de alcance y estado:** [ROADMAP_MASTER.md](ROADMAP_MASTER.md).

Este documento traduce referencias primarias de Unicode y arquitecturas de compiladores a decisiones y entregables verificables para B01. No sustituye la especificación normativa B01.1 ni el registro de implementación B01.

## 1. Hallazgos de investigación

### 1.1 Separar lexing, parsing y lowering

El diseño de rustc separa el lexer, el parser y el AST; los spans conectan nodos con el texto fuente. El lowering posterior transforma el AST a HIR, donde se formalizan construcciones y se habilita el análisis semántico. Aflyx debe mantener esa separación: el lexer no decide semántica; el parser no resuelve tipos; el formatter no debe reconstruir el código desde HIR.

Referencias:
- Rust Compiler Development Guide, [Lexing and parsing](https://rustc-dev-guide.rust-lang.org/the-parser.html).
- Rust Compiler Development Guide, [Compiler overview](https://rustc-dev-guide.rust-lang.org/overview.html).

### 1.2 Unicode: perfil explícito y versionado

La regla recomendada para identificadores de programación es usar `XID_Start` y `XID_Continue`, con un perfil del lenguaje documentado. Aflyx conserva identidad sensible a mayúsculas y compara identificadores después de NFC; no debe aplicar NFKC silenciosamente porque puede colapsar distinciones de compatibilidad que el lenguaje no ha decidido eliminar.

La versión Unicode debe ser una decisión reproducible que cubra conjuntamente:
- propiedades XID;
- normalización NFC;
- propiedades de scripts y Script_Extensions;
- datos de confusables y estado/tipo de identificador de UTS #39;
- segmentación de grafemas UAX #29;
- anchura terminal, con política explícita para caracteres ambiguos y tab stops.

No basta con fijar una versión de una dependencia si otras dependencias cargan tablas Unicode de versiones diferentes. El cierre exige identificar la versión efectiva de cada tabla y verificarla en CI.

Referencias:
- [UAX #31, revisión 44 — Unicode 17](https://www.unicode.org/reports/tr31/tr31-44.html).
- [UAX #15 — Unicode Normalization Forms](https://www.unicode.org/reports/tr15/).
- [UAX #29 — Unicode Text Segmentation](https://www.unicode.org/reports/tr29/).
- [UTS #39 — Unicode Security Mechanisms](https://www.unicode.org/reports/tr39/).
- [UTS #55 — Unicode Source Code Handling](https://www.unicode.org/reports/tr55/).

### 1.3 Seguridad de identificadores sin falsos positivos globales

UTS #39 aporta datos y algoritmos para skeletons de confusables, scripts y restricciones. La detección de mixed-script no debe implementarse como prohibición ciega de todo identificador con más de un script: Common e Inherited y las combinaciones legítimas requieren resolución contextual. Aflyx debe separar:
1. validez léxica XID;
2. identidad canónica NFC;
3. advertencias de seguridad (confusable, mixed-script, default-ignorable);
4. política configurable de severidad para proyecto/editor/CI.

Los skeletons y diagnósticos deben registrar la versión UTS #39. Al actualizar tablas, se deben regenerar snapshots y revisar cambios de resultados, porque los datos de confusables pueden cambiar entre versiones.

### 1.4 Parser resiliente y sintaxis recuperable

rust-analyzer adopta un parser que no falla globalmente: devuelve árbol más errores, conserva tokens/trivia y representa regiones inválidas con nodos de error. Esta arquitectura permite que editor, formatter y herramientas continúen trabajando sobre archivos incompletos.

Para Aflyx, el objetivo es un CST lossless y semánticamente neutral, seguido por una vista AST tipada:
- conservar todos los tokens, comentarios, espacios y spans;
- insertar nodos ausentes/error sin inventar texto fuente;
- sincronizar recuperación en límites definidos por la gramática (separadores, cierre de bloque, declaración siguiente);
- limitar profundidad, cantidad de nodos, tokens, diagnósticos y memoria;
- mantener determinismo y progreso: cada recuperación consume entrada o termina.

La gramática debe ser fuente única de precedencia, asociatividad y producciones. Cada token reconocido debe clasificarse como aceptado, reservado o inválido; reconocer un operador no lo habilita por accidente.

Referencia:
- rust-analyzer, [Syntax design](https://github.com/rust-lang/rust-analyzer/blob/master/docs/book/src/contributing/syntax.md).
- rust-analyzer, [Architecture](https://rust-analyzer.github.io/book/contributing/architecture.html).

### 1.5 Diagnósticos

El modelo de rustc muestra por qué un diagnóstico útil necesita severidad, código estable, span principal, labels secundarios, notas y ayudas. Aflyx ya tiene una base estructurada, pero B01 debe terminar la migración del pipeline: lexer, parser, parser de programas, SourceMap y CLI deben producir/consumir el mismo tipo fuente de diagnóstico. Los spans secundarios entre archivos requieren identidad FileId, no offsets desnudos.

Referencia:
- Rust Compiler Development Guide, [Errors and lints](https://rustc-dev-guide.rust-lang.org/diagnostics.html).

### 1.6 Formatter

El formatter debe operar sobre sintaxis aceptada y preservar comentarios/directivas/trivia relevantes. Para código válido, el objetivo es una salida canónica determinista e idempotente: `format(format(source)) == format(source)`. Para código inválido, debe conservar texto y errores de forma segura, o rechazar el formateo con diagnóstico sin destruir contenido.

No se debe construir el formatter concatenando fragmentos del AST semántico: eso pierde comentarios, paréntesis deliberados, separadores y regiones no parseadas. La estrategia recomendada es CST/trivia + reglas de impresión por nodo, con ancho de línea, indentación y estilo explícitos.

### 1.7 Fuzzing y corpus

Las pruebas deterministas/property-based forman parte de la suite normal. El fuzzing guiado por cobertura debe ser una capa adicional con corpus semilla versionado, casos minimizados y reproducción de cada fallo como regresión. `cargo-fuzz` usa libFuzzer y normalmente requiere nightly y soporte LLVM; por tanto, no debe convertirse en dependencia obligatoria de cada PR ni bloquear Android/Bionic.

Referencias:
- [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz).
- [LLVM libFuzzer](https://llvm.org/docs/LibFuzzer.html).


### 1.8 Hallazgos adicionales: CST y seguridad de identificadores (auditoría 2027-01-02)

La documentación de arquitectura de rust-analyzer confirma tres propiedades relevantes para el CST de Aflyx: árbol lossless, ausencia de semántica en la capa sintáctica y recuperación que conserva fragmentos erróneos en vez de abortar el parseo. Su pipeline separa además el flujo de eventos del almacenamiento del árbol. El CST de delimitadores añadido a Aflyx es sólo una primera capa estructural y no alcanza todavía esas propiedades a nivel de gramática; no debe confundirse con el objetivo final.

UTS #39 versión 18.0.0 (revisión 34, 2026-08-27) define el algoritmo de confusables a partir de datos versionados y advierte que los skeletons no son identificadores de visualización ni valores estables entre versiones. Para identificadores de lenguajes de programación recomienda considerar confusabilidad bidi LTR/RTL/FS, y advierte que mixed-script no debe reducirse a una prohibición simplista: las reglas pueden producir falsos positivos. Por ello, Aflyx no implementará un mapa artesanal parcial ni comparará skeletons construidos con NFKC genérico. La implementación debe consumir los datos Unicode oficiales de una versión fijada, seguir el algoritmo normativo y producir advertencias configurables con evidencia reproducible.

**Consecuencia de compatibilidad:** el lockfile actual fija versiones de crates Unicode, pero eso por sí solo no demuestra que XID, NFC, segmentación, anchura y seguridad utilicen la misma versión Unicode. B01.2/B01.3 siguen abiertos hasta registrar y verificar la versión de datos efectiva de cada dependencia, o hasta reemplazarla por tablas generadas y versionadas bajo una política común.

Fuentes:
- Unicode UTS #39, revisión 34 / Unicode 18.0.0: https://www.unicode.org/reports/tr39/tr39-34.html
- rust-analyzer, Syntax design: https://github.com/rust-lang/rust-analyzer/blob/master/docs/book/src/contributing/syntax.md
- rust-analyzer, Architecture: https://rust-analyzer.github.io/book/contributing/architecture.html


### 1.9 Evaluación de implementación UTS #39 en Rust

Se integró `unicode-security` 0.1.4, con API para `skeleton`, `GeneralSecurityProfile`, `MixedScript` y `UNICODE_VERSION`. Se fijó también `unicode-script` 0.5.9. La API evita un mapa artesanal de confusables. La compatibilidad Android ARM64/Bionic sigue sujeta a la validación consolidada final.

**Decisión implementada:** la política es consultiva y no reescribe ni rechaza automáticamente identificadores. Se detectan caracteres restringidos conocidos, mezcla de scripts y cambios del skeleton respecto de NFD. Los caracteres sin clasificación en la tabla de seguridad no se declaran restringidos: se evita confundir “desconocido por esta versión” con “prohibido”. El skeleton es sólo una clave temporal de comparación, nunca identidad, normalización, ni texto mostrado al usuario. Las versiones exactas de cada tabla se exponen en `src/unicode_data.rs`: UTS #39 18.0.0, Script_Extensions 18.0.0, normalización 18.0.0, segmentación 18.0.0, XID 18.0.0 y anchura 18.0.0. Esta matriz de versiones es deliberada y visible; no se presenta como un conjunto homogéneo.

Fuentes:
- `unicode-security` 0.1.4, API y versión Unicode: https://docs.rs/crate/unicode-security/0.1.4
- `skeleton` UTS #39: https://docs.rs/unicode-security/0.1.4/unicode_security/confusable_detection/fn.skeleton.html
- `GeneralSecurityProfile`: https://docs.rs/unicode-security/0.1.4/unicode_security/general_security_profile/trait.GeneralSecurityProfile.html
- `MixedScript`: https://docs.rs/unicode-security/0.1.4/unicode_security/mixed_script/trait.MixedScript.html


### 1.10 CST gramatical, parser y formatter: criterios de aceptación

La guía de rust-analyzer define un árbol sintáctico lossless como identidad texto→árbol→texto, con trivia explícita, nodos con rangos, acceso padre/hijos y recuperación best-effort incluso ante entradas inválidas. Su arquitectura separa parser, árbol genérico y AST tipado; la proyección AST que ahora expone Aflyx es una capa de transición, no sustituye un árbol gramatical independiente. El siguiente paso arquitectónico debe hacer que el parser emita eventos/nodos gramaticales directamente, y que el AST se derive de ellos o comparta los spans sin convertirse en la fuente de verdad sintáctica.

El Rust Compiler Development Guide recomienda que los spans estén ligados a SourceMap y que diagnósticos tipados incorporen labels, notes y suggestions. Aflyx ya dispone de estas primitivas; el cierre exige migrar emisores reales del lexer/parser, no sólo adaptar los errores en una envoltura.

El formatter de Aflyx adopta una política conservadora inicial: nunca formatea si el parser rechaza el archivo; preserva strings, comentarios y spelling; normaliza terminadores, sangría y espacios de tokens; y comprueba que la salida vuelva a parsear. No reubica comentarios de bloque ni reimprime AST. Para cerrar B01.6, debe añadirse cobertura golden para cada producción admitida y demostrarse idempotencia sobre el corpus completo.

Fuentes primarias:
- rust-analyzer, Syntax trees and parser design: https://rust-analyzer.github.io/book/contributing/syntax.html
- rust-analyzer, Architecture invariants: https://rust-analyzer.github.io/book/contributing/architecture.html
- Rust Compiler Development Guide, diagnostics and SourceMap: https://rustc-dev-guide.rust-lang.org/diagnostics.html
- rustfmt configuration model (width, tabs, newline policy): https://rust-lang.github.io/rustfmt/


### 1.11 Integración UTS #39 y versionado explícito de tablas

La rama incorpora `unicode-security = 0.1.4` y `unicode-script = 0.5.9`, con versiones fijadas en Cargo.toml y Cargo.lock. `src/unicode_security.rs` (módulo público `identifier_security`) expone el análisis consultivo, spans UTF-8, skeleton y política ASCII opcional. `src/unicode_data.rs` publica las versiones de XID, normalización, segmentación, anchura, Script_Extensions y UTS #39 para que no se confundan las distintas tablas. UTS #39, Script_Extensions, normalización, segmentación, XID y anchura visual utilizan tablas Unicode 18.0.0, fijadas y verificadas por `src/unicode_data.rs`. Las advertencias de scripts mixtos son señales de revisión, no errores de compilación: combinaciones legítimas pueden existir.

La versión 0.1.4 se fijó después de verificar su checksum, dependencias y tablas Unicode 18.0.0 contra el índice oficial de crates.io. La compatibilidad Android ARM64/Bionic queda pendiente de la validación consolidada final. La compatibilidad de compilación de la dependencia en Bionic queda pendiente de la validación consolidada, no de una suposición basada en que el crate sea `no_std`.

Fuentes:
- unicode-security 0.1.4, API y dependencias: https://docs.rs/crate/unicode-security/0.1.4
- UTS #39 security tables version: https://docs.rs/unicode-security/latest/unicode_security/constant.UNICODE_VERSION.html
- unicode-script 0.5.9 version constant: https://docs.rs/unicode-script/0.5.9/unicode_script/constant.UNICODE_VERSION.html
- Unicode 18.0.0: https://www.unicode.org/versions/Unicode18.0.0/

## 2. Decisiones de arquitectura para B01

1. Mantener el núcleo Aflyx en Rust seguro; no introducir `unsafe` propio.
2. Mantener spans UTF-8 por bytes como coordenada canónica; convertir a escalar, UTF-16 y display column sólo en fronteras.
3. Definir un `UnicodeProfile` central versionado y evitar que cada módulo elija su versión Unicode.
4. Mantener NFC para identidad de identificadores y UTS #39 como análisis de seguridad contextual, no como normalización de identidad.
5. Separar CST lossless, AST semánticamente neutral y lowering posterior a HIR.
6. Centralizar precedencia/associatividad y generar pruebas de cada par de operadores adyacentes.
7. Definir sincronización de parser por categorías gramaticales; evitar recuperación genérica que consuma hasta EOF.
8. Migrar todos los diagnósticos a `SourceDiagnostic` con `FileId` y labels con identidad de archivo.
9. Implementar formatter sobre CST y exigir idempotencia, conservación de comentarios y estabilidad de errores.
10. Mantener fuzzing nocturno/manual o en job dedicado; no duplicar el coste de cada validación de aceptación.

## 3. Orden de ejecución y gates de cierre

| Orden | Subbloque | Entregables de implementación | Gate de aceptación |
|---|---|---|---|
| 1 | B01.2 SourceMap/Unicode | Perfil Unicode versionado, coordenadas y renderers unificados | Golden multilingüe; spans válidos; CR/LF; graphemes, tabs, CJK, ZWJ y flags |
| 2 | B01.3 Lexer | Tabla token/gramática, escapes y subspans, UTS #39, límites | Corpus léxico; progreso/EOF; propiedades; confusables y mixed-script |
| 3 | B01.4 CST/AST/parser | Todas las producciones normativas, árboles lossless, recuperación | Golden CST/AST; errores múltiples; precedencia/associatividad exhaustivas |
| 4 | B01.5 Diagnósticos | Migración completa a FileId/FileSpan, labels multiarchivo | Golden CLI/JSON; orden/deduplicación; fixits y spans |
| 5 | B01.6 Formatter | Impresor canónico CST, configuración estable | Idempotencia, preservación de comentarios, parse-format-parse |
| 6 | B01.7 Hardening | Property tests, fuzz targets, corpus persistente minimizado | Reproducción determinista, límites de recursos, cero panic/loop en corpus |
| 7 | B01.8 Integración | CLI/editor/gramática/docs coherentes | Ninguna sintaxis anunciada sin parseo/lowering real; inventario cerrado |

No declarar B01 completo hasta integrar todos los gates obligatorios en un candidato único y validarlo en un SHA exacto.

## 4. Diseño de la validación final optimizada

La validación final debe ser una sola ejecución sobre un SHA inmutable y ejecutar trabajos independientes en paralelo sólo cuando no compitan por recursos excesivos:
- Linux: formato, Clippy estricto, compilación de targets de prueba, suite completa sin fail-fast, build release, smoke de CLI/formatter/parser y diff check.
- Android: `aarch64-linux-android` cross-check Bionic.
- Artefactos: binario Linux, informes de pruebas, SHA probado y resumen por gate.
- Fuzzing: corpus de regresión determinista dentro de CI; fuzzing prolongado separado y no obligatorio para cada cambio.

Optimización concreta a evaluar antes de abrir el gate:
- evitar recompilar targets redundantes entre Clippy, build de tests y test cuando Cargo ya puede reutilizar artefactos;
- usar cachés separadas y correctamente versionadas por target/toolchain/lockfile;
- no compilar Android más de una vez;
- mantener sólo jobs necesarios, sin matrices redundantes;
- no usar `cancel-in-progress` para cancelar una validación consolidada;
- no ejecutar workflows por pushes intermedios durante B01.

La configuración actual de CI contiene una comprobación de whitespace que falló en el run #1065 por un espacio final en `docs/20_B01_1_LANGUAGE_DESIGN.md`; esa corrección pertenece a la rama documental correspondiente y no se debe atribuir a B01 ni alterar PR protegidas desde la rama de implementación.

## 5. Criterio de honestidad del producto

B01 sólo completa el frontend. Un lenguaje que genera ejecutables requiere además tipos/HIR/MIR verificadas, lowering, backend/ABI/relocations, runtime, linker, biblioteca estándar, CLI build/run y pruebas de ejecución en targets declarados. La validación Android por cross-compilation no demuestra que un ejecutable Aflyx corra nativamente en Termux/Bionic.



## Integración de códigos diagnósticos en el pipeline

La migración se hace de forma incremental y sin romper los spans UTF-8 existentes: `Diagnostic` conserva mensaje/span y lleva un código opcional; lexer, parser y layout asignan códigos en origen; el adaptador CST los convierte a `StructuredDiagnostic` con `FileId`; la CLI convierte los diagnósticos semánticos legacy a categorías estables SEM/TYP/FLOW/EFF/NUM y usa el mismo renderer basado en `SourceMap`. No se mantiene un renderer CLI paralelo. El código de compatibilidad `from_tokens` queda reservado a callers antiguos; entradas no confiables deben usar `from_tokens_checked`, que valida spans y el EOF único/final antes de aceptar el stream.
