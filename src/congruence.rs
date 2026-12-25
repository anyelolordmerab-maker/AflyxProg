//! Congruence abstract domain for integer divisibility and residue analysis.
//!
//! A value represents { residue + k * modulus | k ∈ Z }.
//! Modulus 0 denotes one exact constant; modulus 1 denotes TOP.
//! Arithmetic is conservative: host-integer overflow widens to TOP.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Congruence {
    residue: i128,
    modulus: i128,
}

impl Congruence {
    /// The unconstrained set of all integers.
    pub const fn top() -> Self {
        Self {
            residue: 0,
            modulus: 1,
        }
    }

    /// The singleton set containing exactly `value`.
    pub const fn constant(value: i128) -> Self {
        Self {
            residue: value,
            modulus: 0,
        }
    }

    /// Construct a normalized congruence. A negative modulus is invalid and
    /// conservatively produces TOP; zero denotes an exact constant.
    pub fn new(residue: i128, modulus: i128) -> Self {
        if modulus < 0 {
            return Self::top();
        }
        if modulus == 0 {
            return Self::constant(residue);
        }
        Self {
            residue: residue.rem_euclid(modulus),
            modulus,
        }
    }

    pub const fn residue(self) -> i128 {
        self.residue
    }

    pub const fn modulus(self) -> i128 {
        self.modulus
    }

    pub const fn is_top(self) -> bool {
        self.modulus == 1
    }

    pub const fn is_constant(self) -> bool {
        self.modulus == 0
    }

    pub fn contains(self, value: i128) -> bool {
        if self.modulus == 0 {
            value == self.residue
        } else {
            value.rem_euclid(self.modulus) == self.residue
        }
    }

    /// Least upper bound: the least congruence containing both operands.
    pub fn join(self, other: Self) -> Self {
        let Some(delta) = self
            .residue
            .checked_sub(other.residue)
            .and_then(i128::checked_abs)
        else {
            return Self::top();
        };
        Self::new(self.residue, gcd(gcd(self.modulus, other.modulus), delta))
    }

    /// Abstract negation; host-integer overflow widens to TOP.
    pub fn neg(self) -> Self {
        match self.residue.checked_neg() {
            Some(residue) => Self::new(residue, self.modulus),
            None => Self::top(),
        }
    }

    /// Intersects two congruence classes using the generalized Chinese remainder theorem.
    /// None denotes an empty intersection; arithmetic overflow conservatively yields TOP.
    pub fn meet(self, other: Self) -> Option<Self> {
        if self.modulus == 0 {
            return other.contains(self.residue).then_some(self);
        }
        if other.modulus == 0 {
            return self.contains(other.residue).then_some(other);
        }

        let gcd = gcd(self.modulus, other.modulus);
        let difference = other.residue.checked_sub(self.residue)?;
        if difference % gcd != 0 {
            return None;
        }
        let left_reduced = self.modulus / gcd;
        let right_reduced = other.modulus / gcd;
        let Some(modulus) = left_reduced.checked_mul(other.modulus) else {
            return Some(Self::top());
        };
        if right_reduced == 1 {
            return Some(Self::new(self.residue, modulus));
        }

        let Some((1, inverse, _)) = extended_gcd(left_reduced, right_reduced) else {
            return Some(Self::top());
        };
        let Some(step) = (difference / gcd)
            .checked_mul(inverse)
            .map(|value| value.rem_euclid(right_reduced))
        else {
            return Some(Self::top());
        };
        let Some(offset) = self.modulus.checked_mul(step) else {
            return Some(Self::top());
        };
        let Some(residue) = self.residue.checked_add(offset) else {
            return Some(Self::top());
        };
        Some(Self::new(residue, modulus))
    }

    /// Proves whether every represented value is divisible by a positive divisor.
    pub fn is_multiple_of(self, divisor: i128) -> Option<bool> {
        let divisor = divisor.checked_abs()?;
        if divisor == 0 {
            return None;
        }
        if self.modulus == 0 || self.modulus % divisor == 0 {
            Some(self.residue % divisor == 0)
        } else {
            None
        }
    }

    /// Abstract addition; contains every concrete pairwise sum.
    #[allow(clippy::should_implement_trait)]
    pub fn add(self, other: Self) -> Self {
        let Some(residue) = self.residue.checked_add(other.residue) else {
            return Self::top();
        };
        Self::new(residue, gcd(self.modulus, other.modulus))
    }

    /// Abstract subtraction; contains every concrete pairwise difference.
    #[allow(clippy::should_implement_trait)]
    pub fn sub(self, other: Self) -> Self {
        let Some(residue) = self.residue.checked_sub(other.residue) else {
            return Self::top();
        };
        Self::new(residue, gcd(self.modulus, other.modulus))
    }

    /// Abstract multiplication using the subgroup generated by a*n, b*m,
    /// and m*n for (a + mZ) * (b + nZ).
    #[allow(clippy::should_implement_trait)]
    pub fn mul(self, other: Self) -> Self {
        let Some(residue) = self.residue.checked_mul(other.residue) else {
            return Self::top();
        };
        let Some(first) = self
            .residue
            .checked_mul(other.modulus)
            .and_then(i128::checked_abs)
        else {
            return Self::top();
        };
        let Some(second) = other
            .residue
            .checked_mul(self.modulus)
            .and_then(i128::checked_abs)
        else {
            return Self::top();
        };
        let Some(third) = self.modulus.checked_mul(other.modulus) else {
            return Self::top();
        };
        Self::new(residue, gcd(gcd(first, second), third))
    }
}

