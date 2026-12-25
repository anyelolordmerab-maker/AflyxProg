use std::hint::black_box;
use std::time::Instant;

use aflyx::numeric::{NumericContract, NumericType};
use aflyx::numeric_runtime::{BigInteger, NumericOperator, NumericValue, Rational};
use aflyx::numeric_runtime::decimal::{DecimalContext, DecimalFormat, DecimalValue};
use aflyx::numeric_runtime::float::{BinaryFloat, FloatFormat};
use aflyx::numeric_runtime::interval::Interval64;
use aflyx::numeric_runtime::quantized::{Quantized, QuantizedDType};

fn measure(
    name: &str,
    iterations: u64,
    mut operation: impl FnMut(),
) {
    let start = Instant::now();
    for _ in 0..iterations {
        operation();
    }
    let elapsed = start.elapsed();
    let nanos_per_operation = elapsed.as_nanos() as f64 / iterations as f64;
    println!(
        "{name:20} {iterations:>10} iterations  {nanos_per_operation:>12.2} ns/op  ({elapsed:?})"
    );
}

fn main() {
    let integer_left = NumericValue::integer(NumericType::I64, BigInteger::from(123_i128)).unwrap();
    let integer_right = NumericValue::integer(NumericType::I64, BigInteger::from(7_i128)).unwrap();
    let integer_contract = NumericContract::checked(NumericType::I64);
    measure("i64-add", 1_000_000, || {
        black_box(
            integer_left
                .binary(
                    black_box(&integer_right),
                    NumericOperator::Add,
                    integer_contract,
                )
                .unwrap(),
        );
    });

    let bigint_left = NumericValue::BigInt(BigInteger::from(1_i128 << 100));
    let bigint_right = NumericValue::BigInt(BigInteger::from(12345_i128));
    let bigint_contract = NumericContract::checked(NumericType::BigInt);
    measure("bigint-add", 250_000, || {
        black_box(
            bigint_left
                .binary(
                    black_box(&bigint_right),
                    NumericOperator::Add,
                    bigint_contract,
                )
                .unwrap(),
        );
    });

    let rational_left = NumericValue::Rational(Rational::new(1234567_i64, 891011_i64).unwrap());
    let rational_right = NumericValue::Rational(Rational::new(7_i64, 13_i64).unwrap());
    let rational_contract = NumericContract::checked(NumericType::Rational);
    measure("rational-add", 100_000, || {
        black_box(
            rational_left
                .binary(
                    black_box(&rational_right),
                    NumericOperator::Add,
                    rational_contract,
                )
                .unwrap(),
        );
    });

    let float_left = NumericValue::Float(BinaryFloat::from_f64(1.23456789, FloatFormat::F64));
    let float_right = NumericValue::Float(BinaryFloat::from_f64(0.0000001, FloatFormat::F64));
    let float_contract = NumericContract::checked(NumericType::F64);
    measure("f64-add", 1_000_000, || {
        black_box(
            float_left
                .binary(
                    black_box(&float_right),
                    NumericOperator::Add,
                    float_contract,
                )
                .unwrap(),
        );
    });

    let decimal_left = NumericValue::Decimal {
        format: DecimalFormat::Decimal64,
        value: DecimalValue::parse("12345.6789", DecimalContext::decimal64())
            .unwrap()
            .value,
    };
    let decimal_right = NumericValue::Decimal {
        format: DecimalFormat::Decimal64,
        value: DecimalValue::parse("0.0001", DecimalContext::decimal64())
            .unwrap()
            .value,
    };
    let decimal_contract = NumericContract::checked(NumericType::Decimal64);
    measure("decimal64-add", 100_000, || {
        black_box(
            decimal_left
                .binary(
                    black_box(&decimal_right),
                    NumericOperator::Add,
                    decimal_contract,
                )
                .unwrap(),
        );
    });

    let interval_left = NumericValue::Interval64(Interval64::new(1.0, 1.5).unwrap());
    let interval_right = NumericValue::Interval64(Interval64::new(0.25, 0.5).unwrap());
    let interval_contract = NumericContract::checked(NumericType::Interval64);
    measure("interval64-add", 100_000, || {
        black_box(
            interval_left
                .binary(
                    black_box(&interval_right),
                    NumericOperator::Add,
                    interval_contract,
                )
                .unwrap(),
        );
    });

    let quantized_left = NumericValue::Quantized(
        Quantized::new(QuantizedDType::QInt8, 12, 0.25, 0).unwrap(),
    );
    let quantized_right = NumericValue::Quantized(
        Quantized::new(QuantizedDType::QInt8, 4, 0.25, 0).unwrap(),
    );
    let quantized_contract = NumericContract::checked(NumericType::QInt8);
    measure("qint8-add", 100_000, || {
        black_box(
            quantized_left
                .binary(
                    black_box(&quantized_right),
                    NumericOperator::Add,
                    quantized_contract,
                )
                .unwrap(),
        );
    });

}
