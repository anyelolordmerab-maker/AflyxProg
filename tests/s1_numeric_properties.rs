use aflyx::mir;
use aflyx::numeric::{
    NumericContract, NumericType, OverflowMode, RoundingMode, parse_float_literal,
    parse_integer_literal,
};
use aflyx::numeric_runtime::float::{BinaryFloat, FloatFormat};
use aflyx::numeric_runtime::interval::{Interval32, Interval64};
use aflyx::numeric_runtime::{NumericOperator, NumericRuntimeError, NumericValue};
use aflyx::program::parse_program;
use num_bigint::BigInt;
use std::cmp::Ordering;

#[derive(Clone, Copy)]
struct SeededRng(u64);

impl SeededRng {
    fn next_u64(&mut self) -> u64 {
        let mut value = self.0;
        value ^= value << 13;
        value ^= value >> 7;
        value ^= value << 17;
        self.0 = value;
        value
    }

    fn next_u128(&mut self) -> u128 {
        (u128::from(self.next_u64()) << 64) | u128::from(self.next_u64())
    }
}

fn integer_bounds(ty: NumericType) -> (BigInt, BigInt) {
    let bits = usize::from(ty.integer_bits().expect("fixed-width integer"));
    let one = BigInt::from(1_u8);
    let modulus = &one << bits;
    if ty.is_signed_integer() {
        let half = &one << (bits - 1);
        (-&half, half - &one)
    } else {
        (BigInt::from(0_u8), modulus - &one)
    }
}

fn random_integer(ty: NumericType, rng: &mut SeededRng) -> BigInt {
    let bits = u32::from(ty.integer_bits().expect("fixed-width integer"));
    let raw = rng.next_u128();
    let masked = if bits == 128 {
        raw
    } else {
        raw & ((1_u128 << bits) - 1)
    };

    if ty.is_signed_integer() {
        if bits == 128 {
            BigInt::from(masked as i128)
        } else {
            let sign_bit = 1_u128 << (bits - 1);
            let signed = if masked & sign_bit == 0 {
                masked as i128
            } else {
                (masked as i128) - (1_i128 << bits)
            };
            BigInt::from(signed)
        }
    } else {
        BigInt::from(masked)
    }
}

fn wrapping_reference(value: &BigInt, ty: NumericType) -> BigInt {
    let bits = usize::from(ty.integer_bits().expect("fixed-width integer"));
    let one = BigInt::from(1_u8);
    let modulus = &one << bits;
    let residue = ((value % &modulus) + &modulus) % &modulus;
    if ty.is_signed_integer() {
        let sign_bit = &one << (bits - 1);
        if residue >= sign_bit {
            residue - modulus
        } else {
            residue
        }
    } else {
        residue
    }
}

fn assert_operation_matches_reference(
    ty: NumericType,
    left: &BigInt,
    right: &BigInt,
    operator: NumericOperator,
    overflow: OverflowMode,
) {
    let exact = match operator {
        NumericOperator::Add => left + right,
        NumericOperator::Subtract => left - right,
        NumericOperator::Multiply => left * right,
        _ => unreachable!("only exact integer arithmetic is sampled"),
    };
    let (minimum, maximum) = integer_bounds(ty);
    let expected_overflow = exact < minimum || exact > maximum;
    let expected = match overflow {
        OverflowMode::Checked | OverflowMode::Trap => exact.clone(),
        OverflowMode::Wrapping => wrapping_reference(&exact, ty),
        OverflowMode::Saturating if exact < minimum => minimum.clone(),
        OverflowMode::Saturating if exact > maximum => maximum.clone(),
        OverflowMode::Saturating => exact.clone(),
    };

    let lhs = NumericValue::integer(ty, left.clone()).expect("valid left operand");
    let rhs = NumericValue::integer(ty, right.clone()).expect("valid right operand");
    let mut contract = NumericContract::checked(ty);
    contract.overflow = overflow;
    let actual = lhs.binary(&rhs, operator, contract);

    if expected_overflow && matches!(overflow, OverflowMode::Checked | OverflowMode::Trap) {
        assert!(
            matches!(actual, Err(NumericRuntimeError::Overflow)),
            "{ty:?}: {left} {operator:?} {right}, policy {overflow:?}: {actual:?}"
        );
    } else {
        match actual {
            Ok(NumericValue::Integer {
                ty: actual_type,
                value,
            }) => {
                assert_eq!(actual_type, ty);
                assert_eq!(
                    value, expected,
                    "{ty:?}: {left} {operator:?} {right}, policy {overflow:?}"
                );
            }
            other => panic!("{ty:?}: {left} {operator:?} {right}, policy {overflow:?}: {other:?}"),
        }
    }
}

