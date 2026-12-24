# Auditoría del prototipo Aflyx v5

Fuente: prototipo y descripción de `Lenguaje Aflyx.txt`. Esta auditoría identifica riesgos visibles; no sustituye una compilación y ejecución completa del prototipo.

## Lexer

- `tokenize` devolvía `Vec<Token>` y usaba `panic!` para caracteres no válidos y strings sin cerrar.
- Los tokens no contenían spans ni línea/columna.
- La lectura numérica aceptaba secuencias de puntos antes de delegar a `parse`, que podía provocar panic.
- Política de escapes y Unicode mínima.

**Decisión v6:** lexer con diagnósticos recuperables y spans de origen.

## Parser

- `expect` y varias ramas usaban `panic!`.
- La implementación de `si` no soportaba correctamente un `si` sin `sino`.
- Las funciones exigían `requiere` y `garantiza` sin un sistema de contratos completo.
- No había módulos/imports.

**Decisión v6:** parser recuperable, gramática versionada, bloques consistentes y módulos.

## Checker

- `Type::Unknown` se consideraba compatible con cualquier tipo.
- El checker no restauraba scopes al salir de bloques.
- Los contratos solo tenían evaluación constante limitada.
- No se comprobaba que todos los caminos retornaran.
- `resultado` y retornos no modelaban el valor real en todos los casos.
- `Not` no validaba explícitamente el tipo del operando.
- Igualdad no validaba compatibilidad de operandos.
- Listas vacías e inferencia incompletas.

**Decisión v6:** eliminar compatibilidad comodín de Unknown, scopes léxicos, CFG, análisis de retornos y contratos con estados explícitos.

## Codegen C

- Listas usaban `double*`, no eran genéricas.
- `va_arg(double)` para todos los elementos no era válido para todos los tipos.
- `realloc` se asignaba directamente sin tratar fallos.
- Gestión manual de memoria sin estrategia de liberación visible.
- Retornos de función usaban `double` independientemente del tipo.
- Identificadores se insertaban directamente en nombres C.
- Escaping de literales limitado.
- No se emitían prototipos antes de definiciones.
- Aserciones de contratos no sustituían verificación estática y podían carecer de contexto correcto.

**Decisión v6:** MIR tipada, runtime seguro, identificadores/literales escapados, prototipos, tests de comportamiento y manejo de errores.

## CLI

- No se comprobaba el código de salida del proceso generado.
- Temporales construidos en `/tmp` con PID, sin directorio privado seguro.
- Algunas rutas de error usaban `expect` y terminaban en panic.
- Se podía anunciar ejecución sin validar el resultado.

**Decisión v6:** códigos de salida propagados, temporales únicos/privados, limpieza garantizada y diagnósticos.

## Afirmaciones v5

No heredar como garantías de v6 las afirmaciones “verificado”, “sin unsafe” o “sin runtime” sin pruebas.

## Prioridad de corrección

1. diagnósticos y spans;
2. parser recuperable;
3. scopes y tipos;
4. CFG/retornos;
5. contratos honestos;
6. runtime/ownership;
7. backend C seguro;
8. CLI y tests end-to-end.
