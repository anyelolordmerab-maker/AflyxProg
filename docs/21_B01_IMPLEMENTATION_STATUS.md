# B01 — Registro de implementación del frontend

**Rama:** `work/b01-frontend-completion`  
**Base técnica:** HEAD validado del PR #17, `f9185024dbfc475908b82f8a218ce6101185ed70`.  
**Estado global:** B01 sigue PARCIAL. Este documento registra cambios de implementación y no sustituye la especificación normativa B01.1.

**Investigación técnica y plan de cierre:** [docs/22_B01_FRONTEND_RESEARCH_AND_EXECUTION.md](22_B01_FRONTEND_RESEARCH_AND_EXECUTION.md).

## B01.1 — Diseño normativo

**Estado:** CERRADO DOCUMENTALMENTE. La especificación maestra, las decisiones arquitectónicas y la gramática normativa están registradas en `docs/00_MASTER_SPEC.md`, `docs/02_LANGUAGE_GRAMMAR.md` y los documentos enlazados desde el roadmap. Cualquier divergencia descubierta durante el parser debe resolverse actualizando primero la gramática normativa, no mediante comportamiento implícito del lexer.

## B01.2 — Modelo de fuentes y coordenadas

### Implementado en esta iteración
- El índice de líneas reconoce LF, CRLF y CR aislado.
- CRLF cuenta como un único terminador lógico.
- Se añadió cobertura de regresión para archivos con terminadores mixtos y línea final vacía.
- Se añadieron columnas de grafema extendido (UAX #29) y anchura visual de terminal, con golden cases adicionales para secuencias regionales, tonos de piel, ZWJ, keycaps y conjuncts índicos.
- La anchura visual se calcula con tablas Unicode sobre grafemas; el tab stop es configurable y por defecto usa cuatro columnas.
- La expansión de tabs, la medición de anchura y el posicionamiento del caret comparten una única implementación en SourceFile.
- La CLI y el renderer de diagnósticos estructurados comparten esa política; la anchura ambigua sigue la tabla predeterminada de unicode-width y no pretende modelar preferencias particulares de cada emulador.

### Ya existente en la base PR #17
- `FileId`, `FileSpan`, `SourceFile` y `SourceMap`.
- Spans por bytes UTF-8 y rechazo de offsets que no caen en límites de escalar.
- Conversión centralizada a columnas byte, escalar y UTF-16.
- Acceso seguro a líneas, slices y clamp de spans.

### Pendiente para cerrar B01.2
- `SourceMapConfig` expone el tab stop como configuración de proyecto y los renderers de `SourceDiagnostic` lo consumen por defecto; queda propagar la configuración de cliente LSP cuando exista ese frontend.
- Ampliar el corpus golden con más casos de scripts complejos y validar terminales que adopten políticas de anchura distintas de unicode-width.
- La versión Unicode de todas las tablas activas está fijada y comprobada en compilación como 18.0.0; ya hay goldens para combining marks, emoji ZWJ, flags, tonos de piel, keycaps, CJK, Hangul, conjuncts índicos, tabs y CR/LF.
- Integración de la coordenada visual en todos los renderers de diagnósticos de IDE/LSP/JSON; CLI y renderer estructurado ya comparten la política.

## B01.3 — Lexer

### Implementado en esta iteración
- Los comentarios se recorren carácter por carácter en vez de saltarse como un bloque opaco.
- Los controles invisibles/bidireccionales prohibidos, incluidos ZWNJ/ZWJ, generan diagnóstico localizado también dentro de comentarios.
- Los comentarios se detienen en LF, CRLF y CR aislado; los saltos de línea crudos dentro de strings se rechazan.
- Se implementaron comentarios de bloque `/* ... */` anidables, con límite de profundidad de 256 y diagnóstico localizado cuando se excede.
- Los saltos LF/CRLF/CR dentro de comentarios de bloque emiten tokens NEWLINE para conservar la separación de sentencias y el layout, sin exponer el contenido del comentario como tokens.
- Los controles invisibles/bidireccionales prohibidos se inspeccionan también dentro de comentarios de bloque; los comentarios sin cerrar producen diagnóstico en el delimitador inicial.
- Se añadieron pruebas de anidamiento, conservación de saltos, comentario sin cerrar y controles bidi dentro de comentarios de bloque (pendientes de la validación consolidada final).
- `apply_layout` y el cálculo de indentación del parser de programas reconocen los mismos tres terminadores; se añade prueba de integración para fuentes LF, CRLF, CR y terminadores mixtos.
- El texto Unicode ordinario de comentarios continúa permitido.
- Se añadieron pruebas para bidi override, isolates, ZWJ/ZWNJ y comentarios Unicode normales.

### Ampliación incorporada en esta continuación
- El lexer ahora tokeniza asignaciones compuestas aritméticas (`+=`, `-=`, `*=`, `/=`, `//=`, `%=`, `**=`), bit a bit (`&=`, `|=`, `^=`) y desplazamientos (`<<=`, `>>=`).
- Se añadieron tokens específicos para coalescencia nula (`??`), acceso opcional (`?.`) y spread (`...`), con reconocimiento maximal-munch y spans originales.
- Se añadieron pruebas de regresión para la familia de operadores compuestos y para desambiguar `..`, `..=`, decimales y `...`.
- El parser incorpora `??` como operador binario de coalescencia, con precedencia inferior a `o`/`||` y asociatividad por la derecha; se añadieron pruebas de forma del AST.
- La gramática normativa se actualizó para reflejar la precedencia real y distinguir tokens reservados de producciones aceptadas. `?.`, `...` y las asignaciones compuestas siguen sin ser sintaxis aceptada por el parser hasta integrar AST, semántica y lowering.

- Se integró `src/unicode_security.rs` (módulo `identifier_security`) con UTS #39 Unicode 18: caracteres restringidos conocidos, candidatos mixed-script confusables y skeleton; las advertencias son consultivas y no alteran el identificador original.
- El lexer separa las advertencias de seguridad de los errores léxicos fatales; `SyntaxDocument` y el CST las conservan, y las entradas file-aware las emiten como SEC0001–SEC0006 con severidad Warning y FileId. `Lexer`, `SyntaxDocument` y las entradas CST aceptan una política por proyecto; `ascii_only` y el nivel mínimo UTS #39 configurado se aplican como Error; las señales contextuales restantes siguen siendo advertencias.
- `unicode-security = 0.1.4`, `unicode-script = 0.5.9`, `unicode-segmentation = 1.14.0` y `unicode-width = 0.2.3` están fijados en Cargo.toml/Cargo.lock. Los hallazgos por identificador tienen un presupuesto configurable y un marcador explícito de truncamiento para acotar entradas adversarias. `src/unicode_data.rs` impone en compilación que XID, NFC/NFD, segmentación, anchura, Script_Extensions y UTS #39 usan Unicode 18.0.0.

### Pendiente para cerrar B01.3
- UTS #39 ya integrado como advertencias contextuales. Se añadió el caso whole-script confusable `ѕсоре` de UTS #39, además del caso mixed-script `pаypal`; la cobertura exhaustiva de `confusables.txt`, `IdentifierStatus.txt`, bidi y mixed-script para Unicode 18 sigue pendiente.
- `SyntaxToken` conserva subspans de cada escape de string y mapas cooked-byte→source-byte para texto directo y escapes (`\\n`, `\\xNN`, `\\u{...}`); los mapas cooked-byte→source-byte de strings y NFC-byte→source-grapheme de identificadores están disponibles; las transformaciones numéricas con múltiples representaciones aún deben añadir mappings propios.
- Auditar todas las clases de formato/default-ignorable y comentarios multilínea cuando se definan.
- Corpus léxico completo, pruebas property/fuzz y verificación de progreso/span/EOF bajo entradas adversarias.
- Alinear tokens con gramática y parser: reconocer un token no implica que la sintaxis esté soportada.


## B01.4 — CST/parser/AST: modelo lossless y estructura sintáctica

### Implementado en esta continuación
- Se añadió `src/syntax.rs` con `SyntaxDocument`, `SyntaxToken`, `Trivia` y `SyntaxElement`.
- El documento conserva tokens significativos y todos los intervalos intermedios de trivia directamente sobre el buffer fuente original.
- Los comentarios de línea y bloque se preservan como trivia sin duplicar ni reescribir su contenido; los saltos de línea que el lexer emite dentro de comentarios mantienen su posición y bytes originales.
- Los payloads normalizados NFC de identificadores se mantienen separados del spelling raw recuperable mediante spans.
- El constructor validado comprueba orden, límites, límites UTF-8 y solapamientos de spans; ahora emite `SYN0001` en vez de descartar silenciosamente tokens inválidos. La API compatible `from_tokens` delega en la construcción validada y el pipeline normal propaga esos diagnósticos.
- La reconstrucción exige el mismo tamaño de buffer y concatena los slices originales; por diseño, no normaliza ni reinterpreta el archivo.
- Se añadió una suite unitaria para reconstrucción exacta, comentarios anidados, directivas, CRLF/CR/LF, identificadores descompuestos, cobertura contigua de bytes, EOF único y spans de tokens malformados.
- El módulo se expone desde `lib.rs`.

### Límite explícito
La infraestructura lossless se mantiene como capa de origen del CST y formatter. Se conserva la distinción entre spelling original y payload normalizado; la reconstrucción exacta sigue siendo una operación separada del formateo.


### CST estructural y proyección gramatical

### Implementado en esta continuación
- Se añadió `src/cst.rs` y se exportó desde `lib.rs`.
- `ConcreteSyntaxTree` construye agrupaciones anidadas para paréntesis, corchetes y llaves a partir del documento lossless.
- Los nodos mantienen referencias a índices de tokens y trivia, en vez de copiar o normalizar el texto fuente.
- Los delimitadores inesperados, incompatibles y ausentes se conservan como errores explícitos con spans y delimitadores esperados/encontrados.
- La recuperación no elimina el token de cierre problemático: el árbol conserva el token y registra el error por separado.
- Se añadieron pruebas unitarias para anidamiento, fuente vacía y los tres tipos de recuperación de delimitadores.
- Se incorporó una comprobación estructural `preserves_document` que verifica que cada token y cada trivia de la entrada aparecen exactamente una vez en el árbol, incluso después de recuperar errores.
- Se expusieron `parse_concrete_syntax` y `parse_concrete_syntax_with_limits` como entradas públicas para combinar lexing, CST y diagnósticos estructurales acotados.
- Se añadió `parse_concrete_syntax_for_file`, que unifica los diagnósticos del lexer (códigos LEX específicos) y los diagnósticos CST con identidad `FileId`, deduplicación y orden determinista por archivo/span.
- La construcción limita el anidamiento del árbol a 256 niveles; al excederlo, registra E0104 y conserva los tokens restantes sin crear recursión adicional. El catálogo de errores CST se limita a 1.000 entradas; al excederlo, E0105 sustituye la última entrada para indicar truncamiento sin crecimiento ilimitado de diagnósticos. Los errores se mantienen en el catálogo del árbol y no duplicados en cada nodo, para acotar memoria.
- Los errores se convierten a diagnósticos estructurados estables E0101–E0103; los cierres incompatibles etiquetan también la apertura relacionada y pueden asociarse a `FileId` mediante `SourceDiagnostic`.

### Proyección gramatical incorporada
- `CstSyntaxKind` y `CstGrammarNode` representan módulo/nombre cualificado, funciones, parámetros/tipos, tipo de retorno, efectos, cláusulas numéricas y settings, contratos `requiere`/`garantiza`, principal, bloques, ramas `si`/`sino si`/`sino`, sentencias y expresiones del AST aceptado por el parser, con spans, rangos de tokens concretos y relación explícita de padre.
- `from_program` y `from_expression` proyectan el AST en nodos de gramática sin duplicar la propiedad de tokens/trivia del árbol lossless.
- `parse_program_concrete_syntax` y `parse_expression_concrete_syntax` devuelven documento lossless, AST, CST y diagnósticos; el CST conserva también los diagnósticos del parser como nodos Error con códigos/span y rangos de tokens cuando el span no es vacío; los nodos Error se anidan bajo la producción gramatical contenedora más estrecha, separados de los errores estructurales de delimitadores.
- `grammar_spans_are_valid` verifica rangos, rangos de tokens y contención padre-hijo; hay regresiones que cubren todas las clases de sentencia/expresión del subconjunto normativo, cláusulas de control, programas, expresiones y sintaxis malformada.

### Límite explícito
La proyección gramatical refleja únicamente las producciones que el AST actual sabe representar. No inventa nodos para construcciones que el parser aún rechaza; recuperación por categorías y un CST gramatical best-effort independiente del AST siguen siendo parte del cierre.

## B01.7 — Corpus y hardening

### Implementado en esta iteración
- Prueba generativa determinista con entradas Unicode adversarias que comprueba un único EOF, spans dentro de fuente y alineados a límites UTF-8, terminación sobre el corpus generado y presupuesto de diagnósticos.
- Corpus determinista de 512 secuencias de delimitadores que comprueba preservación exacta de referencias lexicales y spans válidos.
- Corpus determinista de 512 expresiones adversarias Unicode que comprueba no-panic, presupuesto de diagnósticos y spans de AST/diagnósticos dentro de límites UTF-8. El target `cargo-fuzz` también genera streams de tokens malformados y comprueba reconstrucción y spans de error.
- Corpus de 256 programas generados para idempotencia del formatter.
- Suite de integración `tests/frontend_golden.rs` con fixtures válidos/invalidos, golden exacto del formatter y diagnóstico file-aware con código estable.
- Pruebas adversarias del CST para profundidad de 300 delimitadores (límite 256), 1.200 cierres inesperados (límite 1.000 diagnósticos), delimitadores dentro de strings/comentarios y recuperación de cierres incompatibles.
- Escape Unicode largo de string cubierto contra el límite de token; el lexer ya no copia los dígitos del escape a un String temporal antes de validar su longitud.

### Pendiente para cerrar B01.7
- Fuzzing continuo con cargo-fuzz/libFuzzer y corpus persistente minimizado.
- Corpus determinista del parser/AST (512 entradas adversarias), límites de profundidad, recuperación y spans UTF-8; se añadió un target cargo-fuzz aislado con corpus semilla; siguen pendientes campañas ejecutadas/reproducibles, property testing dedicado y snapshots golden.
- Corpus golden multiversión para Unicode, literales, comentarios, CR/LF y errores combinados.

### Estado del parser y AST

**Estado:** PARSER/AST COMPLETOS PARA EL SUBCONJUNTO NORMATIVO ACTUAL de `docs/02_LANGUAGE_GRAMMAR.md`; la aceptación global de B01 sigue PARCIAL. Las producciones de módulo, función/cabecera, parámetros/tipos, efectos, cláusulas numéricas, contratos, principal, declaraciones, asignaciones simples, retorno, control de flujo, llamadas, literales, operadores unarios/binarios y precedencia están representadas por AST y pruebas. `??` tiene precedencia explícita y asociatividad derecha. Los tokens de asignación compuesta, acceso opcional y spread son vocabulario léxico reservado y no se anuncian como sintaxis soportada hasta integrar AST, semántica y lowering. Se corrigió la integración de terminadores LF/CRLF/CR entre lexer, cálculo de líneas e indentación del parser de programas. Se rechazan comparaciones encadenadas y se aceptan comparaciones separadas por operadores lógicos. La recuperación actual sincroniza por líneas y conserva sentencias válidas posteriores a una línea malformada; el trabajo restante de B01.4 se concentra en recuperación más fina por categoría/expresión y preservación estructural de sintaxis malformada independiente del AST, no en añadir características futuras fuera de la gramática normativa.


## B01.6 — Formatter

- Se añadió `src/formatter.rs` y se exportó desde `lib.rs`.
- `format_program` valida primero el programa; si el parser rechaza el código, devuelve diagnósticos y no modifica la entrada.
- El formatter normaliza LF/CRLF/CR, tabulación inicial, profundidad de indentación por bloques, espacios finales, espacios entre tokens y newline final configurable.
- Mantiene intactos los lexemas, el spelling Unicode, el contenido de strings y comentarios de línea. Las líneas que contienen comentarios de bloque se conservan conservadoramente para no desplazar ni reubicar comentarios.
- Se añadió configuración explícita de tab stop y terminadores, más pruebas de idempotencia, comentarios, literales, operadores, llamadas, expresiones unarias, preservación de identificadores descompuestos, y rechazo de programas inválidos. Un golden recorre los cinco ejemplos versionados del repositorio y exige que sean formateables e idempotentes.
- Alcance deliberado: el formatter no reescribe ni reordena expresiones, declaraciones o comentarios; es un formatter de estilo léxico conservador, no una impresora de AST completa. Su aceptación exige ampliar snapshots para toda la gramática admitida.

- Se integró `src/unicode_security.rs` (módulo `identifier_security`) con UTS #39: caracteres restringidos conocidos, candidatos mixed-script confusables y skeleton de confusables; las advertencias son consultivas y no alteran el identificador original.
- El lexer ahora separa las advertencias de seguridad de los errores léxicos fatales; `SyntaxDocument` y el CST las conservan, y las entradas file-aware las emiten como SEC0001–SEC0005 con severidad Warning y FileId. `Lexer`, `SyntaxDocument` y las entradas CST aceptan una política por proyecto; `ascii_only` se aplica como Error, mientras que las señales UTS #39 restantes siguen siendo advertencias. La regla mixed-script exige además que UTS #39 identifique un carácter como candidato a confusión, para no marcar toda mezcla legítima de scripts.
- Se fijaron `unicode-security = 0.1.4` y `unicode-script = 0.5.9` en Cargo.toml/Cargo.lock. `src/unicode_data.rs` expone y verifica en compilación la versión común Unicode 18.0.0 para XID, normalización, segmentación, anchura, Script_Extensions y UTS #39.

## B01.5 — Diagnósticos

**Estado:** IMPLEMENTACIÓN INTEGRADA; aceptación pendiente de la validación consolidada. El lexer, parser y layout emiten códigos estables en origen; el CST conserva los códigos al asociar errores con FileId. Los diagnósticos semánticos heredados se convierten en categorías SEM/TYP/FLOW/EFF/NUM al cruzar el límite CLI, reciben ayudas contextuales y se renderizan mediante SourceMap, al igual que los errores léxicos/sintácticos. El renderer conserva severidad, span, labels, notas, ayudas y sugerencias del modelo estructurado. La CLI ya no mantiene un segundo renderer de coordenadas. Se añadieron pruebas de catálogo y conversión legacy. La cobertura de labels secundarios entre archivos y snapshots completos de cada clase de diagnóstico debe quedar incluida en la aceptación del frontend multiarchivo.

## B01.8 — Integración y aceptación

**Estado:** PARCIAL. Se añadió `FrontendService` y `FrontendConfig`, que unifican SourceMap, lexer, parser, CST, diagnósticos, seguridad Unicode y formatter bajo una política de proyecto. El servicio crea SourceMap configurado, añade fuentes, analiza programas/expresiones por FileId, formatea archivos y renderiza diagnósticos con la misma configuración. El CLI consume el servicio en `check`, `expr`, `format` y en la ruta común de análisis previa a `run`, `verify`, `vc`, `obj` y `build`; los errores semánticos legacy se convierten al mismo renderer FileId-aware. Aún falta cerrar los contratos pendientes de B01.2–B01.7 y ejecutar la única validación consolidada sobre un SHA inmutable. No se ejecutan validaciones intermedias.

## Política de validación durante B01

- No ejecutar builds, tests, benchmarks ni workflows durante la implementación de subbloques.
- La revisión de código y documentación se realiza estáticamente sobre GitHub.
- La validación ejecutable se reserva para una única ejecución consolidada cuando B01.1–B01.8 estén integrados y el candidato B01 esté completo.
- No se declara cerrado ningún subbloque sólo por añadir estructuras o tests; el cierre exige revisar su contrato completo y sus brechas.

## Referencias normativas y técnicas

- Unicode UAX #31 — Unicode Identifier and Pattern Syntax: https://www.unicode.org/reports/tr31/
- Unicode UTS #39 — Unicode Security Mechanisms: https://www.unicode.org/reports/tr39/
- Unicode 18.0.0 security data (confusables, IdentifierStatus, IdentifierType): https://www.unicode.org/Public/18.0.0/security/
- Unicode UAX #29 — Unicode Text Segmentation: https://www.unicode.org/reports/tr29/
- Rust compiler diagnostics architecture: https://rustc-dev-guide.rust-lang.org/diagnostics.html



### Códigos estables del frontend

La emisión de diagnósticos léxicos y sintácticos ahora asigna códigos estables en el punto de origen, no únicamente durante el renderizado. Los diagnósticos heredados conservan su mensaje y span y llevan un código opcional para facilitar la migración compatible. Las categorías actuales son:

- `LEX`: caracteres, identificadores, literales, escapes y comentarios; `LEX0099` indica truncamiento del presupuesto léxico.
- `LAY`: indentación y estructura de bloques.
- `PAR`: expresiones, declaraciones, cabeceras, módulos y sentencias; `PAR0099` indica truncamiento del parser y `FRN0001` del agregado frontend.
- `SEM`, `TYP`, `FLOW`, `EFF` y `NUM`: errores semánticos, tipado, inicialización, capacidades y análisis numérico.
- `FMT`: entrada inválida del formatter, documento CST asociado a otro archivo o alteración de tokens significativos (`FMT0001`–`FMT0003`).

El adaptador CST preserva esos códigos al crear errores asociados a `FileId`; el CLI utiliza el renderizador de diagnósticos de fuente para los errores del frontend. Los errores semánticos heredados aún no se presentan como una taxonomía completa de B01: su migración debe coordinarse con el modelo semántico de B02 para no fijar códigos prematuros o incompatibles.
