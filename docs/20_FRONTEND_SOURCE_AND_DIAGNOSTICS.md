# Aflyx v6 — fuentes, posiciones, diagnósticos y límites del frontend

**Estado:** base de fuentes/diagnósticos en `work/core-professional-foundation`, ampliaciones parciales en `work/b01-b02-professional-engine` (HEAD `647b8292ec172c4ee247d25dcaea7bd8cc7defef`, todavía sin CI final). La validez de cada revisión depende del CI asociado a su SHA exacto. Este documento describe sólo las garantías añadidas; no declara cerrado B01 ni el frontend completo.

## 1. Contrato de posiciones y spans

- Los spans internos siguen siendo rangos de bytes UTF-8 semiabiertos `[start, end)`. No se convierten a offsets de caracteres ni se normaliza el texto fuente.
- `SourceFile` conserva nombre y texto originales y precalcula los inicios de línea. La consulta de línea usa búsqueda binaria.
- `SourceLocation` ofrece columnas base 1 en bytes UTF-8, valores escalares Unicode y unidades UTF-16 (compatibilidad con LSP).
- LF y CRLF se reconocen sin reescribir el contenido; `line_text` excluye el terminador.
- Un offset dentro de un escalar UTF-8 o fuera del archivo se rechaza. `clamp_span` existe sólo para recuperación/renderizado de spans heredados inválidos; no convierte un span inválido en evidencia semántica válida.
- `FileId` y `FileSpan` añaden identidad de archivo sin cambiar el tipo `Span` legado. `SourceMap` asigna IDs deterministas durante la vida de una compilación.

La columna UTF-16 se proporciona para protocolos de editor; no sustituye al offset UTF-8 canónico. La columna escalar tampoco equivale a ancho de glifo/terminal: grapheme clusters, caracteres de ancho doble y reglas completas de tabulación requieren una capa de presentación específica.

## 2. Diagnósticos estructurados

`StructuredDiagnostic` añade código estable, severidad, labels primarios/secundarios, notas, ayudas y sugerencias de reemplazo. Cada sugerencia declara si es machine-applicable o requiere revisión. `DiagnosticBag` elimina duplicados exactos y ordena de forma determinista. `to_legacy` permite migrar por etapas desde `Diagnostic { message, span }`.

La compatibilidad heredada se mantiene deliberadamente: lexer, parser, resolver y checker todavía emiten muchos diagnósticos legacy. No se afirma que el catálogo de códigos esté completo ni que todos los errores tengan fix-it.

## 3. Límites explícitos de recursos

Los límites son protecciones contra entradas adversarias y agotamiento de recursos; no son límites semánticos del lenguaje ni máximos de ABI.

| Capa | Límite predeterminado | Configuración |
|---|---:|---|
| Lexer | 1.000.000 tokens | `LexerLimits` |
| Lexer | 1 MiB por identificador/literal | `LexerLimits` |
| Lexer | 1.000 diagnósticos | `LexerLimits` |
| Parser de expresiones | profundidad 256 | `ParserLimits` |
| Parser de expresiones | 1.000 diagnósticos | `ParserLimits` |
| Parser de programas | profundidad de bloques 128 | `ProgramLimits` |
| Parser de programas | 1.000 diagnósticos | `ProgramLimits` |

- `Lexer::with_limits`, `parse_expression_with_limits` y `parse_program_with_limits` permiten pruebas y herramientas con presupuestos explícitos.
- Los límites se aplican antes de construir identificadores/literales de tamaño ilimitado y antes de profundizar recursivamente en expresiones/bloques.
- Al alcanzar el presupuesto de diagnósticos se conserva un mensaje explícito de truncamiento; no se presenta una lista incompleta como exhaustiva.

Los valores predeterminados son salvaguardas iniciales que deben calibrarse con corpus y benchmarks de Linux x86-64 y Android ARM64. No son una afirmación de rendimiento certificado.

## 4. Formatter canónico de expresiones (parcial)

