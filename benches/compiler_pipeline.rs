use std::fmt::Write as _;
use std::hint::black_box;
use std::time::Instant;

use aflyx::cfg::build_program;
use aflyx::hir::lower_program;
use aflyx::mir::lower::lower as lower_mir;
use aflyx::program::parse_program;
use aflyx::semantic::analyze_with_resolution;
use aflyx::symbols::resolve;

fn source_corpus() -> String {
    let mut source = String::with_capacity(32 * 128);
    source.push_str("modulo benchmark\n\n");
    for index in 0..96 {
        writeln!(
            source,
            "funcion suma_{index}(x: Entero64) -> Entero64:\n    retornar x + {index}\n"
        )
        .expect("writing to String cannot fail");
    }
    source.push_str("\nprincipal:\n    let resultado = suma_95(42)\n");
    source
}

fn measure(name: &str, iterations: u64, mut operation: impl FnMut()) {
    let start = Instant::now();
    for _ in 0..iterations {
        operation();
    }
    let elapsed = start.elapsed();
    println!(
        "{name:20} {iterations:>8} iterations  {:>12.2} us/op  ({elapsed:?})",
        elapsed.as_secs_f64() * 1_000_000.0 / iterations as f64
    );
}

fn parse_valid(source: &str) -> aflyx::program::Program {
    let (program, diagnostics) = parse_program(source);
    assert!(
        diagnostics.is_empty(),
        "benchmark parse errors: {diagnostics:#?}"
    );
    program
}

fn main() {
    let source = source_corpus();
    measure("lex+parse", 100, || {
        black_box(parse_program(black_box(&source)));
    });

    let program = parse_valid(&source);
    measure("resolution+semantic", 50, || {
        let resolution = resolve(&program);
        let diagnostics = analyze_with_resolution(&program, &resolution);
        assert!(
            diagnostics.is_empty(),
            "benchmark semantic errors: {diagnostics:#?}"
        );
        black_box((resolution, diagnostics));
    });

    let resolution = resolve(&program);
    let diagnostics = analyze_with_resolution(&program, &resolution);
    assert!(
        diagnostics.is_empty(),
        "benchmark semantic errors: {diagnostics:#?}"
    );

    measure("HIR lowering", 50, || {
        let hir = lower_program(&program, &resolution)
            .unwrap_or_else(|errors| panic!("benchmark HIR lowering failed: {errors:#?}"));
        black_box(hir);
    });

    let hir = lower_program(&program, &resolution)
        .unwrap_or_else(|errors| panic!("benchmark HIR lowering failed: {errors:#?}"));
    measure("MIR lowering+verify", 30, || {
        let mir = lower_mir(&hir)
            .unwrap_or_else(|errors| panic!("benchmark MIR lowering failed: {errors:#?}"));
        black_box(mir);
    });

    measure("full-check", 30, || {
        let program = parse_valid(&source);
        let resolution = resolve(&program);
        let diagnostics = analyze_with_resolution(&program, &resolution);
        assert!(
            diagnostics.is_empty(),
            "benchmark semantic errors: {diagnostics:#?}"
        );
        let hir = lower_program(&program, &resolution)
            .unwrap_or_else(|errors| panic!("benchmark HIR lowering failed: {errors:#?}"));
        let mir = lower_mir(&hir)
            .unwrap_or_else(|errors| panic!("benchmark MIR lowering failed: {errors:#?}"));
        for graph in build_program(&program) {
            assert!(graph.validate().is_ok(), "benchmark CFG validation failed");
        }
        black_box((hir, mir));
    });
}
