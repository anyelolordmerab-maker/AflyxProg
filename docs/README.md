# Aflyx — documentación del proyecto

## Fuente única de alcance y estado

- [Roadmap maestro único](ROADMAP_MASTER.md): visión, arquitectura, orden determinista, alcance total de cada bloque/subbloque, criterios de aceptación, estados reales, evidencias y comparación con otros lenguajes.

El resto de documentos son especificaciones o referencias técnicas subordinadas. No deben mantener estados o roadmaps paralelos.

## Especificaciones técnicas

1. [Especificación del lenguaje](00_MASTER_SPEC.md)
2. [Núcleo del lenguaje](01_LANGUAGE_CORE.md)
3. [Backend nativo y codegen](11_NATIVE_CODEGEN.md)
4. [Modelo numérico](adr/ADR-001-numeric-model.md)
5. [Computación científica e IA](08_SCIENTIFIC_COMPUTING_AND_AI.md)
6. [Estudio de referencias](09_REFERENCE_STUDY.md)
7. [Soporte de plataformas](PLATFORM_SUPPORT.md)
8. [Frontend actual](FRONTEND_03.md)

## Reglas de contribución

- GitHub es la fuente de verdad del código y del historial.
- No ejecutar Actions desde Termux ni exigir comandos locales para avanzar.
- Rust es el lenguaje inicial del compilador; el backend final y la arquitectura de codegen pertenecen a Aflyx.
- HIR y MIR se conservan; el backend consume MIR verificada y nunca genera directamente desde AST.
- Cranelift puede usarse como proveedor AOT temporal, no como sustituto del backend propio final.
- Android ARM64/Bionic debe preservarse; cross-compilation no demuestra ejecución nativa Termux.
- No afirmar una capacidad sin código, pruebas y evidencia del SHA exacto.
- No abrir runs especulativos. Agrupar cambios y validar el SHA final.