#[test]
fn fixed_integer_arithmetic_matches_bigint_for_seeded_full_width_samples() {
    let types = [
        NumericType::I8,
        NumericType::I16,
        NumericType::I32,
        NumericType::I64,
        NumericType::I128,
        NumericType::U8,
        NumericType::U16,
        NumericType::U32,
        NumericType::U64,
        NumericType::U128,
    ];
    let operators = [
        NumericOperator::Add,
        NumericOperator::Subtract,
        NumericOperator::Multiply,
    ];
    let policies = [
        OverflowMode::Checked,
        OverflowMode::Trap,
        OverflowMode::Wrapping,
        OverflowMode::Saturating,
    ];
    let mut rng = SeededRng(0xAF1A_2026_1225);

    for ty in types {
        for _ in 0..256 {
            let left = random_integer(ty, &mut rng);
            let right = random_integer(ty, &mut rng);
            for operator in operators {
                for overflow in policies {
                    assert_operation_matches_reference(ty, &left, &right, operator, overflow);
                }
            }
        }
    }
}

#[test]
fn seeded_numeric_frontend_fuzz_corpus_is_panic_free() {
    const ALPHABET: &[u8] = b"0123456789abcdefABCDEF_+-*/%&|^~!<>=()[]{}:,.;# \n\t";
    let mut rng = SeededRng(0xF022_1225_2026_0001);

    for _ in 0..4096 {
        let length = (rng.next_u64() % 96) as usize;
        let mut source = String::with_capacity(length);
        for _ in 0..length {
            source.push(char::from(
                ALPHABET[(rng.next_u64() as usize) % ALPHABET.len()],
            ));
        }

        let _ = parse_integer_literal(&source);
        let _ = parse_float_literal(&source);

        let (program, diagnostics) = parse_program(&source);
        if diagnostics.is_empty() {
            let resolution = aflyx::symbols::resolve(&program);
            if resolution.is_valid()
                && let Ok(hir) = aflyx::hir::lower_program(&program, &resolution)
            {
                let _ = mir::lower::lower(&hir);
            }
        }
    }
}

fn float_numeric_type(format: FloatFormat) -> NumericType {
    match format {
        FloatFormat::F16 => NumericType::F16,
        FloatFormat::BF16 => NumericType::BF16,
        FloatFormat::F32 => NumericType::F32,
        FloatFormat::F64 => NumericType::F64,
    }
}

fn float_bits(value: BinaryFloat) -> u64 {
    match value {
        BinaryFloat::F16(bits) | BinaryFloat::BF16(bits) => u64::from(bits),
        BinaryFloat::F32(bits) => u64::from(bits),
        BinaryFloat::F64(bits) => bits,
    }
}

fn assert_float_binary(
    format: FloatFormat,
    left: f64,
    right: f64,
    operator: NumericOperator,
    rounding: RoundingMode,
    expected_bits: u64,
) {
    let ty = float_numeric_type(format);
    let left = NumericValue::Float(BinaryFloat::from_f64(left, format));
    let right = NumericValue::Float(BinaryFloat::from_f64(right, format));
    let mut contract = NumericContract::checked(ty);
    contract.rounding = rounding;
    let result = left.binary(&right, operator, contract).unwrap();
    let NumericValue::Float(result) = result else {
        panic!("expected binary floating result");
    };
    assert_eq!(float_bits(result), expected_bits, "{format:?} {operator:?}");
}

#[test]
fn ieee_ties_to_even_golden_vectors_cover_all_binary_formats() {
    let cases = [
        (FloatFormat::F16, 11, 0x3c00, 0x3c02, 0x2e66),
        (FloatFormat::BF16, 8, 0x3f80, 0x3f82, 0x3dcd),
        (FloatFormat::F32, 24, 0x3f80_0000, 0x3f80_0002, 0x3dcc_cccd),
        (
            FloatFormat::F64,
            53,
            0x3ff0_0000_0000_0000,
            0x3ff0_0000_0000_0002,
            0x3fb9_9999_9999_999a,
        ),
    ];

    for (format, precision, one_bits, two_ulp_bits, tenth_bits) in cases {
        let half_ulp = 2.0_f64.powi(-(precision));
        assert_float_binary(
            format,
            1.0,
            half_ulp,
            NumericOperator::Add,
            RoundingMode::TiesToEven,
            one_bits,
        );
        assert_float_binary(
            format,
            1.0,
            3.0 * half_ulp,
            NumericOperator::Add,
            RoundingMode::TiesToEven,
            two_ulp_bits,
        );
        assert_float_binary(
            format,
            1.0,
            10.0,
            NumericOperator::Divide,
            RoundingMode::TiesToEven,
            tenth_bits,
        );
    }
}

