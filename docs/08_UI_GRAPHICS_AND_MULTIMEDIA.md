# Aflyx — UI/UX, TUI, gráficos y multimedia verificables

**Estado:** especificación objetivo; no implica que renderers o motores multimedia estén implementados.

## 1. Modelo declarativo compartido
UI, TUI, web, desktop, móvil, gráficos y escenas compartirán un modelo semántico e IR visual con backends especializados. La lógica de negocio no dependerá del renderer. El árbol declarativo define estructura, estado, layout, estilo, accesibilidad, eventos, recursos y restricciones.

Separar modelo/estado, árbol de componentes, layout, estilos, accesibilidad, eventos/foco, renderers y herramientas de inspección/pruebas.

## 2. Verificación de UI/UX
- Tipos de eventos/estado, referencias válidas y transiciones legales.
- Accesibilidad estructural: etiquetas, roles, nombres, foco y navegación por teclado.
- Contraste calculable cuando colores y perfiles están definidos.
- Layout: restricciones satisfechas, tamaños no negativos, límites, ciclos y overflow geométrico.
- Navegación: destinos existentes, rutas alcanzables y autorización.
- Recursos: existencia, formato, dimensiones, permisos y presupuesto de memoria.
- Adaptabilidad probada en viewports y perfiles de terminal definidos.
- Snapshots deterministas donde el backend lo permita.

No se puede demostrar matemáticamente que una interfaz sea bella o intuitiva. Sí se pueden verificar requisitos objetivos, medir heurísticas y realizar pruebas con usuarios; las preferencias humanas no son teoremas.

## 3. TUI
Backend de primera clase: layout por celdas, ancho Unicode y grapheme clusters, colores/capacidades, foco, teclado, scroll, resize, overlays, mouse opcional, salida no interactiva y degradación graceful. Golden tests, simulación de eventos y pruebas con terminales sin color. No asumir soporte universal para Sixel, Kitty graphics o truecolor.

## 4. Diseño 2D
Puntos, vectores, segmentos, Bézier, polígonos, transformaciones afines, matrices homogéneas, coordenadas locales/globales, cajas y regiones. Validar topología, intersecciones, winding, clipping, precisión y unidades. Paths, tipografía, grids, constraints, alineación, capas, máscaras, filtros, color management, ICC y exportación.

## 5. Gráficos 3D
Vectores, matrices, cuaterniones, transformaciones, cámaras, proyecciones, mallas, normales, UV, materiales, luces, escenas, animación, skinning, física y colisiones. Tipos distintos para espacios de coordenadas y unidades. Validar índices, topología cuando proceda, normales finitas, transformaciones, NaN/Inf, memoria y recursos. GPU es backend, no definición semántica.

## 6. Imagen, vídeo y audio
- Imagen: formatos, dimensiones, canales, espacios de color, alpha, metadatos y perfiles.
- Vídeo: timeline, timestamps, timebase racional, frame rate, sincronización A/V, codecs, buffers y composición.
- Audio: sample rate, canales, muestras, latencia, mezcla, filtros, FFT, ventanas y DSP.
- Streaming: backpressure, cancelación, límites de buffers y recuperación de errores.
- Pipeline explícito: decodificar → transformar → procesar → codificar; cada etapa declara formatos, efectos, memoria y errores.

El tiempo multimedia usa ticks enteros/racionales y timebase explícita, no acumulación de floats. El resultado visual puede depender de GPU, drivers y codecs: registrar backend y tolerancias.

## 7. Contratos y efectos
Componentes declaran entradas, salidas, estado, eventos, recursos, efectos y restricciones. Renderers declaran capacidades y límites. Filesystem, cámara, micrófono, red, GPU y dispositivos requieren capacidades explícitas y permisos granulares.

## 8. Arquitectura y pruebas
- UI-IR independiente del lenguaje host y del renderer.
- Renderers separados y feature gates para reducir el binario base.
- TUI sin GPU; web/desktop opcionales; gráficos acelerados opcionales.
- Property tests geométricos, fuzzing de parsers, golden images con tolerancia, accesibilidad y snapshots.
- Tests diferenciales entre renderers para semántica compartida; no exigir igualdad píxel a píxel entre plataformas distintas.
- Benchmarks de latencia, FPS, memoria, recursos, tamaño binario y energía.
- Modo headless CI y reproducción determinista de eventos.

## 9. Fases
1. UI-IR mínimo y layout 1D/2D determinista.
2. Renderer TUI y sistema de eventos/foco.
3. Constraints, accesibilidad y pruebas golden.
4. Renderer web/desktop separado.
5. Geometría 2D, paths y exportación.
6. Recursos de imagen y pipelines.
7. Timeline y vídeo/audio con timebase racional.
8. Escena 3D y renderer GPU opcional.
9. Verificación estática y dinámica de componentes, escenas y pipelines.

Primero se define la semántica común y se prueba un backend mínimo; cada backend adicional debe cumplir los mismos contratos.

## Fuentes técnicas

Los criterios de accesibilidad y patrones interactivos se contrastan con WAI-ARIA y el ARIA Authoring Practices Guide; el mapa completo de fuentes está en [Estudio de fuentes y ejemplos de lenguajes](09_REFERENCE_STUDY.md).
