# Aflyx v6 — gramática del subconjunto implementado

**Propiedad:** Aflyx.
**Estado:** gramática descriptiva del subconjunto que actualmente aceptan `src/lexer.rs`, `src/parser.rs` y `src/program.rs` en la rama `work/frontend-foundation`. No describe todavía todo el lenguaje objetivo.
**Diseño objetivo:** ver [B01.1 — especificación normativa](20_B01_1_LANGUAGE_DESIGN.md). Este archivo no reemplaza esa especificación; documenta el subconjunto implementado en la rama indicada.\n**Regla:** una producción escrita aquí sólo se considera soportada si tiene AST, semántica, lowering y pruebas. Los símbolos reconocidos por el lexer no implican que su producción esté implementada.

## 1. Convenciones léxicas

- Fuente UTF-8; spans en offsets de bytes.
- Identificadores: `XID_Start | "_"` seguido de cero o más `XID_Continue`, normalizados a NFC para identidad/comparación. La grafía original permanece en el source span.
- Palabras lógicas: `verdadero`, `falso`, `y`, `o`, `no`.
- Comentario de línea: `#` hasta LF.
- Espacio de indentación: espacios ASCII; tabuladores producen diagnóstico. CR se ignora como whitespace y LF produce token Newline.
- Strings: comillas dobles; escapes soportados `\0`, `\n`, `\r`, `\t`, `\"`, `\\`, `\u{HEX}`.
- `\u{HEX}` requiere entre 1 y 6 dígitos hexadecimales y un escalar Unicode válido. Surrogates y valores mayores que U+10FFFF son inválidos.
- Números: enteros decimales/radix 2/8/16, separadores `_`, fracciones decimales, exponentes y sufijos `d32`/`d64`. La validación semántica del rango/tipo se hace después.

## 2. Gramática de programa

La notación siguiente es EBNF con tokens terminales entre comillas. `NEWLINE`, `INDENT` y `DEDENT` son tokens de layout producidos por `apply_layout`.

```ebnf
program          = { NEWLINE }, [ module_decl, { NEWLINE } ],
                   { item, { NEWLINE } }, EOF ;

module_decl      = "modulo", qualified_name ;
qualified_name   = IDENT, { ".", IDENT } ;

item             = function_decl | principal_decl ;

function_decl    = "funcion", IDENT, "(", [ parameters ], ")",
                   [ "->", type_name ],
                   { effect_clause | numeric_clause }, ":",
                   NEWLINE, INDENT, { function_body_line }, DEDENT ;

parameters       = parameter, { ",", parameter }, [ "," ] ;
parameter        = IDENT, ":", type_name ;
type_name        = IDENT ;

effect_clause    = "necesita", effect_list
                 | "falla", effect_list ;
effect_list      = IDENT, { ",", IDENT } ;

numeric_clause   = "numerico", numeric_setting, { [ "," ], numeric_setting } ;
numeric_setting  = IDENT, "=", numeric_value ;
numeric_value    = IDENT | NUMBER | "-", NUMBER | NUMBER, RANGE, NUMBER
                 | NUMBER, RANGE_INCLUSIVE, NUMBER ;

principal_decl   = "principal", ":", NEWLINE, INDENT,
                   { statement_line }, DEDENT ;

function_body_line = contract_line | statement_line ;
contract_line    = ("requiere" | "garantiza"), expression, NEWLINE ;
statement_line   = statement, NEWLINE ;

statement        = declaration
                 | assignment
                 | return_stmt
                 | break_stmt
                 | continue_stmt
                 | if_stmt
                 | while_stmt ;

declaration      = ("let" | "var"), IDENT, [ ":", type_name ],
                   "=", expression
                 | "var", IDENT, ":", type_name ;

assignment       = IDENT, "=", expression ;
return_stmt      = "retornar", [ expression ] ;
break_stmt       = "romper" ;
continue_stmt    = "continuar" ;

if_stmt          = "si", expression, ":", NEWLINE, INDENT,
                   { statement_line }, DEDENT,
                   { "sino", "si", expression, ":", NEWLINE, INDENT,
                     { statement_line }, DEDENT },
                   [ "sino", ":", NEWLINE, INDENT,
                     { statement_line }, DEDENT ] ;

while_stmt       = "mientras", expression, ":", NEWLINE, INDENT,
                   { statement_line }, DEDENT ;
```

