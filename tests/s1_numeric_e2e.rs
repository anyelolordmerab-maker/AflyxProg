use aflyx::hir;
use aflyx::mir::execute::{ExecutionLimits, RuntimeValue, execute_detailed};
use aflyx::mir::{self, MirProgram};
use aflyx::numeric::{NumericType, RoundingMode};
use aflyx::numeric_runtime::{
    NumericValue, Rational,
    complex::{Complex64, Complex128},
    decimal::{DecimalContext, DecimalFormat, DecimalValue},
    quantized::{Quantized, QuantizedDType},
};
use aflyx::program::parse_program;
use aflyx::symbols;
use num_bigint::BigInt;

fn compile(source: &str) -> MirProgram {
    let (program, diagnostics) = parse_program(source);
    assert!(
        diagnostics.is_empty(),
        "parse diagnostics: {diagnostics:#?}"
    );
    let resolution = symbols::resolve(&program);
    assert!(
        resolution.is_valid(),
        "semantic diagnostics: {:#?}",
        resolution.diagnostics
    );
    let hir = hir::lower_program(&program, &resolution).expect("HIR lowering");
    mir::lower::lower(&hir).expect("MIR lowering")
}

fn run(program: &MirProgram, function: &str) -> aflyx::mir::execute::ExecutionReport {
    execute_detailed(program, function, Vec::new(), ExecutionLimits::default()).unwrap()
}

