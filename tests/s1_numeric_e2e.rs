use aflyx::hir;
use aflyx::mir::execute::{execute_detailed, ExecutionLimits, RuntimeValue};
use aflyx::mir::{self, MirProgram};
use aflyx::numeric::NumericType;
use aflyx::numeric_runtime::{
    BigInteger, NumericValue, Rational,
    complex::Complex128,
    interval::Interval64,
    quantized::{Quantized, QuantizedDType},
};
use aflyx::program::parse_program;
use aflyx::symbols;

fn compile(source: &str) -> MirProgram {
    let (program, diagnostics) = parse_program(source);
    assert!(diagnostics.is_empty(), "parse diagnostics: {diagnostics:#?}");
    let resolution = symbols::resolve(&program);
    assert!(resolution.is_valid(), "semantic diagnostics: {:#?}", resolution.diagnostics);
    let hir = hir::lower_program(&program, &resolution).expect("HIR lowering");
    mir::lower::lower(&hir).expect("MIR lowering")
}

fn run(program: &MirProgram, function: &str) -> aflyx::mir::execute::ExecutionReport {
    execute_detailed(
        program,
        function,
        Vec::new(),
        ExecutionLimits::default(),
    )
    .unwrap()
}

#[test]
fn s1_numeric_domains_execute_from_source_through_mir() {
    let program = compile(concat!(
        "funcion suma_u128() -> U128:\n",
        "    retornar 340282366920938463463374607431768211454 + 1\n",
        "funcion hexadecimal() -> EnteroArbitrario:\n",
        "    retornar 0xff\n",
        "funcion mitad() -> Racional:\n",
        "    retornar Racional(1, 2)\n",
        "funcion decimal() -> Decimal32:\n",
        "    retornar Decimal32(1.0 / 3.0)\n",
        "funcion float32() -> Real32:\n",
        "    retornar Real32(0.1)\n",
        "funcion complejo() -> Complejo128:\n",
        "    retornar Complejo128(1.0, -2.0)\n",
        "funcion intervalo() -> Intervalo64:\n",
        "    retornar Intervalo64(-1.0, 2.0)\n",
        "funcion cuantizado() -> CuantizadoInt8:\n",
        "    retornar CuantizadoInt8(12, 0.5, 0)\n",
        "principal:\n",
        "    let listo = 1\n",
    ));

    let unsigned = run(&program, "suma_u128");
    assert!(matches!(
        unsigned.value,
        RuntimeValue::Numeric(NumericValue::Integer { ty: NumericType::U128, value })
            if value.to_string() == "340282366920938463463374607431768211455"
    ));

    let bigint = run(&program, "hexadecimal");
    assert!(matches!(
        bigint.value,
        RuntimeValue::Numeric(NumericValue::BigInt(value)) if value.to_string() == "255"
    ));

    let rational = run(&program, "mitad");
    assert!(matches!(
        rational.value,
        RuntimeValue::Numeric(NumericValue::Rational(value))
            if value == Rational::new(1, 2).unwrap()
    ));

    let decimal = run(&program, "decimal");
    assert!(decimal.decimal_status.inexact && decimal.decimal_status.rounded);
    assert!(decimal.float_status.inexact);

    let float = run(&program, "float32");
    assert!(float.float_status.inexact && float.float_status.rounded);

    let complex = run(&program, "complejo");
    assert!(matches!(
        complex.value,
        RuntimeValue::Numeric(NumericValue::Complex128(value))
            if value == Complex128::new(1.0, -2.0)
    ));

    let interval = run(&program, "intervalo");
    assert!(matches!(
        interval.value,
        RuntimeValue::Numeric(NumericValue::Interval64(value))
            if value.lower() <= -1.0 && value.upper() >= 2.0
    ));

    let quantized = run(&program, "cuantizado");
    assert!(matches!(
        quantized.value,
        RuntimeValue::Numeric(NumericValue::Quantized(value))
            if value.dtype() == QuantizedDType::QInt8 && value.raw() == 12
    ));

    let _ = (
        BigInteger::from(1_i128),
        Quantized::new(QuantizedDType::QInt8, 1, 0.5, 0).unwrap(),
    );
}
