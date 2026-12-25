# Aflyx v6 — Núcleo del lenguaje

**Estado:** especificación de diseño; la gramática y semántica finales se validan con parser, checker y pruebas. La especificación maestra `00_MASTER_SPEC.md` prevalece ante contradicciones.

## Convenciones

- Palabras clave en español inicialmente; bibliotecas pueden usar nombres internacionales.
- Indentación significativa en bloques normales; `:` abre bloque.
- No se exige `hacer` ni `fin` para cada bloque; `; ` no es obligatorio.
- Comentario de línea con `#`.
- Identificadores Unicode requieren reglas de normalización. La primera implementación puede restringirlos a ASCII con diagnóstico claro.

Ejemplo:

```aflyx
modulo ejemplo

funcion doble(x: Entero64) -> Entero64:
    requiere verdadero
    garantiza resultado == x * 2
    retornar x * 2

principal:
    decir(doble(21))
```

La sintaxis `requiere`/`garantiza` es aceptada por el parser y sus expresiones se comprueban como Booleano; todavía no se convierten en VCs ni se demuestran.

## Declaraciones y funciones

```aflyx
const MAX_INTENTOS: Entero32 = 5
let nombre = "Aflyx"
var contador: Entero32 = 0

funcion saludar(nombre: Texto) -> Texto:
    requiere verdadero
    garantiza resultado == "Hola, " + nombre
    retornar "Hola, " + nombre
```

La concatenación `Texto + Texto` está implementada y comprobada por semántica/HIR; no se permite mezclar texto y números con `+`. Las cláusulas `requiere`/`garantiza` se parsean y tipan; todavía no se prueban ni se bajan a MIR. No deben confundirse con los efectos `necesita`/`falla`.

- `let` inmutable; `var` mutable explícito.
- Reasignar un `let` es error.
- No permitir shadowing accidental silencioso.
- Parámetros tipados.
- Retorno inferido solo en funciones privadas/locales cuando no comprometa interfaces públicas. En el modelo actual, las funciones sin modificador de exportación son privadas al módulo: el tipo se infiere entre retornos y llamadas; sin retornos de valor se infiere Unidad; una dependencia recursiva sin tipo resoluble exige anotación explícita.
- **Objetivo normativo:** toda función definida por el usuario declarará `requiere` y `garantiza`; cuando no exista condición adicional, se escribirá `verdadero`. La implementación actual acepta y tipa cláusulas presentes, pero aún no exige su presencia en funciones heredadas ni verifica sus obligaciones. Funciones externas/intrínsecas requerirán contratos en declaración o manifiesto confiable.

## Tipos objetivo

- `Unidad`, `Booleano`, `Caracter`, `Texto`, `Bytes`.
- `Entero8/16/32/64/128`, `Natural`.
- `Decimal32/64` y `Decimal` son tipos objetivo; no se aceptan hasta fijar representación, precisión y overflow mediante ADR. Los literales decimales se rechazan explícitamente mientras tanto.
- `Lista<T>`, `Vector<T>`, `Mapa<K,V>`, `Conjunto<T>`, `Tupla<...>`.
- `Opcion<T>`, `Resultado<T,E>`.
- `Struct`, `Enum`, `Trait`, genéricos y tipos refinados.

No usar `Unknown` permisivo como característica final. Literales numéricos tendrán reglas de inferencia y overflow explícitas. Conversiones potencialmente peligrosas requieren conversión explícita o resultado comprobable.

## Control de flujo y pattern matching

```aflyx
si edad >= 18:
    decir("Adulto")
sino:
    decir("Menor")

para item en elementos:
    procesar(item)

coincidir respuesta:
    Ok(valor) => usar(valor)
    Error(error) => informar(error)
```

El parser debe recuperar errores y reportar varios diagnósticos sin abortar.

## Errores

Errores recuperables mediante `Resultado<T,E>`; `?` propaga errores compatibles. No se convierte automáticamente un error en valor por ignorarlo. Excepciones, si se incorporan, tendrán semántica separada y explícita.

## Módulos

```aflyx
modulo app.usuarios
usar std.net.http
usar shared.modelo.Usuario

publico funcion obtener_usuario(id: Entero64) -> Resultado<Usuario, Error>:
    requiere id > 0
    garantiza resultado.es_ok()
    ...
```

Resolver paquetes, visibilidad, ciclos, inicialización estática, ABI y versionado necesitan especificación adicional.

## Memoria

- Valores ordinarios gestionados automáticamente.
- Recursos con destructor mediante RAII.
- Préstamos compartidos inmutables y mutables exclusivos.
- Sin aliasing mutable inseguro en código safe.
- Lifetimes inferidos cuando sea posible; anotaciones explícitas para casos avanzados.
- `unsafe` no forma parte del código safe; si se introduce, queda encapsulado y auditado.
- `no_std` y allocator custom son objetivos posteriores.

## Concurrencia

`async/await`, tareas estructuradas, cancelación, propagación de errores, canales tipados, mutex/RWLock y atomics con reglas definidas. Comprobar `Send/Sync` o equivalentes. No prometer ausencia total de data races hasta que el modelo y sus tests lo justifiquen.

## Interoperabilidad

FFI requiere contrato de ownership, representación, alineación, errores y threading. No pasar objetos gestionados por Aflyx a C sin una frontera explícita y comprobada.

## Matemática y computación científica

El alcance matemático completo y la arquitectura de IA se especifican en `08_SCIENTIFIC_COMPUTING_AND_AI.md`. El parser/checker actual amplía las expresiones enteras con potencia, división de piso, desplazamientos y operadores bitwise. El lexer reconoce además literales hex/bin/oct, separadores y exponentes, y notación Unicode de lógica, conjuntos, cálculo y álgebra lineal.

La semántica fuente de reales, complejos, racionales, unidades, colecciones matemáticas y tensores sigue pendiente de integración completa en AST/HIR/MIR. No se debe inferir que un token o un tipo de metadatos equivale a una característica de lenguaje disponible.