fn run_with_args(
    program: &MirProgram,
    function: &str,
    arguments: Vec<RuntimeValue>,
) -> Result<aflyx::mir::execute::ExecutionReport, aflyx::mir::execute::ExecutionError> {
    execute_detailed(program, function, arguments, ExecutionLimits::default())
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
        "funcion raiz_intervalo() -> Intervalo64:\n",
        "    retornar sqrt(Intervalo64(1.0, 4.0))\n",
        "funcion abs_complejo() -> Real64:\n",
        "    retornar abs(Complejo128(3.0, 4.0))\n",
        "funcion seno_real() -> Real64:\n",
        "    retornar sin(Real64(0.0))\n",
        "funcion resto_float() -> Real64:\n",
        "    retornar 5.5 % 2.0\n",
        "funcion piso_float() -> Real64:\n",
        "    retornar 5.5 // 2.0\n",
        "funcion potencia_float() -> Real64:\n",
        "    retornar 2.0 ** 3.0\n",
        "funcion resto_racional() -> Racional:\n",
        "    retornar Racional(7, 3) % Racional(2, 3)\n",
        "funcion piso_racional() -> Racional:\n",
        "    retornar Racional(7, 3) // Racional(2, 3)\n",
        "funcion potencia_racional() -> Racional:\n",
        "    retornar Racional(2, 3) ** Racional(2, 1)\n",
        "funcion resto_decimal() -> Decimal64:\n",
        "    retornar Decimal64(7.0) % Decimal64(2.0)\n",
        "funcion piso_decimal() -> Decimal64:\n",
        "    retornar Decimal64(7.0) // Decimal64(2.0)\n",
        "funcion potencia_decimal() -> Decimal64:\n",
        "    retornar Decimal64(2.0) ** Decimal64(3.0)\n",
        "funcion producto_complejo() -> Complejo128:\n",
        "    retornar Complejo128(1.0, 2.0) * Complejo128(3.0, 4.0)\n",
        "funcion potencia_compleja() -> Complejo128:\n",
        "    retornar Complejo128(1.0, 1.0) ** Complejo128(2.0, 0.0)\n",
        "funcion potencia_intervalo() -> Intervalo64:\n",
        "    retornar Intervalo64(2.0, 2.0) ** Intervalo64(3.0, 3.0)\n",
        "funcion suma_cuantizada_exacta() -> CuantizadoInt8:\n",
        "    let grande = CuantizadoInt8(5, 1.0, 0)\n",
        "    let pequeno = CuantizadoInt8(1, 1.0e-30, 0)\n",
        "    retornar grande + pequeno\n",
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

    let interval_sqrt = run(&program, "raiz_intervalo");
    assert!(matches!(
        interval_sqrt.value,
        RuntimeValue::Numeric(NumericValue::Interval64(value))
            if value.contains(1.0) && value.contains(2.0)
    ));

    let complex_abs = run(&program, "abs_complejo");
    assert!(matches!(
        complex_abs.value,
        RuntimeValue::Numeric(NumericValue::Float(value))
            if (value.to_f64() - 5.0).abs() < 1e-12
    ));

    let sine = run(&program, "seno_real");
    assert!(matches!(
        sine.value,
        RuntimeValue::Numeric(NumericValue::Float(value))
            if value.to_f64().abs() < 1e-12
    ));

    let remainder = run(&program, "resto_float");
    assert!(matches!(
        remainder.value,
        RuntimeValue::Numeric(NumericValue::Float(value))
            if (value.to_f64() - 1.5).abs() < 1e-12
    ));
    let floor = run(&program, "piso_float");
    assert!(matches!(
        floor.value,
        RuntimeValue::Numeric(NumericValue::Float(value))
            if value.to_f64() == 2.0
    ));
    let power = run(&program, "potencia_float");
    assert!(matches!(
        power.value,
        RuntimeValue::Numeric(NumericValue::Float(value))
            if value.to_f64() == 8.0
    ));

    let rational_remainder = run(&program, "resto_racional");
    assert!(matches!(
        rational_remainder.value,
        RuntimeValue::Numeric(NumericValue::Rational(value))
            if value == Rational::new(1, 3).unwrap()
    ));
    let rational_floor = run(&program, "piso_racional");
    assert!(matches!(
        rational_floor.value,
        RuntimeValue::Numeric(NumericValue::Rational(value))
            if value == Rational::integer(3)
    ));
    let rational_power = run(&program, "potencia_racional");
    assert!(matches!(
        rational_power.value,
        RuntimeValue::Numeric(NumericValue::Rational(value))
            if value == Rational::new(4, 9).unwrap()
    ));

    let decimal_remainder = run(&program, "resto_decimal");
    assert!(matches!(
        decimal_remainder.value,
        RuntimeValue::Numeric(NumericValue::Decimal { value, .. })
            if value == DecimalValue::parse("1", DecimalContext::decimal64()).unwrap().value
    ));
    let decimal_floor = run(&program, "piso_decimal");
    assert!(matches!(
        decimal_floor.value,
        RuntimeValue::Numeric(NumericValue::Decimal { value, .. })
            if value == DecimalValue::parse("3", DecimalContext::decimal64()).unwrap().value
    ));
    let decimal_power = run(&program, "potencia_decimal");
    assert!(matches!(
        decimal_power.value,
        RuntimeValue::Numeric(NumericValue::Decimal { value, .. })
            if value == DecimalValue::parse("8", DecimalContext::decimal64()).unwrap().value
    ));

    let complex_product = run(&program, "producto_complejo");
    assert!(matches!(
        complex_product.value,
        RuntimeValue::Numeric(NumericValue::Complex128(value))
            if value == Complex128::new(-5.0, 10.0)
    ));
    let complex_power = run(&program, "potencia_compleja");
    assert!(matches!(
        complex_power.value,
        RuntimeValue::Numeric(NumericValue::Complex128(value))
            if value.re.abs() < 1e-12 && (value.im - 2.0).abs() < 1e-12
    ));
    let interval_power = run(&program, "potencia_intervalo");
    assert!(matches!(
        interval_power.value,
        RuntimeValue::Numeric(NumericValue::Interval64(value))
            if value.contains(8.0)
    ));

    let quantized_sum = run(&program, "suma_cuantizada_exacta");
    assert!(matches!(
        quantized_sum.value,
        RuntimeValue::Numeric(NumericValue::Quantized(value)) if value.raw() == 5
    ));
}