#[test]
fn ieee_directed_rounding_golden_vectors_cover_all_binary_formats() {
    let cases = [
        (FloatFormat::F16, 11, -24, 0x3c00, 0x3c01),
        (FloatFormat::BF16, 8, -133, 0x3f80, 0x3f81),
        (FloatFormat::F32, 24, -149, 0x3f80_0000, 0x3f80_0001),
        (
            FloatFormat::F64,
            53,
            -1074,
            0x3ff0_0000_0000_0000,
            0x3ff0_0000_0000_0001,
        ),
    ];

    for (format, precision, subnormal_exponent, one_bits, next_bits) in cases {
        let half_ulp = 2.0_f64.powi(-(precision));
        assert_float_binary(
            format,
            1.0,
            half_ulp,
            NumericOperator::Add,
            RoundingMode::TowardPositive,
            next_bits,
        );
        assert_float_binary(
            format,
            1.0,
            half_ulp,
            NumericOperator::Add,
            RoundingMode::TowardNegative,
            one_bits,
        );

        let minimum_subnormal = match format {
            FloatFormat::F64 => f64::from_bits(1),
            _ => 2.0_f64.powi(subnormal_exponent),
        };
        assert_float_binary(
            format,
            minimum_subnormal,
            2.0,
            NumericOperator::Divide,
            RoundingMode::TowardPositive,
            1,
        );
        assert_float_binary(
            format,
            minimum_subnormal,
            2.0,
            NumericOperator::Divide,
            RoundingMode::TowardNegative,
            0,
        );
    }
}

#[test]
fn numeric_golden_corpus_matches_fixed_width_runtime_semantics() {
    let corpus = include_str!("data/s1_numeric_golden.tsv");
    for (line_number, line) in corpus.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<_> = line.split('|').collect();
        assert_eq!(fields.len(), 6, "invalid golden row {}", line_number + 1);
        let ty = match fields[0] {
            "I8" => NumericType::I8,
            "U8" => NumericType::U8,
            "I128" => NumericType::I128,
            "U128" => NumericType::U128,
            other => panic!("unknown numeric type {other}"),
        };
        let operator = match fields[1] {
            "add" => NumericOperator::Add,
            "sub" => NumericOperator::Subtract,
            "mul" => NumericOperator::Multiply,
            other => panic!("unknown numeric operator {other}"),
        };
        let overflow = match fields[2] {
            "checked" => OverflowMode::Checked,
            "wrapping" => OverflowMode::Wrapping,
            "saturating" => OverflowMode::Saturating,
            "trap" => OverflowMode::Trap,
            other => panic!("unknown overflow mode {other}"),
        };
        let left = BigInt::parse_bytes(fields[3].as_bytes(), 10).unwrap();
        let right = BigInt::parse_bytes(fields[4].as_bytes(), 10).unwrap();
        let left = NumericValue::integer(ty, left).unwrap();
        let right = NumericValue::integer(ty, right).unwrap();
        let mut contract = NumericContract::checked(ty);
        contract.overflow = overflow;
        let actual = left.binary(&right, operator, contract);

        if fields[5] == "overflow" {
            assert_eq!(
                actual,
                Err(NumericRuntimeError::Overflow),
                "golden row {}: {line}",
                line_number + 1
            );
        } else {
            let expected = BigInt::parse_bytes(fields[5].as_bytes(), 10).unwrap();
            assert_eq!(
                actual,
                Ok(NumericValue::integer(ty, expected).unwrap()),
                "golden row {}: {line}",
                line_number + 1
            );
        }
    }
}

