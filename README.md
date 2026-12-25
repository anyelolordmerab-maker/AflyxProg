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

El frontend actual incluye lexer/parser con límites de profundidad y corpus adversarial, resolución léxica de símbolos, tipos enteros/texto y retorno inferido, efectos tipados, CFG/dataflow, inicialización definida, análisis de intervalos y SAT proposicional conservador, HIR tipada y MIR tipada con lowering HIR→MIR, parámetros de bloque SSA y verificador de invariantes. `aflyx check` ejecuta semántica, HIR, lowering/verificación MIR y validación CFG. El análisis DBM se integra con CFG e intervalos para restricciones de diferencias; el dominio de congruencias existe con análisis propio, pero todavía no forma un producto reducido con intervalos/DBM. **Siguen pendientes** backend C/runtime, ownership/borrowing/lifetimes, contratos verificables completos, SMT aritmético, cuantificadores, sistema de paquetes, concurrencia, optimizador y UI-IR/IDE. SAT es proposicional, no SMT ni un verificador formal completo. La compilación Android CI es cross-check Bionic y no demuestra ejecución nativa Termux. Consulta [docs/IMPLEMENTATION_STATUS.md](docs/IMPLEMENTATION_STATUS.md) para el estado preciso.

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
