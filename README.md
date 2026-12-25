# Aflyx

Aflyx es un lenguaje de programación generalista, multiparadigma, seguro por defecto y con objetivos de verificación estática y rendimiento competitivo.

**La especificación normativa está en [docs/00_MASTER_SPEC.md](docs/00_MASTER_SPEC.md).**

## Arquitectura acordada

- Compilador inicial escrito en Rust.
- Primer backend de Aflyx: generación de C portable.
- HIR/MIR propias e independientes del backend.
- Checker central con contratos, refinamientos y obligaciones de prueba.
- Efectos tipados y concurrencia estructurada.
- Optimizador propio sobre MIR.
- Linux x86_64 y Android ARM64/Bionic como targets iniciales.

## Estado

El frontend actual incluye lexer/parser con límites de profundidad y corpus adversarial, resolución léxica de símbolos, tipos enteros/texto y retorno inferido, efectos tipados, CFG/dataflow, inicialización definida, HIR tipada y MIR tipada con lowering HIR→MIR, SSA por parámetros de bloque y verificador. `aflyx check` ejecuta semántica, HIR, MIR y CFG. El checker combina intervalos, DBM y congruencias para analizar condiciones y factibilidad de ramas; SAT proposicional actúa como fallback para lógica booleana pura. Los dominios todavía no forman un producto reducido completo y no hay SMT aritmético ni contratos verificables. **Siguen pendientes** backend C/runtime, ownership/borrowing/lifetimes, cuantificadores, paquetes/stdlib, concurrencia, optimizador y UI-IR/IDE. Android CI es cross-check Bionic, no ejecución nativa Termux. Consulta [docs/IMPLEMENTATION_STATUS.md](docs/IMPLEMENTATION_STATUS.md) y [docs/09_REFERENCE_STUDY.md](docs/09_REFERENCE_STUDY.md).

## Matemáticas y multimedia

- [Matemáticas, cálculo y verificación formal](docs/07_MATHEMATICS_AND_FORMAL_VERIFICATION.md)
- [UI/UX, TUI, gráficos 2D/3D y multimedia](docs/08_UI_GRAPHICS_AND_MULTIMEDIA.md)

Estos documentos definen objetivos y fases; no implican que las capacidades futuras estén implementadas. El estado real se mantiene en `docs/IMPLEMENTATION_STATUS.md`.

## Documentación

- [Índice y reglas de contribución](docs/README.md)
- [Especificación maestra](docs/00_MASTER_SPEC.md)
- [Decisiones de arquitectura](docs/DECISIONS.md)
- [Estado de implementación](docs/IMPLEMENTATION_STATUS.md)
- [Frontend](docs/FRONTEND_03.md)
- [Plataformas](docs/PLATFORM_SUPPORT.md)

## Desarrollo

GitHub es la fuente de verdad y GitHub Actions ejecuta CI. No se requiere ejecutar Actions en Termux. Android ARM64/Bionic debe seguir siendo compatible; no asumir glibc ni proot. La comprobación CI Android es compilación cruzada y no demuestra ejecución nativa dentro de Termux.
