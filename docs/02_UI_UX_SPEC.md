# Aflyx v6 — UI/UX como subsistema de primera clase

**Estado:** objetivos arquitectónicos; no existe todavía UI-IR ni runtime UI.

## Principios

1. UI/UX pertenece al lenguaje y al ecosistema estándar; no es una capa textual pegada.
2. El núcleo del lenguaje no depende de un renderer gráfico.
3. La UI debe ser declarativa, componible, accesible y reactiva.
4. Estado, efectos, tareas y ciclo de vida deben respetar ownership y concurrencia.
5. Los renderers son backends separados del frontend del lenguaje.

## Capacidades objetivo

- Árbol de componentes y composición.
- Layout flexible y constraints.
- Estilos, temas, tokens y adaptación a densidades.
- Estado reactivo y actualizaciones deterministas.
- Eventos, acciones y navegación.
- Formularios y validación.
- Accesibilidad semántica, teclado, lectores de pantalla y escalado.
- Animaciones y transiciones con presupuesto.
- Recursos multimedia y carga asíncrona.
- Localización e internacionalización.
- Testing de componentes, interacción y snapshots.
- Integración con APIs nativas mediante adaptadores explícitos.

## Arquitectura prevista

```text
Aflyx UI source
  -> UI frontend / semantic checks
  -> UI-IR independiente
  -> layout + state + event runtime
  -> renderer adapter
       -> terminal/TUI
       -> desktop/native
       -> web
       -> Android
```

UI-IR debe modelar identidad, estado, propiedades, eventos y efectos sin depender de un toolkit específico. Los adaptadores pueden usar toolkits del sistema, pero no filtrar sus detalles al lenguaje.

## IDE

El IDE inicial previsto es `aide`, una experiencia TUI usable en terminal y especialmente cómoda en Termux. El IDE no es requisito para compilar el lenguaje ni para desarrollar el compilador desde GitHub. Editor gráfico y adaptadores LSP/DAP podrán añadirse después.

## Seguridad

- Handlers declaran efectos/capacidades.
- No ejecutar acciones de UI arbitrarias sin permisos.
- Cancelar tareas al destruir componentes o abandonar scopes.
- Evitar carreras entre estado y eventos.
- No bloquear el hilo de render.
- Accesibilidad es criterio de aceptación, no adorno.

## Estado

Pendiente: UI-IR, runtime, renderer TUI, renderer gráfico/web, sistema de estilos, ciclo de vida, accesibilidad automatizada e IDE `aide`. Ningún ejemplo conceptual equivale a API implementada.
