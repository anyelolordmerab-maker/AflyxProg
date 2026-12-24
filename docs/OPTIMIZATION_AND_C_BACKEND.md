# Aflyx — Diseño del optimizador propio y backend C

**Estado:** diseño normativo propuesto para v6. No describe funcionalidades ya implementadas. La implementación debe llegar después de estabilizar semántica, resolución de símbolos, HIR y MIR.

## 1. Decisiones no negociables

1. El compilador anfitrión se implementa inicialmente en Rust.
2. El primer backend de Aflyx será generación de C portable. Rust no sustituye al backend C.
3. La IR de Aflyx será independiente de C, LLVM y de cualquier compilador anfitrión.
4. Las optimizaciones propias operan sobre HIR/MIR antes de emitir C. GCC/Clang serán una segunda capa de optimización, no el optimizador de Aflyx.
5. Ninguna optimización puede cambiar la semántica de overflow, errores, efectos, orden observable, aliasing o concurrencia.
6. Las transformaciones deben ser deterministas, comprobables y reversibles mediante diagnósticos de optimización.
7. No se declara implementado un pase hasta tener pruebas unitarias, pruebas diferenciales y evidencia de mejora en benchmarks.

## 2. Arquitectura del pipeline

```text
Fuente Aflyx
  -> Lexer / Parser / AST
  -> resolución de nombres y tipos
  -> checker: flujo, efectos, contratos y refinamientos
  -> HIR
  -> MIR tipada y validada
  -> análisis de datos y alias
  -> optimizador Aflyx (pases propios)
  -> MIR verificada
  -> backend C portable
  -> compilador C del target
  -> ejecutable
```

El checker y el optimizador comparten hechos demostrados, pero no se confunden: una optimización nunca convierte una propiedad desconocida en una garantía de seguridad.

## 3. Representación intermedia

La MIR debe ser explícita y tipada:

- bloques básicos y terminadores explícitos;
- valores SSA y phi-nodes o bloques de parámetros;
- tipos enteros con ancho y signedness;
- operaciones con semántica de overflow explícita;
- cargas, stores, préstamos y regiones de memoria identificables;
- llamadas con efectos declarados;
- operaciones de control de errores y propagación;
- spans de origen conservados para diagnósticos;
- invariantes verificables antes y después de cada pase.

La MIR no debe contener detalles de sintaxis ni construcciones propias de C. La lowering de AST a HIR/MIR conserva la semántica, no la forma textual.

## 4. Pases propios, por etapas

### Nivel A — base segura (primero)

- Simplificación de CFG y eliminación de bloques inalcanzables.
- Propagación de constantes y evaluación constante.
- SCCP (Sparse Conditional Constant Propagation).
- Eliminación de código muerto (DCE) guiada por efectos.
- Simplificación algebraica solo cuando overflow y tipos hacen válida la identidad.
- Copy propagation y eliminación de asignaciones redundantes.
- CSE local y global / GVN con claves tipadas.
- Simplificación de ramas y de booleanos.

### Nivel B — análisis global

- Live-variable y reaching-definitions sobre MIR.
- Dominadores, postdominadores y loops naturales.
- Análisis de intervalos y rangos por anchura/signedness.
- Análisis de nullability y estados de variantes.
- Escape analysis y clasificación stack/heap.
- Alias analysis basado en ownership/borrowing y regiones.
- Análisis de efectos, lectura/escritura y pureza.
- Dependencias de memoria y orden observable.

### Nivel C — rendimiento

- LICM (loop-invariant code motion), solo con dominancia y efectos probados.
- Strength reduction e induction-variable simplification.
- Eliminación de bounds checks cuando el rango demuestra seguridad.
- Eliminación de checks redundantes de overflow/null/tag.
- Inlining con presupuesto de tamaño, coste y frecuencia.
- Devirtualización y especialización de genéricos cuando no rompan ABI ni code size.
- Stack-slot coloring y eliminación de temporales.
- Scalar replacement of aggregates.
- Vectorización automática cuando alineación, aliasing y dependencias estén demostrados.
- Tail-call optimization cuando ABI y semántica lo permitan.

### Nivel D — optimización guiada

- PGO opcional, con perfiles reproducibles y explícitos.
- Heurísticas de inlining y layout guiadas por perfiles.
- Optimización de tamaño para binarios pequeños.
- Caché incremental por hash de unidad, dependencias, opciones y versión del compilador.
- Reutilización de análisis y artefactos cuando las dependencias no cambian.

