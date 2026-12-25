# Aflyx

Aflyx es un lenguaje de programación generalista, multiparadigma, seguro por defecto y con objetivos de verificación estática y rendimiento competitivo.

**El alcance, roadmap y estado real único están en [docs/ROADMAP_MASTER.md](docs/ROADMAP_MASTER.md). La especificación técnica del lenguaje está en [docs/00_MASTER_SPEC.md](docs/00_MASTER_SPEC.md).**

## Arquitectura acordada

- Compilador inicial escrito en Rust.
- Backend final propio de Aflyx en Rust; Cranelift puede ser solo un puente AOT temporal. No hay todavía integración MIR→ELF ni enlace.
- ABI C solo como frontera explícita para helpers del runtime cuando sea necesario.
- HIR/MIR propias e independientes del backend.
- Checker central con contratos, refinamientos y obligaciones de prueba.
- Efectos tipados y concurrencia estructurada.
- Optimizador propio sobre MIR.
- Linux x86_64 y Android ARM64/Bionic como targets iniciales.

## Estado real

- **Frontend y semántica: PARCIALES.** Lexer/parser, símbolos, tipos, CFG y diagnósticos cubren un subconjunto creciente; no está cerrada la gramática ni la recuperación completa.
- **HIR/MIR/SSA: EXPERIMENTALES.** Hay lowering y verificación estructural, pero faltan invariantes completos de ownership, memoria y efectos.
- **Checker: PARCIAL/EXPERIMENTAL.** Contratos, SAT proposicional, DBM y congruencias están integrados por etapas; no es SMT aritmético completo ni verificación end-to-end.
- **Modelo numérico: EXPERIMENTAL.** Existen tipos/operaciones para enteros, BigInt, racionales, Decimal32/64, reales IEEE, complejos, intervalos y cuantizados; los cambios recientes aún no han pasado una suite completa verde.
- **Ejecución: EXPERIMENTAL.** aflyx run usa un intérprete MIR acotado. No hay todavía aflyx build/emit-obj, objeto ELF o ejecutable nativo de un programa Aflyx.
- **Backend final: NO IMPLEMENTADO.** La decisión es un backend propio en Rust desde LIR Aflyx; Cranelift solo puede ser un puente temporal, todavía no integrado.
- **Runtime general, stdlib, módulos/paquetes, ownership/borrowing/lifetimes, concurrencia, optimizador, UI-IR, IDE y auto-hospedaje: PENDIENTES o solo especificados.**
- **Android:** cargo check ARM64/Bionic es compilación cruzada; no demuestra ejecución nativa en Termux.

El último CI observado es el run #834 y falló; el run #830 tuvo fallos funcionales. Los commits posteriores de corrección están marcados sin CI y no se presentan como validados. El estado por subbloque, el SHA exacto y los gates están en [docs/ROADMAP_MASTER.md](docs/ROADMAP_MASTER.md).

## Matemáticas y multimedia

- [Matemáticas, cálculo y verificación formal](docs/07_MATHEMATICS_AND_FORMAL_VERIFICATION.md)
- [UI/UX, TUI, gráficos 2D/3D y multimedia](docs/08_UI_GRAPHICS_AND_MULTIMEDIA.md)

La crate aflyx::math ofrece racionales exactos checked, conjuntos finitos, divisibilidad, congruencia modular y cuantificadores sobre dominios finitos. En programas fuente ya se conectan los dominios escalares y sus constructores tipados; eso no implica ejecución en runtime. Otras expresiones matemáticas, cálculo simbólico, unidades, tensores y álgebra lineal fuente siguen pendientes de integración completa. Estos avances no equivalen a SMT aritmético ni lógica de primer orden completa; el estado real se mantiene en docs/ROADMAP_MASTER.md.

## Documentación

- [Índice y reglas de contribución](docs/README.md)
- [Especificación maestra](docs/00_MASTER_SPEC.md)
- [Decisiones de arquitectura](docs/DECISIONS.md)
- [Roadmap maestro y estado real](docs/ROADMAP_MASTER.md)
- [Frontend](docs/FRONTEND_03.md)
- [Plataformas](docs/PLATFORM_SUPPORT.md)

## Desarrollo

GitHub es la fuente de verdad y GitHub Actions ejecuta CI. No se requiere ejecutar Actions en Termux. Android ARM64/Bionic debe seguir siendo compatible; no asumir glibc ni proot. La comprobación CI Android es compilación cruzada y no demuestra ejecución nativa dentro de Termux.

- `docs/08_SCIENTIFIC_COMPUTING_AND_AI.md` — catálogo matemático, tipos numéricos, tensores, autodiferenciación, IA, GPU e interoperabilidad.

### Nuevos fundamentos científicos (experimentales)

Se añadieron módulos internos para cálculo simbólico y derivación, unidades SI y cantidades dimensionales, y semántica de metadatos tensoriales (shapes, broadcasting, batch matmul, convolución, reducción y transformaciones), además de dual numbers y tipos numéricos orientados a ML. El lexer amplía literales radix/exponentes y notación matemática; parser/checker incorporan potencia entera, división de piso, shifts y operadores bitwise.

Esto no significa que Aflyx ya entrene modelos, ejecute tensores, genere kernels CUDA o implemente bindings PyTorch/Python. Son fundamentos y análisis de formas; esas capacidades requieren runtime, AD reverse-mode, kernels, FFI y pruebas en hardware. Ver el estado detallado en `docs/08_SCIENTIFIC_COMPUTING_AND_AI.md`.

- [Arquitectura de la plataforma matemática y científica](docs/10_MATHEMATICAL_PLATFORM_ARCHITECTURE.md) — capas, dominios, contratos científicos, coste y fases de integración.


- [Roadmap maestro y estado real](docs/ROADMAP_MASTER.md) — fuente única de bloques, subbloques, etapas y evidencias.
- [ADR-001: modelo numérico](docs/adr/ADR-001-numeric-model.md) — dominios, promociones, conversiones y contratos.

### Benchmarks numéricos

El harness reproducible compara enteros fijos, BigInt, racionales, F64, Decimal64, Interval64 y QInt8 sin dependencias externas:

```sh
cargo bench --bench numeric_runtime
```

Los resultados dependen del dispositivo, compilador y perfil release; deben guardarse junto con la versión de Rust, SHA y arquitectura. No se usan como umbrales de CI hasta disponer de una línea base por plataforma.