#[test]
fn source_integer_overflow_is_checked_at_runtime_for_dynamic_operands() {
    let program = compile(concat!(
        "funcion sumar(a: Entero8, b: Entero8) -> Entero8:\n",
        "    retornar a + b\n",
        "principal:\n",
        "    let listo = 1\n",
    ));
    let left =
        RuntimeValue::Numeric(NumericValue::integer(NumericType::I8, BigInt::from(127)).unwrap());
    let right =
        RuntimeValue::Numeric(NumericValue::integer(NumericType::I8, BigInt::from(1)).unwrap());
    let error = run_with_args(&program, "sumar", vec![left, right]).unwrap_err();
    assert!(error.message.contains("overflow"), "{error:?}");
}

#[test]
fn source_transcendental_operations_report_ieee_exception_flags() {
    let program = compile(concat!(
        "funcion desbordamiento() -> Real64:\n",
        "    retornar exp(1000.0)\n",
        "funcion division_cero() -> Real64:\n",
        "    retornar ln(0.0)\n",
        "funcion dominio_invalido() -> Real64:\n",
        "    retornar sqrt(-1.0)\n",
        "funcion subdesbordamiento() -> Real64:\n",
        "    retornar exp(-1000.0)\n",
        "funcion exacto() -> Real64:\n",
        "    retornar sin(0.0)\n",
        "principal:\n",
        "    let listo = 1\n",
    ));

    let overflow = run(&program, "desbordamiento");
    assert!(overflow.float_status.overflow);
    assert!(overflow.float_status.inexact);

    let division = run(&program, "division_cero");
    assert!(division.float_status.division_by_zero);

    let invalid = run(&program, "dominio_invalido");
    assert!(invalid.float_status.invalid);

    let underflow = run(&program, "subdesbordamiento");
    assert!(underflow.float_status.underflow);
    assert!(underflow.float_status.inexact);

    let exact = run(&program, "exacto");
    assert!(!exact.float_status.inexact);
}

#[test]
fn source_u8_overflow_is_checked_for_dynamic_operands() {
    let program = compile(concat!(
        "funcion sumar_u8(a: U8, b: U8) -> U8:\n",
        "    retornar a + b\n",
        "principal:\n",
        "    let listo = 1\n",
    ));
    let left =
        RuntimeValue::Numeric(NumericValue::integer(NumericType::U8, BigInt::from(255)).unwrap());
    let right =
        RuntimeValue::Numeric(NumericValue::integer(NumericType::U8, BigInt::from(1)).unwrap());
    let error = run_with_args(&program, "sumar_u8", vec![left, right]).unwrap_err();
    assert!(error.message.contains("overflow"), "{error:?}");
}

#[test]
fn source_u128_overflow_is_checked_for_dynamic_operands() {
    let program = compile(concat!(
        "funcion sumar_natural(a: Natural, b: Natural) -> Natural:\n",
        "    retornar a + b\n",
        "principal:\n",
        "    let listo = 1\n",
    ));
    let left = RuntimeValue::Numeric(
        NumericValue::integer(NumericType::U128, BigInt::from(u128::MAX)).unwrap(),
    );
    let right =
        RuntimeValue::Numeric(NumericValue::integer(NumericType::U128, BigInt::from(1)).unwrap());
    let error = run_with_args(&program, "sumar_natural", vec![left, right]).unwrap_err();
    assert!(error.message.contains("overflow"), "{error:?}");
}

