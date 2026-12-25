use aflyx::mir;
use aflyx::numeric::{NumericContract, NumericType, OverflowMode, parse_float_literal, parse_integer_literal};
use aflyx::numeric_runtime::{NumericOperator, NumericRuntimeError, NumericValue};
use aflyx::program::parse_program;
use num_bigint::BigInt;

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
            other => panic!(
                "{ty:?}: {left} {operator:?} {right}, policy {overflow:?}: {other:?}"
            ),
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
    const ALPHABET: &[u8] =
        b"0123456789abcdefABCDEF_+-*/%&|^~!<>=()[]{}:,.;# \n\t";
    let mut rng = SeededRng(0xF022_1225_2026_0001);

    for _ in 0..4096 {
        let length = (rng.next_u64() % 96) as usize;
        let mut source = String::with_capacity(length);
        for _ in 0..length {
            source.push(char::from(ALPHABET[(rng.next_u64() as usize) % ALPHABET.len()]));
        }

        let _ = parse_integer_literal(&source);
        let _ = parse_float_literal(&source);

        let (program, diagnostics) = parse_program(&source);
        if diagnostics.is_empty() {
            let resolution = aflyx::symbols::resolve(&program);
            if resolution.is_valid()
                && let Ok(hir) = aflyx::hir::lower_program(&program, &resolution)
            {
                let _ = mir::lower(&hir);
            }
        }
    }
}