fn extended_gcd(mut left: i128, mut right: i128) -> Option<(i128, i128, i128)> {
    let (mut old_left, mut left_coefficient) = (1_i128, 0_i128);
    let (mut old_right, mut right_coefficient) = (0_i128, 1_i128);
    while right != 0 {
        let quotient = left / right;
        (left, right) = (right, left.checked_sub(quotient.checked_mul(right)?)?);
        (old_left, left_coefficient) = (
            left_coefficient,
            old_left.checked_sub(quotient.checked_mul(left_coefficient)?)?,
        );
        (old_right, right_coefficient) = (
            right_coefficient,
            old_right.checked_sub(quotient.checked_mul(right_coefficient)?)?,
        );
    }
    Some((left, old_left, old_right))
}

fn gcd(mut left: i128, mut right: i128) -> i128 {
    while right != 0 {
        let remainder = left % right;
        left = right;
        right = remainder;
    }
    left
}

#[cfg(test)]
mod tests {
    use super::Congruence;

    fn assert_binary_sound(
        left: Congruence,
        right: Congruence,
        abstract_result: Congruence,
        operation: fn(i128, i128) -> i128,
    ) {
        for a in -32..=32 {
            if !left.contains(a) {
                continue;
            }
            for b in -32..=32 {
                if right.contains(b) {
                    assert!(
                        abstract_result.contains(operation(a, b)),
                        "{left:?} op {right:?} excluded {a} op {b}"
                    );
                }
            }
        }
    }

    #[test]
    fn normalizes_negative_residues() {
        let value = Congruence::new(-1, 4);
        assert_eq!(value.residue(), 3);
        assert_eq!(value.modulus(), 4);
        assert!(value.contains(-5));
        assert!(value.contains(7));
        assert!(!value.contains(8));
    }

    #[test]
    fn constants_and_top_have_distinct_meanings() {
        assert!(Congruence::constant(7).contains(7));
        assert!(!Congruence::constant(7).contains(8));
        assert!(Congruence::top().contains(i128::MIN));
        assert!(Congruence::top().contains(i128::MAX));
    }

    #[test]
    fn join_contains_both_sampled_sets() {
        let pairs = [
            (Congruence::constant(2), Congruence::constant(8)),
            (Congruence::new(1, 4), Congruence::new(3, 6)),
            (Congruence::new(2, 8), Congruence::new(6, 8)),
            (Congruence::top(), Congruence::constant(9)),
        ];
        for (left, right) in pairs {
            let joined = left.join(right);
            for value in -64..=64 {
                if left.contains(value) || right.contains(value) {
                    assert!(joined.contains(value));
                }
            }
        }
    }

    #[test]
    fn addition_is_sound_for_finite_samples() {
        let left = Congruence::new(1, 4);
        let right = Congruence::new(2, 6);
        assert_binary_sound(left, right, left.add(right), i128::wrapping_add);
    }

    #[test]
    fn subtraction_is_sound_for_finite_samples() {
        let left = Congruence::new(1, 4);
        let right = Congruence::new(2, 6);
        assert_binary_sound(left, right, left.sub(right), i128::wrapping_sub);
    }

    #[test]
    fn multiplication_is_sound_for_finite_samples() {
        let pairs = [
            (Congruence::new(1, 4), Congruence::new(2, 6)),
            (Congruence::constant(-3), Congruence::new(1, 5)),
            (Congruence::constant(0), Congruence::top()),
            (Congruence::constant(7), Congruence::constant(-9)),
        ];
        for (left, right) in pairs {
            assert_binary_sound(left, right, left.mul(right), i128::wrapping_mul);
        }
    }

    #[test]
    fn meet_solves_compatible_and_incompatible_congruences() {
        let left = Congruence::new(1, 4);
        let right = Congruence::new(3, 6);
        assert_eq!(left.meet(right), Some(Congruence::new(9, 12)));
        assert_eq!(
            Congruence::new(0, 2).meet(Congruence::new(1, 2)),
            None
        );
    }

    #[test]
    fn congruence_proves_divisibility() {
        assert_eq!(Congruence::new(4, 6).is_multiple_of(2), Some(true));
        assert_eq!(Congruence::new(3, 6).is_multiple_of(2), Some(false));
        assert_eq!(Congruence::new(1, 3).is_multiple_of(2), None);
    }

    #[test]
    fn arithmetic_overflow_widens_to_top() {
        assert!(
            Congruence::constant(i128::MAX)
                .add(Congruence::constant(1))
                .is_top()
        );
        assert!(
            Congruence::constant(i128::MIN)
                .sub(Congruence::constant(1))
                .is_top()
        );
        assert!(
            Congruence::constant(i128::MAX)
                .mul(Congruence::constant(2))
                .is_top()
        );
    }

    #[test]
    fn multiplying_by_zero_proves_exact_zero() {
        assert_eq!(
            Congruence::constant(0).mul(Congruence::top()),
            Congruence::constant(0)
        );
    }
}