#[test]
fn interval_constructors_support_open_and_closed_source_bounds() {
    let program = compile(concat!(
        "funcion lower_open() -> Interval64:\n",
        "    retornar Interval64(0.0, 1.0, verdadero, falso)\n",
        "funcion upper_open() -> Interval32:\n",
        "    retornar Interval32(0.0, 1.0, falso, verdadero)\n",
        "funcion both_open() -> Interval64:\n",
        "    retornar Interval64(0.0, 1.0, verdadero, verdadero)\n",
        "funcion closed() -> Interval64:\n",
        "    retornar Interval64(0.0, 1.0)\n",
        "principal:\n",
        "    let listo = 1\n",
    ));

    let lower_open = run_with_args(&program, "lower_open", vec![]).unwrap();
    let RuntimeValue::Numeric(NumericValue::Interval64(lower_open)) = lower_open.value else {
        panic!("expected Interval64");
    };
    assert!(lower_open.lower_open());
    assert!(!lower_open.upper_open());
    assert!(!lower_open.contains(0.0));

    let upper_open = run_with_args(&program, "upper_open", vec![]).unwrap();
    let RuntimeValue::Numeric(NumericValue::Interval32(upper_open)) = upper_open.value else {
        panic!("expected Interval32");
    };
    assert!(!upper_open.lower_open());
    assert!(upper_open.upper_open());
    assert!(!upper_open.contains(1.0));

    let both_open = run_with_args(&program, "both_open", vec![]).unwrap();
    let RuntimeValue::Numeric(NumericValue::Interval64(both_open)) = both_open.value else {
        panic!("expected Interval64");
    };
    assert!(both_open.lower_open() && both_open.upper_open());

    let closed = run_with_args(&program, "closed", vec![]).unwrap();
    let RuntimeValue::Numeric(NumericValue::Interval64(closed)) = closed.value else {
        panic!("expected Interval64");
    };
    assert!(!closed.lower_open() && !closed.upper_open());
}

#[test]
fn unary_numeric_error_bounds_are_enforced_or_rejected_explicitly() {
    let program = compile(concat!(
        "funcion negar_saturado(x: Entero8) -> Entero8 numerico overflow=saturating error_abs=0/1:\n",
        "    retornar -x\n",
        "funcion raiz_con_tolerancia(x: Real64) -> Real64 numerico error_abs=1/1000:\n",
        "    retornar sqrt(x)\n",
        "funcion abs_exacta(x: Entero8) -> Entero8 numerico error_abs=0/1:\n",
        "    retornar abs(x)\n",
        "principal:\n",
        "    let listo = 1\n",
    ));

    let minimum = RuntimeValue::Numeric(
        NumericValue::integer(NumericType::I8, BigInt::from(i8::MIN)).unwrap(),
    );
    let overflow_error = run_with_args(&program, "negar_saturado", vec![minimum]).unwrap_err();
    assert!(overflow_error.message.contains("error bound"));

    let input = RuntimeValue::Numeric(NumericValue::Float(
        aflyx::numeric_runtime::float::BinaryFloat::from_f64(
            2.0,
            aflyx::numeric_runtime::float::FloatFormat::F64,
        ),
    ));
    let unsupported = run_with_args(&program, "raiz_con_tolerancia", vec![input]).unwrap_err();
    assert!(
        unsupported
            .message
            .contains("unsupported numeric operation")
    );

    let input =
        RuntimeValue::Numeric(NumericValue::integer(NumericType::I8, BigInt::from(-7)).unwrap());
    let exact = run_with_args(&program, "abs_exacta", vec![input]).unwrap();
    assert!(matches!(
        exact.value,
        RuntimeValue::Numeric(NumericValue::Integer { ty: NumericType::I8, value })
            if value == BigInt::from(7)
    ));
}