Las cláusulas `requiere` y `garantiza` sólo se aceptan al inicio del cuerpo de función, antes de la primera sentencia. Pueden repetirse. Los bloques deben aumentar/disminuir indentación de forma consistente. El primer elemento no puede estar indentado, incluso si hay líneas vacías o comentarios previos.

## 3. Gramática de expresiones

```ebnf
expression       = prefix_expr, { call_suffix | binary_suffix } ;
prefix_expr      = NUMBER | STRING | "verdadero" | "falso" | IDENT
                 | ("-" | "!" | "no"), expression_at_unary_precedence
                 | "(", expression, ")" ;
call_suffix      = "(", [ expression, { ",", expression }, [ "," ] ], ")" ;
binary_suffix    = binary_operator, expression ;
```

La tabla de precedencia es la autoridad para asociatividad y agrupación:

| Precedencia | Operadores | Asociatividad |
|---:|---|---|
| 1 | `o`, `||` | izquierda |
| 2 | `y`, `&&` | izquierda |
| 3 | `|` | izquierda |
| 4 | `^` | izquierda |
| 5 | `&` | izquierda |
| 6 | `==`, `!=` | izquierda |
| 7 | `<`, `<=`, `>`, `>=` | izquierda |
| 8 | `<<`, `>>` | izquierda |
| 9 | `+`, `-` | izquierda |
| 10 | `*`, `/`, `//`, `%` | izquierda |
| 11 | `**` | derecha |

Los operadores unarios se analizan con umbral 11: la potencia liga más fuerte que el signo unario; multiplicación y operadores de menor precedencia ligan más débilmente. Ejemplos normativos:

- `-2 * 3` equivale a `(-2) * 3`.
- `-2 ** 3` equivale a `-(2 ** 3)`.
- `2 ** -3` equivale a `2 ** (-3)`.
- `2 ** 3 ** 2` equivale a `2 ** (3 ** 2)`.

## 4. Límites conocidos del parser actual

Estas producciones todavía **no** forman parte de la gramática implementada, aunque algunos símbolos puedan ser reconocidos por el lexer o estén en la visión del lenguaje:

- llamadas de método/acceso a campo (`obj.campo`), indexación y slicing;
- listas, tuplas, mapas, structs, enums y patrones;
- expresiones lambda/closures, bloques como expresiones y sentencias de expresión independientes;
- `para`, `coincidir`, `usar`, `publico`, `const`, `esperar` y propagación `?`;
- tipos genéricos/compuestos como `Lista<T>` y `Resultado<T,E>`;
- strings raw/multilínea, interpolación y byte strings;
- declaraciones multiarchivo, namespaces, imports y macros.

No se añadirá sintaxis de estas familias sin AST con spans, reglas semánticas, resolución, lowering HIR/MIR, verifiers, tests positivos/negativos y documentación.

## 5. Criterios de aceptación para cerrar el frontend

1. Toda producción de las secciones 2 y 3 tiene golden AST y tests de spans.
2. Cada operador tiene tests de precedencia por pares y triples, asociatividad y tipos válidos/inválidos.
3. Prefijos truncados y corpus malformado no causan panic; el parser recupera en límites de línea/bloque y reporta errores independientes.
4. La gramática se prueba contra el catálogo del lexer: tokens sin producción se clasifican explícitamente como reservados/futuros.
5. XID/NFC, escapes, CRLF, tabs, whitespace Unicode, controles bidi/invisibles y límites numéricos tienen tests de spans exactos.
6. Las producciones no soportadas fallan con diagnóstico, nunca se interpretan silenciosamente como otra construcción.
7. El mismo input/configuración produce AST normalizado y diagnósticos deterministas.

## 6. Referencias de diseño

- Rust Reference — identifiers, XID y NFC: https://doc.rust-lang.org/reference/identifiers.html
- Unicode UAX #31 — Unicode Identifiers and Syntax: https://www.unicode.org/reports/tr31/
- Unicode UAX #15 — Unicode Normalization Forms: https://www.unicode.org/reports/tr15/
- rustc-dev-guide — separación de lexer, parser, AST y spans: https://rustc-dev-guide.rust-lang.org/the-parser.html
- Go language specification — gramática normativa: https://go.dev/ref/spec
- Python lexical analysis — reglas léxicas y literales: https://docs.python.org/3/reference/lexical_analysis.html
