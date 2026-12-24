# Aflyx v6 — Seguridad, efectos y verificación

**Estado:** diseño objetivo; las garantías descritas no están implementadas en el frontend actual.

## Safe by default

- Ownership y borrowing para prevenir use-after-free, double-free y aliasing mutable inseguro.
- Sin data races en código safe, sujeto a un modelo formal de concurrencia.
- Sin punteros crudos ni gestión manual de memoria en código safe.
- `unsafe` confinado a fronteras pequeñas, explícitas y auditables.
- RAII para recursos con destrucción determinista.
- FFI con contratos de ownership, layout, alineación, errores y threading.
- Overflow definido: checked, wrapping o saturating según tipo/operación.
- Ninguna optimización puede explotar UB de C para alterar semántica Aflyx.

## Efectos y capacidades — influencia Blood

Las funciones declaran capacidades requeridas mediante `necesita` (por ejemplo Fs, Net, Clock, Process) y errores posibles mediante `falla`. El checker valida propagación y permisos en cada llamada. Efectos desconocidos se tratan como impuros y conservadores. No hay permisos globales implícitos.

## Contratos — influencia Rattle

Funciones declaran precondiciones `requiere` y postcondiciones `garantiza`; bucles declaran `invariante`; tipos pueden incorporar refinamientos. El checker produce obligaciones de prueba y distingue:

- PROBADO: demostración válida bajo semántica definida.
- REFUTADO: contraejemplo concreto.
- DESCONOCIDO: no se pudo probar ni refutar.
- ERROR: programa mal formado o regla estática violada.

DESCONOCIDO nunca significa correcto y nunca autoriza eliminar un guard/check. Si no se demuestra una propiedad, puede mantenerse un check runtime equivalente.

## Motor de verificación por etapas

1. Análisis de flujo, constantes y estados.
2. Intervalos y rangos.
3. Propagación de restricciones y refinamientos.
4. Verification conditions.
5. Solver SMT opcional (por ejemplo Z3) detrás de una interfaz.
6. Asistencia de pruebas más expresiva cuando el coste sea razonable.

El checker básico debe ser útil offline y no depender obligatoriamente de AnTT ni de un servicio cloud.

## Runtime y optimizaciones

- Contratos no demostrados pueden generar comprobaciones runtime.
- Bounds checks solo se eliminan si el rango está probado en todos los caminos.
- DCE conserva I/O, mutaciones, sincronización, errores y liberaciones observables.
- LICM no mueve operaciones que puedan fallar fuera del camino original.
- Reordenamiento requiere análisis de efectos y equivalencia.
- Vectorización requiere ausencia probada de alias/dependencias conflictivas o fallback con guardas.

## Garantías no reclamadas

No afirmar que Aflyx ya es memory-safe, formalmente verificado, data-race-free, seguro en FFI o libre de UB generado hasta que implementación, tests y auditorías demuestren esas propiedades.
