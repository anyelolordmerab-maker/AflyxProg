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

El frontend actual incluye lexer/parser con spans y recuperación, CFG/dataflow, HIR, MIR/SSA verificada y checker matemático con intervalos, DBM y congruencias; DBM+congruencias ya tiene reducción parcial por igualdades y constantes. SAT proposicional es fallback conservador. `requiere`/`garantiza` se preservan y tipan en HIR. `aflyx verify` ofrece una comprobación conservadora: postcondiciones de retorno directo, precondiciones en llamadas con argumentos concretos y descarga proposicional de VCs en funciones con varias rutas acíclicas cuando todas las obligaciones son tautologías de una abstracción conservadora; las llamadas opacas, ciclos y casos que requieren teoría aritmética quedan `UNKNOWN`. Los contratos ya se bajan a metadatos tipados de MIR y `mir::vc` genera fórmulas por retorno en caminos acíclicos, con sustitución SSA y condiciones de camino. El comando `aflyx vc` imprime las fórmulas generadas y las marca explícitamente como no demostradas. El generador MIR se integra de forma limitada en `aflyx verify`: descarga únicamente VCs cuyas negaciones son UNSAT en la abstracción proposicional; no descarga con SMT ni razona aritmética general. Marca los ciclos como incompletos hasta tener invariantes y no produce certificados. **Siguen pendientes** ownership/borrowing/lifetimes, backend C/runtime, paquetes/stdlib, concurrencia, optimizador, UI-IR/IDE y auto-hospedaje. Android CI es cross-check Bionic, no ejecución nativa Termux. Consulta [docs/IMPLEMENTATION_STATUS.md](docs/IMPLEMENTATION_STATUS.md) y [docs/09_REFERENCE_STUDY.md](docs/09_REFERENCE_STUDY.md).

## Matemáticas y multimedia

- [Matemáticas, cálculo y verificación formal](docs/07_MATHEMATICS_AND_FORMAL_VERIFICATION.md)
- [UI/UX, TUI, gráficos 2D/3D y multimedia](docs/08_UI_GRAPHICS_AND_MULTIMEDIA.md)

La crate `aflyx::math` ya ofrece racionales exactos checked, conjuntos finitos, divisibilidad, congruencia modular y cuantificadores sobre dominios finitos. El lexer reconoce además operadores estructurales y símbolos matemáticos Unicode. Todavía no son construcciones disponibles en programas fuente: faltan parser, tipos, checker y lowering de esas expresiones. Estos avances no equivalen a cálculo simbólico, SMT ni lógica de primer orden completa. El estado real se mantiene en `docs/IMPLEMENTATION_STATUS.md`.

## Documentación

- [Índice y reglas de contribución](docs/README.md)
- [Especificación maestra](docs/00_MASTER_SPEC.md)
- [Decisiones de arquitectura](docs/DECISIONS.md)
- [Estado de implementación](docs/IMPLEMENTATION_STATUS.md)
- [Frontend](docs/FRONTEND_03.md)
- [Plataformas](docs/PLATFORM_SUPPORT.md)

## Desarrollo

GitHub es la fuente de verdad y GitHub Actions ejecuta CI. No se requiere ejecutar Actions en Termux. Android ARM64/Bionic debe seguir siendo compatible; no asumir glibc ni proot. La comprobación CI Android es compilación cruzada y no demuestra ejecución nativa dentro de Termux.

- `docs/08_SCIENTIFIC_COMPUTING_AND_AI.md` — catálogo matemático, tipos numéricos, tensores, autodiferenciación, IA, GPU e interoperabilidad.

### Nuevos fundamentos científicos (experimentales)

Se añadieron módulos internos para cálculo simbólico y derivación, unidades SI y cantidades dimensionales, y semántica de metadatos tensoriales (shapes, broadcasting, batch matmul, convolución, reducción y transformaciones), además de dual numbers y tipos numéricos orientados a ML. El lexer amplía literales radix/exponentes y notación matemática; parser/checker incorporan potencia entera, división de piso, shifts y operadores bitwise.

Esto no significa que Aflyx ya entrene modelos, ejecute tensores, genere kernels CUDA o implemente bindings PyTorch/Python. Son fundamentos y análisis de formas; esas capacidades requieren runtime, AD reverse-mode, kernels, FFI y pruebas en hardware. Ver el estado detallado en `docs/08_SCIENTIFIC_COMPUTING_AND_AI.md`.

- [Arquitectura de la plataforma matemática y científica](docs/10_MATHEMATICAL_PLATFORM_ARCHITECTURE.md) — capas, dominios, contratos científicos, coste y fases de integración.


- [Estado de implementación](IMPLEMENTATION_STATUS.md) — capacidades conectadas, experimentales y pendientes.
- [ADR-001: modelo numérico](docs/adr/ADR-001-numeric-model.md) — dominios, promociones, conversiones y contratos.