#[test]
fn ieee_rounding_modes_cover_signed_ties_in_every_binary_format() {
    let cases = [
        (FloatFormat::F16, 11, 0x3c00, 0x3c01, 0xbc00, 0xbc01),
        (FloatFormat::BF16, 8, 0x3f80, 0x3f81, 0xbf80, 0xbf81),
        (
            FloatFormat::F32,
            24,
            0x3f80_0000,
            0x3f80_0001,
            0xbf80_0000,
            0xbf80_0001,
        ),
        (
            FloatFormat::F64,
            53,
            0x3ff0_0000_0000_0000,
            0x3ff0_0000_0000_0001,
            0xbff0_0000_0000_0000,
            0xbff0_0000_0000_0001,
        ),
    ];

    for (format, precision, one, next_up, negative_one, next_down) in cases {
        let half_ulp = 2.0_f64.powi(-(precision));
        assert_float_binary(
            format,
            1.0,
            half_ulp,
            NumericOperator::Add,
            RoundingMode::TiesAway,
            next_up,
        );
        assert_float_binary(
            format,
            -1.0,
            -half_ulp,
            NumericOperator::Add,
            RoundingMode::TiesAway,
            next_down,
        );
        assert_float_binary(
            format,
            1.0,
            half_ulp,
            NumericOperator::Add,
            RoundingMode::TowardZero,
            one,
        );
        assert_float_binary(
            format,
            -1.0,
            -half_ulp,
            NumericOperator::Add,
            RoundingMode::TowardZero,
            negative_one,
        );
        assert_float_binary(
            format,
            1.0,
            half_ulp,
            NumericOperator::Add,
            RoundingMode::TowardPositive,
            next_up,
        );
        assert_float_binary(
            format,
            -1.0,
            -half_ulp,
            NumericOperator::Add,
            RoundingMode::TowardPositive,
            negative_one,
        );
        assert_float_binary(
            format,
            1.0,
            half_ulp,
            NumericOperator::Add,
            RoundingMode::TowardNegative,
            one,
        );
        assert_float_binary(
            format,
            -1.0,
            -half_ulp,
            NumericOperator::Add,
            RoundingMode::TowardNegative,
            next_down,
        );
    }
}

#[derive(Clone, Debug)]
struct ExactRational {
    numerator: BigInt,
    denominator: BigInt,
}

impl ExactRational {
    fn from_f64(value: f64) -> Self {
        assert!(value.is_finite());
        let bits = value.to_bits();
        let negative = bits >> 63 != 0;
        let exponent = ((bits >> 52) & 0x7ff) as i32;
        let fraction = bits & ((1_u64 << 52) - 1);
        if exponent == 0 && fraction == 0 {
            return Self {
                numerator: BigInt::from(0_u8),
                denominator: BigInt::from(1_u8),
            };
        }
        let (mantissa, power) = if exponent == 0 {
            (fraction, -1022 - 52)
        } else {
            ((1_u64 << 52) | fraction, exponent - 1023 - 52)
        };
        let mut numerator = BigInt::from(mantissa);
        if negative {
            numerator = -numerator;
        }
        let denominator = if power >= 0 {
            numerator <<= power as usize;
            BigInt::from(1_u8)
        } else {
            BigInt::from(1_u8) << ((-power) as usize)
        };
        Self {
            numerator,
            denominator,
        }
    }

    fn add_exact(&self, rhs: &Self) -> Self {
        Self {
            numerator: &self.numerator * &rhs.denominator + &rhs.numerator * &self.denominator,
            denominator: &self.denominator * &rhs.denominator,
        }
    }

    fn sub_exact(&self, rhs: &Self) -> Self {
        Self {
            numerator: &self.numerator * &rhs.denominator - &rhs.numerator * &self.denominator,
            denominator: &self.denominator * &rhs.denominator,
        }
    }

    fn mul_exact(&self, rhs: &Self) -> Self {
        Self {
            numerator: &self.numerator * &rhs.numerator,
            denominator: &self.denominator * &rhs.denominator,
        }
    }

    fn div_exact(&self, rhs: &Self) -> Option<Self> {
        if rhs.numerator == BigInt::from(0_u8) {
            return None;
        }
        let mut numerator = &self.numerator * &rhs.denominator;
        let mut denominator = &self.denominator * &rhs.numerator;
        if denominator.sign() == num_bigint::Sign::Minus {
            numerator = -numerator;
            denominator = -denominator;
        }
        Some(Self {
            numerator,
            denominator,
        })
    }

    fn compare(&self, rhs: &Self) -> Ordering {
        (&self.numerator * &rhs.denominator).cmp(&(&rhs.numerator * &self.denominator))
    }
}

fn random_finite_f64(rng: &mut SeededRng) -> f64 {
    let bits = rng.next_u64();
    let sign = bits & (1_u64 << 63);
    let exponent = ((bits >> 32) % 2046 + 1) << 52;
    let fraction = bits & ((1_u64 << 52) - 1);
    f64::from_bits(sign | exponent | fraction)
}