`src/formatter.rs` implementa un formatter de expresiones AST con:
- tabla de precedencia alineada con el parser del subset;
- preservación explícita de asociatividad izquierda y derecha, incluida potencia;
- reconstrucción de paréntesis sólo cuando son necesarios para preservar el árbol;
- espacios deterministas, palabras lógicas españolas y escapes canónicos de cadenas;
- límites configurables de profundidad y bytes de salida;
- pruebas de idempotencia y preservación estructural del AST después de parsear el texto formateado.

No es todavía un formatter de programas: no formatea declaraciones, bloques, firmas, contratos, comentarios ni módulos, y no está integrado en `aflyx fmt`. Por ello no cierra el gate de formatter de B01.

## 5. Unicode y seguridad de identificadores

El lexer existente usa XID_Start/XID_Continue y normalización NFC para la identidad de identificadores; conserva spans de la grafía original y rechaza controles bidireccionales/invisibles seleccionados y whitespace Unicode fuera de cadenas. La rama de integración añade detección conservadora de mezcla Latin/Greek/Cyrillic y skeletons para un conjunto documentado de confusables frecuentes. No equivale al algoritmo completo de UTS #39 ni cubre todos los scripts.

Referencias normativas:
- Unicode UAX #31, perfiles de identificadores basados en XID: https://www.unicode.org/reports/tr31/
- Unicode UTS #39, mecanismos de seguridad/confusables: https://www.unicode.org/reports/tr39/

**Pendiente:** completar el algoritmo/datos UTS #39 de skeleton/confusables, definir perfiles formales de scripts permitidos (la detección actual cubre sólo Latin/Greek/Cyrillic), revisar completamente controles de formato, probar actualización/versionado Unicode y renderizar ancho de glifo/graphemes. XID + NFC no equivalen a una defensa completa contra spoofing.

## 6. Arquitectura y referencias de compiladores

- rustc separa lexer/parser, AST, HIR, type checking, THIR y MIR; el borrow check se realiza sobre MIR con análisis de flujo y regiones. Aflyx debe mantener fronteras verificables equivalentes, no copiar superficialmente nombres de etapas: https://rustc-dev-guide.rust-lang.org/overview.html y https://rustc-dev-guide.rust-lang.org/borrow_check.html
- El modelo de diagnósticos de rustc prioriza códigos, niveles, labels, notas y ayudas; Aflyx incorpora ahora la estructura base, pero la migración de emisores aún no está completa: https://rustc-dev-guide.rust-lang.org/diagnostics.html

## 7. Criterios para cerrar este bloque

- SourceMap: tests de offsets válidos/inválidos, Unicode multibyte, UTF-16, LF/CRLF, EOF y múltiples archivos.
- Diagnósticos: tests de orden/deduplicación, spans corruptos, labels múltiples, notas/ayudas y clasificación de fix-its.
- Lexer: límites de tokens/literales/diagnósticos, escapes Unicode, radix, exponentes, XID/NFC y entradas truncadas.
- Parser: límites de profundidad, corpus de prefijos truncados, recuperación multi-error y ausencia de panics.
- Robustez Unicode: corpus determinista de mutación de 256 entradas pseudoaleatorias; comprueba que lexer/parser respeten presupuestos y no entren en pánico. Es un corpus de regresión, no reemplaza fuzzing continuo con libFuzzer/AFL.
- CI: rustfmt, Clippy `-D warnings`, build de todos los test targets, suite completa, release, CLI smoke y Android ARM64/Bionic cross-check sobre el mismo SHA.

## 8. Lo que este bloque no cierra

No cierra la gramática completa, parser de todos los constructos, AST de tipos compuestos/patrones, módulos multiarchivo end-to-end, namespaces/visibilidad, catálogo de diagnósticos migrado, UTS #39 completo, formatter de programas/CLI, LSP, tipos algebraicos fuente, genéricos/traits fuente, inferencia general, ownership/borrowing/lifetimes ni la semántica completa. Esos trabajos requieren bloques propios con AST, reglas normativas, lowering, verifier, tests positivos/negativos y ejecución real.
