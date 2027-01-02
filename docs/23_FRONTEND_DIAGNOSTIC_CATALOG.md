# Catálogo de diagnósticos del frontend Aflyx

**Versión:** B01 / Unicode 18.0.0  
**Estado:** catálogo inicial versionado; los códigos se transportan en `Diagnostic.code` desde lexer/parser/layout y se convierten a `StructuredDiagnostic` con `FileId` en la frontera del frontend.

Los códigos son identificadores estables para tooling, tests, IDE y CI. El texto localizado puede evolucionar sin cambiar el código. Los códigos de fallback existen para entradas legacy o mensajes que aún no tienen una clasificación más precisa.

## Lexer

| Código | Severidad | Significado |
|---|---|---|
| LEX0001 | Error | Error léxico no clasificado específicamente |
| LEX0002 | Error | Identificador supera el límite de bytes por token |
| LEX0003 | Error | Literal o cadena supera el límite de bytes por token |
| LEX0005 | Error | Archivo supera el máximo de tokens |
| LEX0010 | Error | Comentario de bloque sin cerrar |
| LEX0011 | Error | Profundidad máxima de comentarios anidados superada |
| LEX0020 | Error | Literal entero sin dígitos después del prefijo |
| LEX0021 | Error | Separadores numéricos mal colocados |
| LEX0022 | Error | Exponente sin dígitos |
| LEX0023 | Error | Dígito o separador no válido para la base |
| LEX0024 | Error | Sufijo decimal no válido |
| LEX0030 | Error | Cadena sin cerrar |
| LEX0031 | Error | Salto de línea dentro de una cadena |
| LEX0032 | Error | Escape incompleto |
| LEX0033 | Error | Escape Unicode inválido |
| LEX0034 | Error | Escape no representa un escalar Unicode |
| LEX0035 | Error | Escape no reconocido |
| LEX0040 | Error | Control invisible o bidireccional prohibido |
| LEX0041 | Error | Espacio Unicode no permitido fuera de literales |
| LEX0099 | Error | Diagnósticos léxicos truncados por el límite configurado |

## Layout

| Código | Severidad | Significado |
|---|---|---|
| LAY0001 | Error | Dedent inesperado fuera de un bloque |
| LAY0002 | Error | Primer elemento del archivo indentado |
| LAY0003 | Error | Tabulaciones usadas en indentación |
| LAY0004 | Error | Nivel de indentación inconsistente |
| LAY0099 | Error | Error de layout no clasificado específicamente |

## Parser y gramática de programa

| Código | Severidad | Significado |
|---|---|---|
| PAR0001 | Error | Token o delimitador sintáctico esperado |
| PAR0002 | Error | Profundidad máxima de análisis superada |
| PAR0003 | Error | Comparaciones no encadenables |
| PAR0004 | Error | Expresión esperada |
| PAR0005 | Error | Declaración, identificador, tipo o inicializador inválido |
| PAR0006 | Error | Cabecera de función, parámetro o efecto inválido |
| PAR0007 | Error | Cláusula de contrato inválida |
| PAR0008 | Error | Política numérica inválida |
| PAR0009 | Error | Declaración o nombre de módulo inválido |
| PAR0010 | Error | Sentencia o declaración principal inválida |
| PAR0011 | Error | Contenido inesperado después de una expresión |
| PAR0099 | Error | Diagnósticos de parser truncados o error no clasificado |
| PAR0099 | Error | Error de parser no clasificado específicamente |

## Modelo de fuente y stream sintáctico

| Código | Severidad | Significado |
|---|---|---|
| SYN0001 | Error | Span de token vacío, desordenado, solapado, fuera de rango o no alineado a UTF-8 |
| SYN0002 | Error | Stream léxico sin un único EOF final |
| SYN0003 | Error | Diagnósticos de construcción del documento sintáctico truncados |

## Frontend agregado

| Código | Severidad | Significado |
|---|---|---|
| FRN0001 | Error | Diagnósticos agregados de lexer/layout/parser truncados por el límite frontend |

## Semántica, tipado y flujo

| Código | Severidad | Significado |
|---|---|---|
| SEM0001 | Error | Nombre o función no definido |
| SEM0099 | Error | Error semántico legacy no clasificado |
| TYP0001 | Error | Tipos incompatibles |
| TYP0002 | Error | Tipo o retorno no inferible |
| FLOW0001 | Error | Lectura antes de inicialización |
| EFF0001 | Error | Capacidad/efecto requerido no satisfecho |
| NUM0001 | Error | Operación numérica parcial o fuera de rango |

## CST y recuperación

| Código | Severidad | Significado |
|---|---|---|
| E0101 | Error | Delimitador de cierre sin apertura |
| E0102 | Error | Delimitador de cierre incompatible con la apertura |
| E0103 | Error | Falta delimitador de cierre |
| E0104 | Error | Profundidad máxima del CST superada |
| E0105 | Error | Colección de errores CST truncada por límite |

## Seguridad de identificadores UTS #39

| Código | Severidad | Significado |
|---|---|---|
| SEC0001 | Error | Perfil del proyecto prohíbe identificadores no ASCII |
| SEC0002 | Warning | Carácter restringido por el perfil Unicode |
| SEC0003 | Warning | Identificador mezcla scripts con potencial de confusión |
| SEC0004 | Warning | Skeleton UTS #39 potencialmente confusable |
| SEC0005 | Warning | Advertencias Unicode truncadas por límite |
| SEC0006 | Error | Identificador no alcanza el nivel mínimo UTS #39 configurado |

## Formatter

| Código | Severidad | Significado |
|---|---|---|
| FMT0001 | Error | La salida del formatter no supera validación sintáctica |
| FMT0002 | Error | Documento CST pertenece a otro FileId o buffer |
| FMT0003 | Error | Formatter alteró la grafía o el tipo de un token significativo |

## Reglas de estabilidad

1. Un código nunca se reutiliza para otro significado.
2. Cambiar el texto del diagnóstico no cambia el código.
3. Los diagnósticos file-aware deben conservar `FileId`, span primario y labels secundarios.
4. Los warnings UTS #39 no se convierten en errores salvo que una política explícita del proyecto lo solicite.
5. Los fallos encontrados por fuzzing/golden tests se convierten en regresiones con código, fuente y span reproducibles.
6. Los códigos LEX/PAR/LAY se asignan al emitir el diagnóstico mediante el catálogo central; la migración futura puede reemplazar la clasificación de mensajes por enums/códigos explícitos en cada producción/callsite.