## 5. Seguridad semántica de las optimizaciones

- Los enteros no pueden asumir overflow indefinido de C. Aflyx fija primero si cada operación es checked, wrapping o saturating.
- El backend C debe evitar comportamiento indefinido de C incluso cuando el programa Aflyx sea válido.
- No se reordenan operaciones con efectos observables o errores posibles sin prueba de equivalencia.
- DCE conserva I/O, mutaciones observables, sincronización, liberaciones y errores.
- LICM no mueve operaciones que puedan fallar fuera del camino original.
- Bounds-check elimination exige prueba de rango válida en todos los caminos.
- Vectorización exige ausencia demostrada de dependencias/alias conflictivo o versionado con guardas.
- Las optimizaciones que dependan de una hipótesis runtime deben emitir guardas y fallback semánticamente equivalente.
- Cada pase valida sus precondiciones y postcondiciones de MIR en builds de desarrollo.

## 6. Niveles de optimización y explicabilidad

Interfaz objetivo:

- `-O0`: MIR casi directa, máxima facilidad de depuración.
- `-O1`: pases locales y CFG seguros.
- `-O2`: análisis global, GVN, LICM y eliminación de checks probados.
- `-O3`: inlining, especialización y vectorización conservadora.
- `-Os` / `-Oz`: prioridad a tamaño.
- `--explain-opt`: explicar qué pase cambió qué operación y por qué.
- `--emit-mir` y `--verify-mir`: inspección y validación de la IR.
- `--opt-stats`: conteos y tiempos por pase.

Cada transformación debe poder registrarse con función, bloque, origen, pase, decisión y motivo. En modo debug se conserva suficiente trazabilidad para relacionar MIR optimizada con el código fuente.

## 7. Backend C

El backend C es el primer destino nativo decidido para v6, pero **todavía no está implementado en la base actual**.

Requisitos del backend:

- consumir MIR, nunca emitir C directamente desde AST;
- mapear tipos Aflyx a representaciones C explícitas y validadas;
- generar nombres C únicos y deterministas;
- escapar correctamente identificadores y literales;
- emitir declaraciones/prototipos antes de usos cuando sea necesario;
- representar resultados, errores y control de flujo sin casts inseguros;
- runtime pequeño con allocator, strings, colecciones y soporte de errores según el ABI;
- evitar UB de C y comprobar fallos de asignación;
- ABI documentada para FFI;
- pruebas golden de C emitido y pruebas end-to-end ejecutando los binarios.

El estándar C concreto (C11/C17 u otro subconjunto compatible) se fijará mediante pruebas de toolchains Linux y Android; no se asumirá disponibilidad de extensiones de GCC.

## 8. Checker, contratos y optimizador

El checker estilo Rattle genera obligaciones de prueba y estados explícitos:

- PROBADO;
- REFUTADO, con contraejemplo;
- DESCONOCIDO;
- ERROR de programa.

El análisis abstracto (intervalos, nullability, estados de variantes, efectos) puede demostrar que una comprobación runtime es redundante. Solo entonces el optimizador puede eliminarla. DESCONOCIDO nunca autoriza eliminar una comprobación.

Los efectos tipados inspirados en Blood forman parte de las firmas y alimentan DCE, CSE, LICM y reordenamiento. Una función con efectos desconocidos se trata conservadoramente como impura.

## 9. Compatibilidad y targets

- La compilación del compilador Rust para Android ARM64/Bionic se valida separadamente.
- El backend C debe producir C portable y probarse con toolchains reales para Linux y Android.
- Una comprobación cruzada de target no equivale a ejecutar el binario en Android.
- No se exige ejecutar GitHub Actions en Termux.
- No se permite asumir glibc, proot ni APIs exclusivas de escritorio en runtime o backend.

## 10. Criterios de aceptación

Cada pase requiere:

1. pruebas de unidad de la transformación;
2. pruebas de propiedades de preservación semántica;
3. tests negativos para overflow, alias, efectos y errores;
4. comparación diferencial optimizado/no optimizado;
5. benchmarks antes/después con casos representativos;
6. verificación de MIR antes y después;
7. CI verde en Linux y check del target Android;
8. actualización del estado de implementación solo después de cumplir lo anterior.

No se perseguirá una cifra de rendimiento sin benchmark reproducible. El objetivo es que Aflyx obtenga mejoras reales, medibles y explicables, sin sacrificar seguridad ni portabilidad.