#[test]
fn unary_numeric_contracts_enforce_range_precision_and_fp_traps() {
    let program = compile(concat!(
        "funcion negar_en_rango(x: Entero8) -> Entero8 numerico rango=-10..=5:\n",
        "    retornar -x\n",
        "funcion decimal3(x: Real64) -> Decimal32 numerico precision=3:\n",
        "    retornar Decimal32(x)\n",
        "funcion exp_trap() -> Real64 numerico overflow=trap:\n",
        "    retornar exp(1000.0)\n",
        "funcion complex_trap(x: Complejo128) -> Complejo128 numerico trampa_fp=verdadero:\n",
        "    retornar exp(x)\n",
        "funcion complex_underflow(x: Complejo128) -> Complejo128 numerico trampa_fp=verdadero:\n",
        "    retornar exp(x)\n",
        "principal:\n",
        "    let listo = 1\n",
    ));

    let outside =
        RuntimeValue::Numeric(NumericValue::integer(NumericType::I8, BigInt::from(-10)).unwrap());
    let range_error = run_with_args(&program, "negar_en_rango", vec![outside]).unwrap_err();
    assert!(range_error.message.contains("contract"), "{range_error:?}");

    let one_third = RuntimeValue::Numeric(NumericValue::Float(
        aflyx::numeric_runtime::float::BinaryFloat::from_f64(
            1.0 / 3.0,
            aflyx::numeric_runtime::float::FloatFormat::F64,
        ),
    ));
    let decimal = run_with_args(&program, "decimal3", vec![one_third]).unwrap();
    assert!(decimal.decimal_status.inexact && decimal.decimal_status.rounded);
    let expected_decimal = DecimalValue::parse("0.333", DecimalContext::decimal32())
        .unwrap()
        .value;
    assert!(matches!(
        decimal.value,
        RuntimeValue::Numeric(NumericValue::Decimal { value, .. }) if value == expected_decimal
    ));

    let overflow = run_with_args(&program, "exp_trap", Vec::new()).unwrap_err();
    assert!(overflow.message.contains("overflow"), "{overflow:?}");

    let complex = RuntimeValue::Numeric(NumericValue::Complex128(Complex128::new(1.0, 0.0)));
    let trapped = run_with_args(&program, "complex_trap", vec![complex]).unwrap_err();
    assert!(
        trapped.message.contains("floating-point exception"),
        "{trapped:?}"
    );

    let tiny = RuntimeValue::Numeric(NumericValue::Complex128(Complex128::new(-1000.0, 0.0)));
    let underflow = run_with_args(&program, "complex_underflow", vec![tiny]).unwrap_err();
    assert!(
        underflow.message.contains("floating-point exception"),
        "{underflow:?}"
    );
}

#[test]
fn quantized_unary_contracts_apply_output_scale_zero_point_and_saturation() {
    let program = compile(concat!(
        "funcion abs_reescalado(x: CuantizadoInt8) -> CuantizadoInt8 numerico escala_salida=0.25 punto_cero=10:\n",
        "    retornar abs(x)\n",
        "funcion abs_saturado(x: CuantizadoInt8) -> CuantizadoInt8 numerico escala_salida=0.01 punto_cero=0 overflow=saturating:\n",
        "    retornar abs(x)\n",
        "funcion abs_checked(x: CuantizadoInt8) -> CuantizadoInt8 numerico escala_salida=0.01 punto_cero=0 overflow=checked:\n",
        "    retornar abs(x)\n",
        "principal:\n",
        "    let listo = 1\n",
    ));
    let input = |value| {
        Quantized::quantize(
            value,
            QuantizedDType::QInt8,
            0.5,
            0,
            RoundingMode::TiesToEven,
        )
        .unwrap()
        .value
    };

    let scaled = run_with_args(
        &program,
        "abs_reescalado",
        vec![RuntimeValue::Numeric(NumericValue::Quantized(input(-2.0)))],
    )
    .unwrap();
    let RuntimeValue::Numeric(NumericValue::Quantized(scaled)) = scaled.value else {
        panic!("expected quantized result");
    };
    assert_eq!(scaled.raw(), 18);
    assert_eq!(scaled.scale(), 0.25);
    assert_eq!(scaled.zero_point(), 10);

    let saturated = run_with_args(
        &program,
        "abs_saturado",
        vec![RuntimeValue::Numeric(NumericValue::Quantized(input(2.0)))],
    )
    .unwrap();
    let RuntimeValue::Numeric(NumericValue::Quantized(saturated)) = saturated.value else {
        panic!("expected quantized result");
    };
    assert_eq!(saturated.raw(), 127);
    assert_eq!(saturated.scale(), 0.01);
    assert_eq!(saturated.zero_point(), 0);

    let checked = run_with_args(
        &program,
        "abs_checked",
        vec![RuntimeValue::Numeric(NumericValue::Quantized(input(2.0)))],
    )
    .unwrap_err();
    assert!(checked.message.contains("overflow"), "{checked:?}");
}

