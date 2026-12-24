# Seguridad y verificación de Aflyx

## Objetivo

Aflyx combina dos líneas de diseño complementarias:

- **Rattle:** contratos explícitos, tipos refinados y obligaciones de prueba verificables estáticamente.
- **Blood:** efectos tipados, capacidades explícitas, errores declarados y concurrencia estructurada.

Estas influencias orientan el diseño; Aflyx no copia sus implementaciones ni afirma equivalencia formal con esos lenguajes.

## Efectos tipados — primera etapa

Las funciones pueden declarar:

```aflyx
funcion leer(ruta: Texto) -> Texto necesita Fs falla IoError:
    retornar ruta
```

- necesita enumera capacidades requeridas (por ejemplo Fs, Net, Proceso, Tiempo).
- falla enumera errores que pueden propagarse.
- Una llamada solo es válida si la firma del llamador incluye los efectos declarados por el llamado.
- El checker revisa llamadas anidadas en expresiones y todos los bloques de control.
- La composición entre varios niveles se obtiene validando cada función contra las firmas de sus dependencias.

En esta etapa, los nombres de capacidades y errores son identificadores declarativos; todavía no son tipos nominales ni permisos del sistema operativo. principal actúa como frontera de autoridad del host. La declaración y validación de sus grants explícitos es trabajo posterior.

## Contratos — dirección Rattle

Sintaxis objetivo:

```aflyx
funcion dividir(a: Entero64, b: Entero64) -> Entero64
    requiere b != 0
    garantiza resultado * b == a:
    retornar a / b
```

Los contratos no se considerarán demostrados por aceptar su sintaxis. El plan es:
1. Representar precondiciones y postcondiciones en AST/HIR.
2. Generar obligaciones de verificación.
3. Probar propiedades con análisis de intervalos y restricciones.
4. Eliminar comprobaciones runtime solo cuando exista una prueba válida.
5. Generar comprobaciones runtime cuando la propiedad no pueda demostrarse y la semántica lo permita.

## Seguridad de memoria y concurrencia — dirección Blood/Rust

Objetivos posteriores al checker de efectos:
- Ownership y destrucción determinista (RAII).
- Préstamos compartidos y mutables exclusivos.
- Reglas de aliasing verificadas.
- Lifetimes/regiones inferidas.
- Tareas estructuradas que no escapen de su ámbito.
- Cancelación, errores y canales tipados.
- Garantías de envío/compartición entre hilos verificables.

No se afirmará ausencia de data races ni seguridad de memoria completa hasta implementar el modelo y superar pruebas específicas.

## Reglas de calidad

- Cada efecto nuevo necesita pruebas positivas, negativas, anidadas y de límites.
- No convertir efectos desconocidos en permisos implícitos.
- No tratar una declaración de efecto como enforcement runtime.
- No eliminar checks dinámicos sin prueba estática.
- Documentar límites reales y mantener CI verde antes de integrar a main.

## Inicialización definida

La declaración mutable sin inicializador se escribe `var nombre: Tipo`. El checker exige que toda lectura esté precedida por una escritura en todos los caminos que alcanzan ese punto. El análisis se basa en SymbolId y CFG; las ramas se combinan por intersección y los bucles no se consideran ejecutados al menos una vez. `let` siempre requiere inicializador.

Esta comprobación detecta lecturas potencialmente no inicializadas; no sustituye ownership, préstamos, lifetimes ni garantías de concurrencia.
