# Aflyx v6 — B01.1: especificación normativa de sintaxis y modelo léxico

**Identificador:** B01.1  
**Versión de diseño:** 1.0-draft  
**Fecha de corte:** 2026-12-27  
**Estado:** CERRADO — diseño normativo y decisiones de lenguaje. Esto no cierra B01 ni afirma que el lexer/parser/AST implementen toda esta especificación.  
**Autoridad de estado:** docs/ROADMAP_MASTER.md.  
**Implementación actual:** docs/02_LANGUAGE_GRAMMAR.md; auditoría: docs/14_FRONTEND_ARCHITECTURE.md.

## 1. Propósito y límites

B01.1 fija las decisiones que deben permanecer estables mientras B01 implementa lexer, parser, AST, diagnósticos y formatter. Su resultado es un contrato entre el diseño del lenguaje y las fases del frontend.

Incluye:
- perfil léxico y reglas de Unicode;
- catálogo de tokens y literales;
- comentarios, espacios, saltos de línea y bloques;
- estrategia de gramática y sintaxis;
- precedencia y asociatividad;
- gramática de referencia para construcciones centrales y extensiones previstas;
- recuperación y diagnósticos;
- compatibilidad, versionado y evolución;
- trazabilidad requisito → lexer → parser → AST → pruebas.

No incluye la implementación del lexer/parser completo, type checker, ownership, efectos, contratos formales, lowering HIR/MIR, runtime ni backend. Esos componentes consumen el contrato, pero pertenecen a otros subbloques.

**Regla de verdad:** un token reconocido no significa que exista una producción de parser; una producción no significa que tenga semántica; una AST construida no significa que el programa sea válido. Solo se anuncia soporte cuando todas las capas exigidas están implementadas y validadas.

## 2. Decisiones aprobadas para Aflyx v6

| ID | Decisión | Motivo y consecuencia |
|---|---|---|
| D01 | Palabras clave españolas como vocabulario principal. | Conserva identidad y legibilidad; no traduce identificadores del usuario. |
| D02 | Bloques híbridos: llaves explícitas y bloques por indentación. | Admite código explícito de sistemas y estilo conciso; ambos producen el mismo AST y semántica. |
| D03 | El estilo se elige por bloque; no se mezclan llaves y layout para cerrar el mismo bloque. | Reduce ambigüedad y errores de recuperación; bloques anidados pueden elegir estilo propio. |
| D04 | Formatter configurable: block_style = indent o brace; valor inicial indent. | Flexibilidad sin imponer presentación. La salida es idempotente para cada configuración. |
| D05 | Identificadores Unicode según UAX #31, perfil XID_Start/XID_Continue más guion bajo inicial. | Escrituras internacionales con reglas estables. |
| D06 | Identidad de identificadores tras NFC; conservar grafía y spans originales. | Evita identidades duplicadas por equivalencia canónica sin perder fidelidad de fuente. |
| D07 | Seguridad de identificadores con mecanismos UTS #39 versionados. | Detecta confusables, mezclas sospechosas e invisibles sin restringir globalmente el lenguaje al alfabeto latino. |
| D08 | Fuente UTF-8 estricta; spans en bytes y conversión central a scalar/UTF-16/columna visual. | Los spans son compactos y estables; renderers/LSP convierten mediante SourceMap. |
| D09 | Comentario de línea #; comentario de bloque /* ... */ anidable. | Mantiene convención actual y permite comentarios de bloque sin ambigüedad con división. |
| D10 | Newline separa sentencias en bloques indentados; en bloques con llaves se acepta newline o ;. | Evita inserción automática contextual de terminadores. |
| D11 | Comparaciones no encadenables semánticamente; paréntesis para comparaciones compuestas. | Evita interpretaciones ambiguas de a < b < c. |
| D12 | Potencia ** asociativa a derecha y más fuerte que el signo unario. | Regla matemática esperable y compatible con el comportamiento documentado. |
| D13 | Contratos como directivas al comienzo del cuerpo; efectos necesita/falla en la firma. | Separa propiedades funcionales de capacidades/errores declarados. |
| D14 | Gramática versionada por edición; no cambiar el significado de código existente silenciosamente. | Evolución compatible y tooling reproducible. |
| D15 | AST con variantes tipadas, spans completos y nodos de error explícitos solo para recuperación. | Evita nodos ambiguos y evita que programas malformados entren como válidos a semántica. |

