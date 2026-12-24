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

El repositorio implementa actualmente una parte del frontend, análisis semántico básico, CFG y análisis de flujo de datos inicial. **Existe una HIR estructural tipada inicial; todavía no existe MIR, backend C, checker formal completo ni optimizador.** Consulta [docs/IMPLEMENTATION_STATUS.md](docs/IMPLEMENTATION_STATUS.md) para el estado preciso.

## Documentación

- [Índice y reglas de contribución](docs/README.md)
- [Especificación maestra](docs/00_MASTER_SPEC.md)
- [Decisiones de arquitectura](docs/DECISIONS.md)
- [Estado de implementación](docs/IMPLEMENTATION_STATUS.md)
- [Frontend](docs/FRONTEND_03.md)
- [Plataformas](docs/PLATFORM_SUPPORT.md)

## Desarrollo

GitHub es la fuente de verdad y GitHub Actions ejecuta CI. No se requiere ejecutar Actions en Termux. Android ARM64/Bionic debe seguir siendo compatible; no asumir glibc ni proot.