fn random_finite_f32(rng: &mut SeededRng) -> f32 {
    let bits = rng.next_u64();
    let sign = (bits as u32) & (1_u32 << 31);
    let exponent = (((bits >> 32) % 254 + 1) as u32) << 23;
    let fraction = (bits as u32) & ((1_u32 << 23) - 1);
    f32::from_bits(sign | exponent | fraction)
}

fn assert_interval64_encloses(interval: Interval64, exact: &ExactRational) {
    assert!(!interval.is_empty());
    if interval.lower().is_finite() {
        let lower = ExactRational::from_f64(interval.lower());
        let ordering = lower.compare(exact);
        assert_ne!(
            ordering,
            Ordering::Greater,
            "lower bound excludes exact result"
        );
        if ordering == Ordering::Equal {
            assert!(
                !interval.lower_open(),
                "exact lower endpoint must be closed"
            );
        }
    }
    if interval.upper().is_finite() {
        let upper = ExactRational::from_f64(interval.upper());
        let ordering = exact.compare(&upper);
        assert_ne!(
            ordering,
            Ordering::Greater,
            "upper bound excludes exact result"
        );
        if ordering == Ordering::Equal {
            assert!(
                !interval.upper_open(),
                "exact upper endpoint must be closed"
            );
        }
    }
}

fn assert_interval32_encloses(interval: Interval32, exact: &ExactRational) {
    assert!(!interval.is_empty());
    if interval.lower().is_finite() {
        let lower = ExactRational::from_f64(f64::from(interval.lower()));
        let ordering = lower.compare(exact);
        assert_ne!(
            ordering,
            Ordering::Greater,
            "f32 lower bound excludes exact result"
        );
        if ordering == Ordering::Equal {
            assert!(
                !interval.lower_open(),
                "exact f32 lower endpoint must be closed"
            );
        }
    }
    if interval.upper().is_finite() {
        let upper = ExactRational::from_f64(f64::from(interval.upper()));
        let ordering = exact.compare(&upper);
        assert_ne!(
            ordering,
            Ordering::Greater,
            "f32 upper bound excludes exact result"
        );
        if ordering == Ordering::Equal {
            assert!(
                !interval.upper_open(),
                "exact f32 upper endpoint must be closed"
            );
        }
    }
}

#[test]
fn interval32_and_interval64_arithmetic_enclose_seeded_exact_rational_results() {
    let mut rng = SeededRng(0x1A7E_2026_1225_0001);
    for _ in 0..96 {
        let left = random_finite_f64(&mut rng);
        let right = random_finite_f64(&mut rng);
        let exact_left = ExactRational::from_f64(left);
        let exact_right = ExactRational::from_f64(right);
        let left_interval = Interval64::point(left).unwrap();
        let right_interval = Interval64::point(right).unwrap();

        assert_interval64_encloses(
            left_interval.checked_add(right_interval).unwrap(),
            &exact_left.add_exact(&exact_right),
        );
        assert_interval64_encloses(
            left_interval.checked_sub(right_interval).unwrap(),
            &exact_left.sub_exact(&exact_right),
        );
        assert_interval64_encloses(
            left_interval.checked_mul(right_interval).unwrap(),
            &exact_left.mul_exact(&exact_right),
        );
        if let Some(exact) = exact_left.div_exact(&exact_right) {
            assert_interval64_encloses(left_interval.checked_div(right_interval).unwrap(), &exact);
        }

        let left32 = random_finite_f32(&mut rng);
        let right32 = random_finite_f32(&mut rng);
        let exact_left32 = ExactRational::from_f64(f64::from(left32));
        let exact_right32 = ExactRational::from_f64(f64::from(right32));
        let left_interval32 = Interval32::point(left32).unwrap();
        let right_interval32 = Interval32::point(right32).unwrap();

        assert_interval32_encloses(
            left_interval32.checked_add(right_interval32).unwrap(),
            &exact_left32.add_exact(&exact_right32),
        );
        assert_interval32_encloses(
            left_interval32.checked_sub(right_interval32).unwrap(),
            &exact_left32.sub_exact(&exact_right32),
        );
        assert_interval32_encloses(
            left_interval32.checked_mul(right_interval32).unwrap(),
            &exact_left32.mul_exact(&exact_right32),
        );
        if let Some(exact) = exact_left32.div_exact(&exact_right32) {
            assert_interval32_encloses(
                left_interval32.checked_div(right_interval32).unwrap(),
                &exact,
            );
        }
    }
}