## 3. Alternativas consideradas

### 3.1 Sintaxis de bloques

| Alternativa | Ventajas | Costes/riesgos | Decisión |
|---|---|---|---|
| Solo llaves (C/Rust/Swift) | Cierre explícito, parser sencillo, diffs previsibles. | Más puntuación y verbosidad para scripts. | No exclusiva. |
| Solo indentación (Python) | Legible y compacta. | Whitespace significativo, tabs y recuperación más delicados. | No exclusiva. |
| Llaves e indentación con AST común | Flexibilidad y formatter por estilo. | Lexer/parser requieren cierres estrictos. | **Adoptada**, un estilo por bloque. |
| Inserción automática de punto y coma (Go) | Concisión. | Semántica contextual de newline y sorpresas con saltos. | No se adopta como regla general. |

### 3.2 Identificadores

| Alternativa | Ventajas | Costes/riesgos | Decisión |
|---|---|---|---|
| ASCII únicamente | Fácil de auditar. | Excluye lenguas y escrituras no latinas. | Rechazada. |
| Letras Unicode sin perfil | Flexible. | Conjunto ambiguo y superficie de seguridad indefinida. | Rechazada. |
| UAX #31 XID + NFC | Estándar claro y precedente maduro en Rust. | Requiere tablas fijadas y actualización deliberada. | **Adoptada**. |
| UTS #39 como prohibición de todo mixed-script | Reduce algunos ataques. | Falsos positivos en nombres legítimos multilingües. | Rechazada como bloqueo universal; diagnóstico contextual. |

### 3.3 Gramática

Se adopta gramática EBNF normativa con precedencia declarativa y parser Pratt/precedence-climbing como estrategia de implementación, no como semántica. PEG o parser generator siguen siendo alternativas, pero cualquier reemplazo debe preservar AST, spans, errores y comportamiento definidos aquí.

## 4. Modelo de fuente y Unicode

### 4.1 Codificación y posiciones

1. Los archivos fuente se interpretan como UTF-8 válido. Bytes inválidos producen diagnóstico de codificación con offset exacto; no se reemplazan silenciosamente por U+FFFD.
2. El offset canónico de Span es un rango half-open de bytes [start, end) dentro del archivo.
3. Los spans nunca parten un code point UTF-8.
4. SourceMap mapea byte offset a línea, columna escalar, unidad UTF-16 y columna de visualización.
5. CRLF y LF se reconocen como terminadores equivalentes; CR aislado se diagnostica o se trata según política explícita.
6. Tabuladores se aceptan como whitespace fuera de literales; el ancho visual usa tab stop configurable. El formatter emite espacios.
7. El parser conserva el rango completo de cada construcción y el lexer conserva subspans de escapes/literales cuando sea posible.

### 4.2 Identificadores

~~~ebnf
identifier          = identifier_start, { identifier_continue } ;
identifier_start    = XID_Start | "_" ;
identifier_continue = XID_Continue ;
raw_identifier      = "r#", identifier ;
~~~

- Perfil basado en Unicode UAX #31, propiedades XID_Start y XID_Continue, más U+005F como inicio.
- Versión de tablas fijada por edición; para este diseño: Unicode 18.0.0.
- Los identificadores se normalizan a NFC para comparación e interning. La grafía original nunca se pierde del SourceMap/AST.
- NFKC no se usa como normalización de identidad: colapsaría distinciones de compatibilidad que el lenguaje no ha decidido eliminar.
- Palabras reservadas no pueden usarse como identificador simple; r#nombre permite usar una palabra reservada donde la gramática espera un nombre.
- Join controls, bidi controls, controles invisibles y default-ignorable peligrosos no se aceptan libremente dentro de identificadores. La política exacta usa propiedades Unicode versionadas y tests.
- El compilador detecta colisiones NFC como error.
- UTS #39 confusable skeleton se usa para advertir o rechazar colisiones visuales relevantes en el mismo namespace/ámbito. Una coincidencia de skeleton no cambia identidad por sí sola.
- Mezcla de scripts se analiza por identificador y contexto. Scripts Common/Inherited y combinaciones legítimas se manejan conforme a UTS #39; no se prohíbe automáticamente todo identificador que mezcle scripts.
- Los diagnósticos muestran spelling original y, cuando ayuda, puntos de código y forma normalizada.

