# Aflyx v6 — Núcleo del lenguaje

**Estado:** especificación de diseño; la gramática del subconjunto implementado está en [`02_LANGUAGE_GRAMMAR.md`](02_LANGUAGE_GRAMMAR.md). La semántica y las features futuras siguen sujetas a parser, checker y pruebas. La especificación maestra `00_MASTER_SPEC.md` prevalece ante contradicciones.

## Convenciones

- Palabras clave en español inicialmente; bibliotecas pueden usar nombres internacionales.
- Indentación significativa en bloques normales; `:` abre bloque.
- No se exige `hacer` ni `fin` para cada bloque; `; ` no es obligatorio.
- Comentario de línea con `#`.
- Cadenas entre comillas dobles; escapes definidos inicialmente: `\0`, `\n`, `\r`, `\t`, `\"`, `\\` y `\u{HEX}` (1–6 dígitos, escalar Unicode válido).
- Identificadores: Unicode XID_Start/XID_Continue (UAX #31), `_` permitido al inicio y normalización NFC para comparación/resolución. Los spans conservan offsets UTF-8 de la grafía original. No se admiten controles bidi/invisibles ni whitespace Unicode como separador de código; la política de confusables visuales y seguridad de comentarios sigue pendiente.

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

La sintaxis requiere/garantiza se parsea, tipa y baja a contratos MIR. El generador de VCs es experimental: cubre rutas acíclicas y abstracciones conservadoras; no demuestra aritmética general ni invariantes de bucle.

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

La concatenación `Texto + Texto` está implementada y comprobada por semántica/HIR; no se permite mezclar texto y números con `+`. Las cláusulas requiere/garantiza se preservan en HIR/MIR y alimentan el generador experimental de VCs. finito(x) expresa finitud y abs(x) permite cotas de magnitud en contratos. No deben confundirse con los efectos necesita/falla.

- `let` inmutable; `var` mutable explícito.
- Reasignar un `let` es error.
- No permitir shadowing accidental silencioso.
- Parámetros tipados.
- Retorno inferido solo en funciones privadas/locales cuando no comprometa interfaces públicas. En el modelo actual, las funciones sin modificador de exportación son privadas al módulo: el tipo se infiere entre retornos y llamadas; sin retornos de valor se infiere Unidad; una dependencia recursiva sin tipo resoluble exige anotación explícita.
- **Objetivo normativo:** toda función definida por el usuario declarará `requiere` y `garantiza`; cuando no exista condición adicional, se escribirá `verdadero`. La implementación actual acepta y tipa cláusulas presentes, pero aún no exige su presencia en funciones heredadas ni verifica sus obligaciones. Funciones externas/intrínsecas requerirán contratos en declaración o manifiesto confiable.

## Tipos objetivo

- `Unidad`, `Booleano`, `Caracter`, `Texto`, `Bytes`.
- Entero8/16/32/64/128, Natural, EnteroArbitrario y Racional.
- Decimal32/64 con literales explícitos como 1.25d32 y 1.25d64; no existe todavía un alias genérico Decimal.
- Real32/64, Complejo64/128, Intervalo32/64 y CuantizadoInt4/Int8/Natural8.

Constructores tipados disponibles:

```aflyx
let precio: Decimal32 = 12.50d32
let z: Complejo128 = Complejo128(1.0, -2.0)
let rango: Intervalo64 = Intervalo64(-1.0, 1.0)
let q: CuantizadoInt8 = CuantizadoInt8(-12, 0.125, 0)
let fraccion: Racional = Racional(1, 3)
```

Los sufijos decimales fijan la precisión y no se convierten implícitamente entre sí. Los complejos exigen dos componentes de precisión coincidente. Los intervalos comprueban estáticamente el orden de extremos constantes. Los cuantizados exigen raw, scale y zero_point constantes, con escala positiva/finita y rangos válidos; su aritmética sigue rechazada hasta disponer de runtime/kernels.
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

El alcance matemático completo y la arquitectura de IA se especifican en `08_SCIENTIFIC_COMPUTING_AND_AI.md`. El parser/checker conecta enteros, racionales, decimales, IEEE-754, complejos, intervalos y cuantizados a AST/HIR/MIR, con promociones conservadoras y conversiones explícitas. El lexer reconoce literales radix, exponentes y sufijos decimales. La ejecución de estos dominios en runtime/backend sigue pendiente; unidades, tensores, cálculo simbólico y otros dominios científicos aún requieren integración fuente.


## 11. Rendimiento como propiedad del lenguaje

Aflyx debe combinar compilación rápida con ejecución nativa de alto rendimiento sin debilitar la semántica.

- Las abstracciones de alto nivel deben bajar a representaciones eficientes; el coste se mide y se elimina en compilación solo si no cambia el significado.
- Contratos, efectos, ownership, errores y dimensiones/unidades permanecen visibles para análisis y optimización. Solo se elimina una comprobación si el compilador la demuestra; UNKNOWN no es prueba.
- Enteros exactos, aproximados, decimales, racionales, intervalos y cuantizados mantienen precisión, overflow, redondeo y error. Todo fast path preserva esas reglas o usa fallback explícito.
- El compilador reutiliza resultados entre etapas y evita volver a analizar o bajar la misma unidad en un comando.
- La compilación incremental usa hashes de contenido y dependencias semánticas; una modificación invalida consumidores transitivos.
- La paralelización mantiene semántica y diagnósticos deterministas.
- Las optimizaciones se validan frente a O0/intérprete con pruebas diferenciales.
- La velocidad se mide por separado para compilación, ejecución, memoria y tamaño de artefactos en hardware/targets identificados.
