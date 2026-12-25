use std::hint::black_box;
use std::time::Instant;

use aflyx::backend::{
    encode::encode_leaf_program,
    frame::plan_stack_frames,
    object_writer::{compile_mir_object, write_elf64_relocatable},
    regalloc::allocate_registers,
    select::select_verified,
    target::TargetSpec,
};
use aflyx::hir::lower_program;
use aflyx::mir::lower::lower as lower_mir;
use aflyx::program::parse_program;
use aflyx::semantic::analyze_with_resolution;
use aflyx::symbols::resolve;

fn measure(name: &str, iterations: u64, mut operation: impl FnMut()) {
    let start = Instant::now();
    for _ in 0..iterations {
        operation();
    }
    let elapsed = start.elapsed();
    println!(
        "{name:24} {iterations:>8} iterations  {:>12.2} us/op ({elapsed:?})",
        elapsed.as_secs_f64() * 1_000_000.0 / iterations as f64
    );
}

fn sample_mir() -> aflyx::mir::MirProgram {
    let source = "modulo backend_bench\n\nprincipal:\n    let resultado = 20 + 22\n";
    let (program, parse_errors) = parse_program(source);
    assert!(
        parse_errors.is_empty(),
        "backend benchmark parse failed: {parse_errors:#?}"
    );
    let resolution = resolve(&program);
    let diagnostics = analyze_with_resolution(&program, &resolution);
    assert!(
        diagnostics.is_empty(),
        "backend benchmark semantics failed: {diagnostics:#?}"
    );
    let hir = lower_program(&program, &resolution)
        .unwrap_or_else(|errors| panic!("backend benchmark HIR failed: {errors:#?}"));
    lower_mir(&hir).unwrap_or_else(|errors| panic!("backend benchmark MIR failed: {errors:#?}"))
}

fn run_target(name: &str, target: TargetSpec, mir: &aflyx::mir::MirProgram) {
    let selected = select_verified(mir, &target).expect("benchmark instruction selection");
    let allocated = allocate_registers(&selected).expect("benchmark register allocation");
    let encoded =
        encode_leaf_program(&selected, &allocated, &target).expect("benchmark machine encoding");

    measure(&format!("{name} select"), 2_000, || {
        black_box(select_verified(black_box(mir), black_box(&target)).expect("select"));
    });
    measure(&format!("{name} linear-scan"), 2_000, || {
        black_box(allocate_registers(black_box(&selected)).expect("allocate"));
    });
    measure(&format!("{name} encode"), 2_000, || {
        black_box(
            encode_leaf_program(
                black_box(&selected),
                black_box(&allocated),
                black_box(&target),
            )
            .expect("encode"),
        );
    });
    measure(&format!("{name} frame-plan"), 2_000, || {
        black_box(
            plan_stack_frames(black_box(&allocated), black_box(&target)).expect("frame plan"),
        );
    });
    measure(&format!("{name} ELF writer"), 2_000, || {
        black_box(write_elf64_relocatable(black_box(&encoded)).expect("ELF"));
    });
    measure(&format!("{name} MIR-to-ELF"), 2_000, || {
        black_box(compile_mir_object(black_box(mir), black_box(&target)).expect("compile"));
    });
}

fn main() {
    let mir = sample_mir();
    run_target("x86_64", TargetSpec::linux_x86_64(), &mir);
    run_target(
        "aarch64",
        TargetSpec::android_aarch64(28).expect("Android target"),
        &mir,
    );
}