#[test]
fn require_finite_applies_to_complex_and_interval_constructors() {
    let program = compile(concat!(
        "funcion crear_complejo(x: Real64, z: Real64) -> Complejo128 numerico finito=verdadero:\n",
        "    retornar Complejo128(x, z)\n",
        "funcion crear_intervalo(x: Real64, z: Real64) -> Interval64 numerico finito=verdadero:\n",
        "    retornar Interval64(x, z)\n",
        "principal:\n",
        "    let listo = 1\n",
    ));
    let infinity = RuntimeValue::Numeric(NumericValue::Float(
        aflyx::numeric_runtime::float::BinaryFloat::from_f64(
            f64::INFINITY,
            aflyx::numeric_runtime::float::FloatFormat::F64,
        ),
    ));
    let zero = RuntimeValue::Numeric(NumericValue::Float(
        aflyx::numeric_runtime::float::BinaryFloat::from_f64(
            0.0,
            aflyx::numeric_runtime::float::FloatFormat::F64,
        ),
    ));

    let complex = run_with_args(
        &program,
        "crear_complejo",
        vec![infinity.clone(), zero.clone()],
    )
    .unwrap_err();
    assert!(complex.message.contains("finite"), "{complex:?}");

    let interval = run_with_args(&program, "crear_intervalo", vec![zero, infinity]).unwrap_err();
    assert!(interval.message.contains("finite"), "{interval:?}");
}

#[test]
fn unary_transcendentals_use_the_declared_accumulation_type() {
    let program = compile(concat!(
        "funcion raiz_precisa(z: Complejo64) -> Complejo64 numerico acumulacion=Complejo128:\n",
        "    retornar sqrt(z)\n",
        "principal:\n",
        "    let listo = 1\n",
    ));
    let input = Complex64::new(f32::from_bits(0x4141_9652), f32::from_bits(0xc1fc_43fe));
    let result = run_with_args(
        &program,
        "raiz_precisa",
        vec![RuntimeValue::Numeric(NumericValue::Complex64(input))],
    )
    .unwrap();
    let RuntimeValue::Numeric(NumericValue::Complex64(actual)) = result.value else {
        panic!("expected Complex64");
    };
    let expected = Complex128::new(f64::from(input.re), f64::from(input.im)).sqrt();
    assert_eq!(actual.re, expected.re as f32);
    assert_eq!(actual.im, expected.im as f32);
}

#[test]
fn decimal_accumulation_obeys_contract_precision() {
    let program = compile(concat!(
        "funcion dividir_preciso(a: Decimal32, b: Decimal32) -> Decimal32 numerico acumulacion=Decimal64 precision=3:\n",
        "    retornar a / b\n",
        "principal:\n",
        "    let listo = 1\n",
    ));
    let one = DecimalValue::parse("1", DecimalContext::decimal32())
        .unwrap()
        .value;
    let seven = DecimalValue::parse("7", DecimalContext::decimal32())
        .unwrap()
        .value;
    let report = run_with_args(
        &program,
        "dividir_preciso",
        vec![
            RuntimeValue::Numeric(NumericValue::Decimal {
                format: DecimalFormat::Decimal32,
                value: one,
            }),
            RuntimeValue::Numeric(NumericValue::Decimal {
                format: DecimalFormat::Decimal32,
                value: seven,
            }),
        ],
    )
    .unwrap();
    let expected = DecimalValue::parse("0.143", DecimalContext::decimal32())
        .unwrap()
        .value;
    assert!(matches!(
        report.value,
        RuntimeValue::Numeric(NumericValue::Decimal {
            format: DecimalFormat::Decimal32,
            value,
        }) if value == expected
    ));
    assert!(report.decimal_status.inexact && report.decimal_status.rounded);
}
