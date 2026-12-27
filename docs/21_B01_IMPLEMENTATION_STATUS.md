# B01 — Registro de implementación del frontend

**Rama:** `work/b01-frontend-completion`  
**Base técnica:** HEAD validado del PR #17, `f9185024dbfc475908b82f8a218ce6101185ed70`.  
**Estado global:** B01 sigue PARCIAL. Este documento registra cambios de implementación y no sustituye la especificación normativa B01.1.

## B01.2 — Modelo de fuentes y coordenadas

### Implementado en esta iteración
- El índice de líneas reconoce LF, CRLF y CR aislado.
- El lexer emite un único token Newline para LF, CRLF y CR aislado; los comentarios terminan en cualquiera de ellos y las cadenas rechazan terminadores crudos.
- CRLF cuenta como un único terminador lógico.
- El contenido fuente y los spans UTF-8 permanecen sin normalización ni reescritura.
- Se añadió cobertura de regresión para archivos con terminadores mixtos y línea final vacía.

### Ya existente en la base PR #17
- `FileId`, `FileSpan`, `SourceFile` y `SourceMap`.
- Spans por bytes UTF-8 y rechazo de offsets que no caen en límites de escalar.
- Conversión centralizada a columnas byte, escalar, UTF-16, grafema extendido y columna visual de terminal.
- Anchura visual basada en grafemas y tablas Unicode, con tab stop configurable; el valor por defecto es cuatro columnas.
- La expansión de tabs, la medición de anchura y el posicionamiento del caret comparten una única implementación en SourceFile.
- La CLI y el renderer de diagnósticos estructurados utilizan esa misma política; el ancho ambiguo Unicode sigue la tabla predeterminada de unicode-width y no pretende modelar las preferencias particulares de cada emulador de terminal.
- El renderer de diagnósticos estructurados y la CLI comparten el cálculo de anchura visual.
- Acceso seguro a líneas, slices y clamp de spans.

### Pendiente para cerrar B01.2
- Exponer la política de tabulación/anchura como configuración de proyecto y de cliente LSP, no sólo como parámetro de API.
- Pruebas golden multilingües adicionales y validación del comportamiento de secuencias emoji complejas y terminales con distintas políticas de anchura.
- Versión Unicode explícita y coherente entre propiedades XID, normalización, segmentación y anchura.
- Pruebas golden multilingües para combining marks, emoji ZWJ, flags, CJK, tabs y CR/LF.
- Integración de la coordenada visual en todos los renderers de diagnósticos; no basta con el renderer CLI.

## B01.3 — Lexer

### Implementado en esta iteración
- Los comentarios se recorren carácter por carácter en vez de saltarse como un bloque opaco.
- Los controles invisibles/bidireccionales prohibidos, incluidos ZWNJ/ZWJ, generan diagnóstico localizado también dentro de comentarios.
- El texto Unicode ordinario de comentarios continúa permitido.
- Se añadieron pruebas para bidi override, isolates, ZWJ/ZWNJ y comentarios Unicode normales.

### Pendiente para cerrar B01.3
- Aplicar un perfil UTS #39 versionado: skeletons de confusables, detección de mixed-script y restricción contextual.
- Fijar y exponer la versión Unicode exacta de las tablas XID/NFC/seguridad.
- Preservar spelling raw, valor cocinado y subspans de escapes en la estructura de tokens.
- Auditar todas las clases de formato/default-ignorable y comentarios multilínea cuando se definan.
- Corpus léxico completo, pruebas property/fuzz y verificación de progreso/span/EOF bajo entradas adversarias.
- Alinear tokens con gramática y parser: reconocer un token no implica que la sintaxis esté soportada.

## B01.5 — Diagnósticos

**Estado:** PARCIAL. La base PR #17 aporta códigos, severidad, labels, notes, help, sugerencias y orden determinista. Falta integrar SourceMap y coordenadas visuales/grapheme-aware en todos los caminos de CLI/IDE/JSON, migrar diagnósticos legacy y añadir snapshots golden multilingües.

## Política de validación durante B01

- No ejecutar builds, tests, benchmarks ni workflows durante la implementación de subbloques.
- La revisión de código y documentación se realiza estáticamente sobre GitHub.
- La validación ejecutable se reserva para una única ejecución consolidada cuando B01.1–B01.7 estén integrados y el candidato B01 esté completo.
- No se declara cerrado ningún subbloque sólo por añadir estructuras o tests; el cierre exige revisar su contrato completo y sus brechas.

## Referencias normativas y técnicas

- Unicode UAX #31 — Unicode Identifier and Pattern Syntax: https://www.unicode.org/reports/tr31/
- Unicode UTS #39 — Unicode Security Mechanisms: https://www.unicode.org/reports/tr39/
- Unicode UAX #29 — Unicode Text Segmentation: https://www.unicode.org/reports/tr29/
- Rust compiler diagnostics architecture: https://rustc-dev-guide.rust-lang.org/diagnostics.html