### 4.3 Versionado Unicode y migración

Las versiones Unicode se registran por separado para:
- propiedades de identificadores (UAX #31/UCD);
- normalización (UAX #15);
- datos y algoritmos de seguridad (UTS #39).

No se actualizan silenciosamente al actualizar una dependencia Rust. Cada actualización requiere ADR o entrada de migración, actualización de tablas y versión declarada, pruebas de conformidad, comparación de identificadores previamente válidos, revisión de colisiones NFC/confusable nuevas y política de compatibilidad para paquetes/artefactos persistidos.

UTS #39 puede tener versión de datos distinta de la versión Unicode usada por UAX #31/UAX #15. La especificación registra ambas; no se afirma que compartan la misma versión. La versión estable publicada consultada para esta revisión es UTS #39 15.1.0 (revision 28); debe actualizarse mediante este proceso antes de congelar una edición de producción si Unicode publica una revisión estable más reciente.

### 4.4 Comentarios y espacios

~~~ebnf
line_comment  = "#", { any_char_except_line_terminator } ;
block_comment = "/*", { block_comment | any_char_except_comment_delimiter }, "*/" ;
~~~

- Los comentarios de bloque son anidables; el límite de profundidad es configurable y excederlo genera diagnóstico.
- Los comentarios no forman parte del AST ejecutable, pero doc comments se conservan asociados a la declaración siguiente.
- Los comentarios no alteran indentación; el lexer calcula layout solo con tokens significativos y whitespace de línea.
- En comentarios y cadenas se inspeccionan controles bidi/invisibles para advertencias; no se eliminan silenciosamente.
- Whitespace permitido: espacio, tab, LF, CRLF y caracteres Unicode explícitamente aceptados por la edición. Separadores invisibles no se confunden con whitespace normal.

## 5. Catálogo de tokens

El catálogo es exhaustivo a nivel de clases; cada edición publica la tabla concreta de lexemas, aliases, códigos de token y estado (estable, reservado o experimental).

### 5.1 Tokens estructurales

EOF, NEWLINE, INDENT, DEDENT, IDENT, RAW_IDENT, NUMBER, STRING, RAW_STRING, BYTE_STRING, CHAR, DOC_COMMENT, ERROR.

### 5.2 Puntuación

( ) [ ] { } , : ; . .. ..= :: @ # -> =>

# al inicio de comentario es consumido por el lexer como comentario; en otros contextos queda reservado para atributos/metadatos solo si la edición habilita esa producción.

### 5.3 Operadores

| Familia | Lexemas |
|---|---|
| Aritmética | + - * / // % ** |
| Asignación | = += -= *= /= //= %= **= |
| Comparación | == != < <= > >= |
| Lógica | conjunción, disyunción y negación (aliases léxicos definidos arriba) |
| Bits | AND, OR, XOR, NOT y desplazamientos |
| Rangos | .. ..= |
| Acceso/propagación | . ?. ? |
| Otros | coalescencia, pipeline y operador de flujo (lexemas reservados por edición) |

Los aliases lógicos y sus spellings son: conjunción (y, &&), disyunción (o, ||) y negación (no, !). Todos generan el mismo opcode/AST canónico por operador semántico. Los tokens reservados de coalescencia (??), pipeline (|>) y flujo (<-) quedan reservados por edición y no se aceptan en expresiones hasta que su producción y semántica estén habilitadas.

### 5.4 Palabras clave

**Núcleo estable de sintaxis:** modulo, usar, publico, privado, funcion, principal, tipo, estructura, enumeracion, rasgo, implementa, para, si, sino, mientras, bucle, coincidir, caso, let, var, const, retornar, romper, continuar, diferir, verdadero, falso, y, o, no, requiere, garantiza, invariante, necesita, falla, asincrona, esperar, mover, prestamo, unsafe, donde, como, desde, en.

La edición inicial puede habilitar un subconjunto. Las palabras de esta tabla reservan el espacio sintáctico para evitar que futuros upgrades rompan programas que las usen como nombres. r#nombre permite escape donde sea gramaticalmente un identificador.

**Reservadas para extensiones futuras, sin semántica afirmada:** macro, comptime, actor, supervisar, efecto, manejar, prueba, verificar, tensor, unidad, dimensional, gpu, interfaz, componente, renderizar.

### 5.5 Literales numéricos

~~~ebnf
digit          = "0"…"9" ;
bin_digit      = "0" | "1" ;
oct_digit      = "0"…"7" ;
hex_digit      = digit | "a"…"f" | "A"…"F" ;
digits         = digit, { digit | "_", digit } ;
bin_digits     = bin_digit, { bin_digit | "_", bin_digit } ;
oct_digits     = oct_digit, { oct_digit | "_", oct_digit } ;
hex_digits     = hex_digit, { hex_digit | "_", hex_digit } ;
integer        = digits | "0b", bin_digits | "0o", oct_digits | "0x", hex_digits ;
decimal_float  = digits, ".", digits, [ exponent ]
               | digits, exponent
               | ".", digits, [ exponent ] ;
exponent       = ("e" | "E"), [ "+" | "-" ], digits ;
number_literal = (integer | decimal_float), [ numeric_suffix ] ;
~~~

- Un separador _ solo puede aparecer entre dígitos válidos de la misma parte numérica.
- No se permiten separadores al inicio/final, duplicados ni junto a prefijos, punto o exponente.
- Sufijos versionados: i8/i16/i32/i64/i128, u8/u16/u32/u64/u128, f32/f64, d32/d64; nuevos tipos no cambian retroactivamente la interpretación.
- Rango, exactitud, overflow y conversiones pertenecen a semántica/tipos, no al lexer.
- No hay signo dentro del token numérico: -42 son operador unario y literal 42.
- 1. no es literal válido (evita ambigüedad con acceso a miembro); .1 es válido si le siguen dígitos.

### 5.6 Literales de texto y bytes

- String normal: "texto\\n"; escapes: \\, \\", \\n, \\r, \\t, \\0, \\u{HEX}.
- Raw string: r"texto literal"; delimitadores extendidos pueden añadirse si se documenta su conteo.
- Multilínea: triple comilla doble; reglas de indentación/dedent del contenido se fijan en la edición y no se aplican por accidente.
- Byte string: b"..." con escapes y rango limitado a 0..255.
- Char: 'x' representa exactamente un Unicode scalar value, no un grapheme arbitrario.
- Interpolación no forma parte del literal base; si se añade, tendrá tokens/nodos y reglas de escape explícitas.
- Escapes inválidos, surrogate, fuera de U+10FFFF, cadena sin cerrar y literal excesivo producen diagnósticos localizados.

## 6. Layout y bloques híbridos

### 6.1 Bloque con llaves

~~~aflyx
funcion sumar(a: Entero64, b: Entero64) -> Entero64 {
    retornar a + b
}
~~~

- { abre y } cierra el bloque.
- Dentro se permiten sentencias separadas por newline o ;.
- Las llaves anidadas determinan estructura; indentación no cierra el bloque.
- Newlines dentro de paréntesis/corchetes no terminan una expresión incompleta.
- El formatter puede cambiar presentación, pero no delimitadores.

### 6.2 Bloque por indentación

~~~aflyx
funcion sumar(a: Entero64, b: Entero64) -> Entero64:
    retornar a + b
~~~

- : al final de cabecera abre bloque de layout si sigue newline significativo.
- El primer token del bloque define el nivel indentado.
- Un nivel nuevo emite INDENT; retorno a un nivel anterior emite uno o varios DEDENT.
- Un nivel debe corresponder a columna visual coherente. Mezcla de tab/espacio ambigua genera error.
- Indentación inesperada sin bloque abierto es error; no se ignora.
- EOF cierra bloques completos emitiendo DEDENT; si están incompletos, informa bloque incompleto.

### 6.3 Reglas de mezcla

- Cada bloque elige delimitación por llaves o por layout.
- Un bloque abierto con { solo se cierra con }; uno abierto con : solo se cierra por DEDENT.
- Bloques anidados pueden elegir cualquiera de los dos estilos.
- No se permite usar } para cerrar bloque de indentación ni DEDENT para cerrar uno con llaves.
- El parser mantiene pila de contextos de bloque tipada; recuperación no empareja cierres de distinto tipo.
- Ambas formas producen la misma familia de nodos AST y semántica.

## 7. Gramática de referencia

La gramática es EBNF conceptual; las producciones marcadas futuras reservan sintaxis y no se consideran soportadas. docs/02_LANGUAGE_GRAMMAR.md sigue siendo la referencia del subconjunto implementado.

### 7.1 Programa y elementos

~~~ebnf
program          = { separator }, [ module_decl, { separator } ],
                   { item, { separator } }, EOF ;
separator        = NEWLINE | ";" ;
module_decl      = "modulo", qualified_name ;
qualified_name   = IDENT, { ".", IDENT } ;
item             = visibility?, (function_decl | type_decl | const_decl
                   | import_decl | trait_decl | impl_decl) ;
visibility       = "publico" | "privado" ;
import_decl      = "usar", qualified_name, [ "como", IDENT ] ;
const_decl       = "const", IDENT, [ ":", type ], "=", expression ;
function_decl    = "funcion", IDENT, "(", [ parameter_list ], ")",
                   [ "->", type ], { effect_clause }, block ;
effect_clause    = "necesita", effect_set | "falla", type_list ;
effect_set       = "{", [ qualified_name, { ",", qualified_name } ], "}" ;
type_list        = type, { ",", type } ;
parameter_list   = parameter, { ",", parameter }, [ "," ] ;
parameter        = [ "mover" ], IDENT, ":", type ;
~~~

### 7.2 Contratos

~~~ebnf
contract_prefix  = { requires_clause | ensures_clause | invariant_clause } ;
requires_clause  = "requiere", expression, separator ;
ensures_clause   = "garantiza", expression, separator ;
invariant_clause = "invariante", expression, separator ;
~~~

Las cláusulas aparecen como primeras directivas del cuerpo de función, antes de sentencias ejecutables. Las expresiones de contrato se analizan en el contexto definido por B06: parámetros, estado previo/posterior, resultado y operadores lógicos. No se permite I/O, mutación o efectos no puros dentro de una expresión contractual salvo extensión formal explícita.

### 7.3 Tipos

~~~ebnf
type             = function_type | reference_type | tuple_type
                 | array_type | slice_type | named_type ;
named_type       = qualified_name, [ "<", type_list, ">" ] ;
reference_type   = [ "&", [ "mut" ] ], type ;
array_type       = "[", type, ";", expression, "]" ;
slice_type       = "[", type, "]" ;
tuple_type       = "(", type, { ",", type }, [ "," ], ")" ;
function_type    = "funcion", "(", [ type_list ], ")", "->", type ;
~~~

La semántica de mutabilidad, ownership, lifetimes, traits y genéricos pertenece a B02/B15; la gramática solo define estructura sintáctica.

### 7.4 Declaraciones algebraicas y genéricas (futuras)

~~~ebnf
type_decl        = "tipo", IDENT, [ generic_params ], "=", type
                 | "estructura", IDENT, [ generic_params ], block
                 | "enumeracion", IDENT, [ generic_params ], block ;
generic_params   = "<", generic_param, { ",", generic_param }, ">" ;
generic_param    = IDENT, [ ":", type_bound ] ;
type_bound       = type, { "+", type } ;
trait_decl       = "rasgo", IDENT, [ generic_params ], block ;
impl_decl        = "implementa", [ generic_params ], type, [ "para", type ], block ;
~~~

### 7.5 Sentencias y control

~~~ebnf
block            = brace_block | layout_block ;
brace_block      = "{", contract_prefix, { statement, { separator } }, "}" ;
layout_block     = ":", NEWLINE, INDENT, contract_prefix,
                   { statement, { separator } }, DEDENT ;
statement        = let_decl | assignment | return_stmt | break_stmt
                 | continue_stmt | if_stmt | while_stmt | for_stmt
                 | loop_stmt | match_stmt | defer_stmt | expression_stmt ;
let_decl         = "let", IDENT, [ ":", type ], "=", expression
                 | "var", IDENT, [ ":", type ], [ "=", expression ] ;
assignment       = place, assignment_operator, expression ;
assignment_operator = "=" | "+=" | "-=" | "*=" | "/=" | "//=" | "%=" | "**=" ;
return_stmt      = "retornar", [ expression ] ;
break_stmt       = "romper", [ expression ] ;
continue_stmt    = "continuar" ;
defer_stmt       = "diferir", expression_or_block ;
if_stmt          = "si", expression, block, [ "sino", (if_stmt | block) ] ;
while_stmt       = "mientras", expression, block ;
for_stmt         = "para", pattern, "en", expression, block ;
loop_stmt        = "bucle", block ;
match_stmt       = "coincidir", expression, match_block ;
match_arm        = pattern, [ "si", expression ], "=>", expression_or_block ;
expression_stmt  = expression ;
~~~

### 7.6 Expresiones

~~~ebnf
expression       = assignment_expr ;
assignment_expr  = logical_expr ;
logical_expr     = comparison_expr, { logical_operator, comparison_expr } ;
comparison_expr  = bit_or_expr, [ comparison_operator, bit_or_expr ] ;
bit_or_expr      = bit_xor_expr, { "|", bit_xor_expr } ;
bit_xor_expr     = bit_and_expr, { "^", bit_and_expr } ;
bit_and_expr     = shift_expr, { "&", shift_expr } ;
shift_expr       = additive_expr, { ("<<" | ">>"), additive_expr } ;
additive_expr    = multiplicative_expr, { ("+" | "-"), multiplicative_expr } ;
multiplicative_expr = unary_expr, { ("*" | "/" | "//" | "%"), unary_expr } ;
unary_expr       = unary_operator, unary_expr | power_expr ;
power_expr       = postfix_expr, [ "**", unary_expr ] ;
postfix_expr     = primary_expr, { call_suffix | index_suffix | member_suffix
                   | try_suffix } ;
call_suffix      = "(", [ argument_list ], ")" ;
index_suffix     = "[", expression, "]" ;
member_suffix    = ".", IDENT ;
try_suffix       = "?" ;
primary_expr     = literal | IDENT | tuple_expr | array_expr
                 | "(", expression, ")" | block ;
logical_operator = "y" | "&&" | "o" | "||" ;
comparison_operator = "==" | "!=" | "<" | "<=" | ">" | ">=" ;
unary_operator   = "-" | "+" | "no" | "!" | "~" | "&" | "*" ;
~~~

### 7.7 Patrones, arrays y argumentos (futuras)

~~~ebnf
pattern          = IDENT | "_" | literal | tuple_pattern
                 | constructor_pattern | range_pattern ;
tuple_pattern    = "(", pattern, { ",", pattern }, [ "," ], ")" ;
constructor_pattern = qualified_name, [ "(", pattern_list, ")" ] ;
range_pattern    = literal, (".." | "..="), literal ;
array_expr       = "[", [ argument_list ], "]" ;
tuple_expr       = "(", expression, ",", [ argument_list ], ")" ;
argument_list    = expression, { ",", expression }, [ "," ] ;
expression_or_block = expression | block ;
place            = IDENT, { member_suffix | index_suffix } ;
~~~

## 8. Precedencia y asociatividad normativa

De mayor a menor precedencia:

| Nivel | Operadores | Asociatividad |
|---:|---|---|
| 15 | llamada (), índice [], miembro ., postfix ? | izquierda |
| 14 | potencia ** | derecha |
| 13 | unarios - + no ! ~ & * | prefijo |
| 12 | * / // % | izquierda |
| 11 | + - | izquierda |
| 10 | << >> | izquierda |
| 9 | & | izquierda |
| 8 | ^ | izquierda |
| 7 | bitwise OR | izquierda |
| 6 | == != < <= > >= | no encadenable |
| 5 | y && | izquierda, cortocircuito |
| 4 | o (disyunción) | izquierda, cortocircuito |
| 3 | .. ..= | no encadenable; contexto de rango |
| 2 | = y asignaciones compuestas | derecha, solo sentencia |
| 1 | => | separador de brazo de patrón, no operador de expresión |

Ejemplos:
- -2 ** 3 equivale a -(2 ** 3).
- 2 ** 3 ** 2 equivale a 2 ** (3 ** 2).
- 2 ** -3 equivale a 2 ** (-3).
- a + b * c equivale a a + (b * c).
- a < b < c es error; escribir (a < b) y (b < c).
- a o b y c equivale a a o (b y c).
- f(x).campo[i]? se agrupa de izquierda a derecha como postfix.

Los operadores de asignación no son expresiones. Los operadores lógicos de cortocircuito no evalúan el operando derecho cuando el izquierdo determina el resultado. Overflow/división/desplazamiento pertenecen a B02/B07 y no se deducen de la precedencia.

## 9. AST y contrato de salida del parser

1. Cada variante representa una construcción sintáctica inequívoca; no se reutiliza String genérico para identificadores, literales y nombres de tipo.
2. Cada nodo tiene Span; nodos compuestos conservan spans de hijos y delimitadores.
3. Identificadores conservan spelling original, forma NFC y rango de fuente; resolución posterior añade SymbolId sin mutar el texto fuente.
4. Literales conservan spelling, valor léxico validado y subspans relevantes; conversión a tipo semántico ocurre después.
5. Los bloques representan el estilo de origen solo como metadato opcional; la semántica no depende del delimitador.
6. Nodos de error son explícitos y marcados; no se convierten en nodos válidos por defecto.
7. El parser no introduce inferencia de tipos, resolución de nombres, coerciones ni ownership.
8. Atributos/doc comments se asocian a un elemento con reglas deterministas.
9. AST normalizado no depende de espacios irrelevantes ni estilo de bloque.
10. No hay referencias colgantes a buffers de tokens; la vida de fuente/token/AST está definida.

## 10. Recuperación, límites y diagnósticos

### 10.1 Progreso y recuperación

- Cada ciclo lexer/parser debe consumir entrada, producir token/nodo o terminar con diagnóstico; nunca repetir el mismo estado sin progreso.
- Puntos de sincronización: newline, ;, cierre correspondiente de bloque, coma en listas y comienzo de declaración superior, según contexto.
- El parser conserva errores independientes, pero limita cascadas y número total de diagnósticos.
- Un bloque sin cierre no puede consumir accidentalmente la siguiente declaración superior.
- Un delimitador incorrecto nunca cierra un contexto de tipo distinto.
- El parser puede producir AST parcial para IDE, pero compilación normal no envía nodos con error a type checking como válidos.
- Errores léxicos tienen tokens de error con spans válidos y progreso garantizado.

### 10.2 Límites configurables

Los límites forman parte de la API de parseo y CLI, con valores predeterminados documentados:
- bytes máximos de archivo;
- bytes máximos por token/string;
- tokens máximos;
- profundidad de comentarios anidados;
- profundidad de expresiones;
- profundidad de bloques;
- nodos AST;
- número de diagnósticos;
- tiempo/presupuesto de parseo si el host ofrece cancelación.

Exceder un límite produce diagnóstico específico y resultado fallido/parcial; nunca panic, stack overflow ni asignación ilimitada. Los límites son deterministas para una misma configuración.

### 10.3 Diagnósticos

Cada diagnóstico incluye código estable, severidad, span primario, labels secundarios, explicación, notas, ayuda y fix-it opcional con aplicabilidad. Renderer terminal, JSON y LSP no forman parte del parser y consumen la misma estructura.

## 11. Compatibilidad y evolución

- La gramática se identifica por edición del lenguaje (por ejemplo aflyx-2027) y versión del compilador.
- Una edición define palabras reservadas, tokens habilitados, producciones, precedencia, reglas Unicode y comportamiento del formatter.
- Cambiar el significado de una construcción existente requiere nueva edición o error de compatibilidad; no se cambia silenciosamente.
- Añadir palabra reservada puede romper identificadores existentes: se requiere escape r#, migración y advertencia previa.
- El parser puede aceptar una edición explícita; sin edición, selecciona versión por defecto documentada por toolchain/manifest.
- El formatter nunca convierte construcción no soportada en otra semánticamente distinta.
- AST serializado y caches llevan versión; cambios de AST invalidan caches explícitamente.
- Compatibilidad de paquetes/manifests se define por B12, no por heurística del parser.

## 12. Matriz de trazabilidad y aceptación B01.1

| Requisito | Sección | Consumidor | Prueba requerida al implementar |
|---|---|---|---|
| Fuente UTF-8 y spans | §4.1 | SourceMap/Lexer/AST | UTF-8 inválido, CRLF/LF, offsets |
| Identificadores XID | §4.2 | Lexer/Resolver | XID_Start/Continue y casos inválidos |
| NFC e identidad | §4.2 | Lexer/Interner/Resolver | equivalencia canónica y colisiones |
| Seguridad Unicode | §4.2–4.3 | Lexer/Diagnostics | bidi/invisibles, skeleton, mixed-script |
| Comentarios | §4.4 | Lexer/Formatter | anidamiento, EOF, doc comments |
| Catálogo tokens | §5 | Lexer/Parser | token corpus y tokens reservados |
| Literales | §5.5–5.6 | Lexer/AST | escapes, rangos léxicos, límites |
| Bloques híbridos | §6 | Lexer/Parser | llaves/layout, mezcla inválida, anidamiento |
| Gramática | §7 | Parser/AST | golden AST por producción habilitada |
| Precedencia | §8 | Parser/Typeck | pares/triples, asociatividad, chaining |
| AST | §9 | Parser/HIR | spans, invariantes, error nodes |
| Recuperación | §10 | Parser/Diagnostics | prefijos truncados, multi-error, no-panic |
| Límites | §10.2 | Lexer/Parser/CLI | límites exactos y recursos adversarios |
| Evolución | §11 | CLI/Manifest/Formatter | edición fijada, palabras reservadas y migraciones |

B01.1 queda cerrado cuando todas las decisiones D01–D15 están registradas; Unicode y su versionado están definidos; tokens, literales, bloques y gramática de referencia están especificados; precedencia tiene tabla única; alternativas críticas están justificadas; límites de implementación se separan de metas; y especificación maestra, roadmap y README enlazan este contrato.

**Resultado:** B01.1 queda CERRADO como diseño y especificación. B01.2 en adelante implementará y validará los contratos definidos aquí; B01 permanece PARCIAL hasta que sus gates completos pasen.

## 13. Referencias primarias y límites de evidencia

### Estándares normativos
- Unicode UAX #31, Unicode 18.0.0, revision 45: https://www.unicode.org/reports/tr31/
- Unicode UAX #15, Unicode 18.0.0, revision 58: https://www.unicode.org/reports/tr15/
- Unicode UTS #39, version 15.1.0, revision 28 consultada: https://www.unicode.org/reports/tr39/
- Unicode UAX #29, Unicode Text Segmentation: https://www.unicode.org/reports/tr29/
- Unicode UAX #9, Unicode Bidirectional Algorithm: https://www.unicode.org/reports/tr9/
- Unicode UAX #44, Unicode Character Database: https://www.unicode.org/reports/tr44/

### Lenguajes e implementaciones de referencia
- Rust Reference — identifiers, XID, NFC y raw identifiers: https://doc.rust-lang.org/reference/identifiers.html
- Rust compiler development guide — parser, AST, HIR, THIR, MIR y diagnósticos: https://rustc-dev-guide.rust-lang.org/
- Go language specification — tokens, semicolon insertion y gramática: https://go.dev/ref/spec
- Python language reference — lexical analysis, indentation y literals: https://docs.python.org/3/reference/lexical_analysis.html
- Swift language reference: https://docs.swift.org/swift-book/documentation/the-swift-programming-language/
- Zig language reference: https://ziglang.org/documentation/
- Rattle — contratos, MIR y flujo de prueba: https://github.com/anthropics/rattle
- Blood — sintaxis, efectos, ownership y concurrencia: https://github.com/anomalyco/blood

### Evaluación crítica
- Rattle es research preview con huecos conocidos y frontend/build tools dentro de su base de confianza; se estudia como arquitectura de contratos/MIR, no como garantía transferible.
- Blood es pre-alpha, declara huecos conocidos en ownership y no garantiza compatibilidad antes de 1.0; se estudia como diseño de sintaxis, efectos/servicios y concurrencia, no como estándar normativo.
- Rust, Go, Python, Swift y Zig aportan precedentes maduros en partes diferentes; ninguna gramática se copia literalmente.
- Benchmarks y afirmaciones de rendimiento no son criterio de sintaxis ni prueba de superioridad general.

## 14. Separación de estados

| Artefacto | Qué afirma |
|---|---|
| Este documento B01.1 | Diseño normativo aprobado/cerrado para el frontend objetivo. |
| docs/02_LANGUAGE_GRAMMAR.md | Subconjunto que la implementación actual acepta en la rama documentada. |
| docs/14_FRONTEND_ARCHITECTURE.md | Auditoría de código, fortalezas, brechas y gates de implementación. |
| docs/ROADMAP_MASTER.md | Estado oficial de B01 y sus subbloques. |
| docs/ROADMAP_EXECUTION_DETAIL.md | Dependencias, entregables y orden B00–B23. |

**No inferir:** B01.1 cerrado no significa parser completo, AST completo, gramática completa implementada, Unicode security implementada, formatter disponible o frontend listo para producción.
