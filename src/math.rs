//! Exact mathematical primitives used by Aflyx's semantic and verification layers.
//!
//! These helpers are not yet source-language syntax or a complete theorem prover.
//! Operations fail explicitly when the chosen fixed-width representation cannot
//! preserve an exact result.

use std::cmp::Ordering;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MathError {
    DivisionByZero,
    Overflow,
}

fn gcd(mut left: u128, mut right: u128) -> u128 {
    while right != 0 {
        let remainder = left % right;
        left = right;
        right = remainder;
    }
    left
}

fn magnitude(value: i128) -> u128 {
    value.unsigned_abs()
}

fn divide_signed(value: i128, divisor: u128) -> Result<i128, MathError> {
    if value == 0 {
        return Ok(0);
    }
    if divisor == (1_u128 << 127) && value == i128::MIN {
        return Ok(-1);
    }
    let divisor = i128::try_from(divisor).map_err(|_| MathError::Overflow)?;
    value.checked_div(divisor).ok_or(MathError::Overflow)
}

/// A normalized exact rational with a positive, nonzero unsigned denominator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rational {
    numerator: i128,
    denominator: u128,
}

impl Rational {
    pub fn new(numerator: i128, denominator: u128) -> Result<Self, MathError> {
        if denominator == 0 {
            return Err(MathError::DivisionByZero);
        }
        if numerator == 0 {
            return Ok(Self {
                numerator: 0,
                denominator: 1,
            });
        }
        let divisor = gcd(magnitude(numerator), denominator);
        Ok(Self {
            numerator: divide_signed(numerator, divisor)?,
            denominator: denominator / divisor,
        })
    }

    pub const fn integer(value: i128) -> Self {
        Self {
            numerator: value,
            denominator: 1,
        }
    }

    pub const fn numerator(self) -> i128 {
        self.numerator
    }

    pub const fn denominator(self) -> u128 {
        self.denominator
    }

    pub fn checked_add(self, other: Self) -> Result<Self, MathError> {
        let common = gcd(self.denominator, other.denominator);
        let left_scale =
            i128::try_from(other.denominator / common).map_err(|_| MathError::Overflow)?;
        let right_scale =
            i128::try_from(self.denominator / common).map_err(|_| MathError::Overflow)?;
        let left = self
            .numerator
            .checked_mul(left_scale)
            .ok_or(MathError::Overflow)?;
        let right = other
            .numerator
            .checked_mul(right_scale)
            .ok_or(MathError::Overflow)?;
        let numerator = left.checked_add(right).ok_or(MathError::Overflow)?;
        let denominator = self
            .denominator
            .checked_mul(other.denominator / common)
            .ok_or(MathError::Overflow)?;
        Self::new(numerator, denominator)
    }

    pub fn checked_sub(self, other: Self) -> Result<Self, MathError> {
        let negated = other
            .numerator
            .checked_neg()
            .ok_or(MathError::Overflow)?;
        self.checked_add(Self {
            numerator: negated,
            denominator: other.denominator,
        })
    }

    pub fn checked_mul(self, other: Self) -> Result<Self, MathError> {
        let cross_left = gcd(magnitude(self.numerator), other.denominator);
        let cross_right = gcd(magnitude(other.numerator), self.denominator);
        let left_num = divide_signed(self.numerator, cross_left)?;
        let right_num = divide_signed(other.numerator, cross_right)?;
        let left_den = self.denominator / cross_right;
        let right_den = other.denominator / cross_left;
        let numerator = left_num
            .checked_mul(right_num)
            .ok_or(MathError::Overflow)?;
        let denominator = left_den
            .checked_mul(right_den)
            .ok_or(MathError::Overflow)?;
        Self::new(numerator, denominator)
    }

    pub fn checked_div(self, other: Self) -> Result<Self, MathError> {
        if other.numerator == 0 {
            return Err(MathError::DivisionByZero);
        }
        if self.numerator == 0 {
            return Ok(Self::integer(0));
        }
        let sign = if other.numerator < 0 { -1_i128 } else { 1_i128 };
        let other_denominator =
            i128::try_from(other.denominator).map_err(|_| MathError::Overflow)?;
        let numerator = self
            .numerator
            .checked_mul(other_denominator)
            .and_then(|value| value.checked_mul(sign))
            .ok_or(MathError::Overflow)?;
        let denominator = self
            .denominator
            .checked_mul(magnitude(other.numerator))
            .ok_or(MathError::Overflow)?;
        Self::new(numerator, denominator)
    }

    /// Exact comparison; returns Overflow rather than using an inexact float.
    pub fn checked_cmp(self, other: Self) -> Result<Ordering, MathError> {
        let left_scale =
            i128::try_from(other.denominator).map_err(|_| MathError::Overflow)?;
        let right_scale =
            i128::try_from(self.denominator).map_err(|_| MathError::Overflow)?;
        let left = self
            .numerator
            .checked_mul(left_scale)
            .ok_or(MathError::Overflow)?;
        let right = other
            .numerator
            .checked_mul(right_scale)
            .ok_or(MathError::Overflow)?;
        Ok(left.cmp(&right))
    }
}

/// A finite mathematical set with deterministic iteration and exact set operations.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FiniteSet<T: Ord> {
    elements: BTreeSet<T>,
}

impl<T: Ord> FiniteSet<T> {
    pub fn new(elements: impl IntoIterator<Item = T>) -> Self {
        Self {
            elements: elements.into_iter().collect(),
        }
    }

    pub fn contains(&self, value: &T) -> bool {
        self.elements.contains(value)
    }

    pub fn is_subset(&self, other: &Self) -> bool {
        self.elements.is_subset(&other.elements)
    }

    pub fn union(&self, other: &Self) -> Self
    where
        T: Clone,
    {
        Self {
            elements: self.elements.union(&other.elements).cloned().collect(),
        }
    }

    pub fn intersection(&self, other: &Self) -> Self
    where
        T: Clone,
    {
        Self {
            elements: self
                .elements
                .intersection(&other.elements)
                .cloned()
                .collect(),
        }
    }

    pub fn difference(&self, other: &Self) -> Self
    where
        T: Clone,
    {
        Self {
            elements: self.elements.difference(&other.elements).cloned().collect(),
        }
    }

    pub fn len(&self) -> usize {
        self.elements.len()
    }

    pub fn is_empty(&self) -> bool {
        self.elements.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.elements.iter()
    }
}

/// Mathematical divisibility: d | n iff some integer k satisfies n = d*k.
/// Consequently, 0 divides only 0.
pub const fn divides(divisor: i128, value: i128) -> bool {
    if divisor == 0 {
        value == 0
    } else if divisor == -1 {
        true
    } else {
        value % divisor == 0
    }
}

/// Congruence modulo a positive modulus: a ≡ b (mod m).
pub fn congruent(left: i128, right: i128, modulus: u128) -> Result<bool, MathError> {
    if modulus == 0 {
        return Err(MathError::DivisionByZero);
    }
    let modulus = i128::try_from(modulus).map_err(|_| MathError::Overflow)?;
    let difference = left.checked_sub(right).ok_or(MathError::Overflow)?;
    Ok(difference.rem_euclid(modulus) == 0)
}

/// Finite-domain semantics for universal quantification.
pub fn forall<T>(
    domain: impl IntoIterator<Item = T>,
    mut predicate: impl FnMut(&T) -> bool,
) -> bool {
    domain.into_iter().all(|value| predicate(&value))
}

/// Finite-domain semantics for existential quantification.
pub fn exists<T>(
    domain: impl IntoIterator<Item = T>,
    mut predicate: impl FnMut(&T) -> bool,
) -> bool {
    domain.into_iter().any(|value| predicate(&value))
}

#[cfg(test)]
mod tests {
    use super::{FiniteSet, MathError, Rational, congruent, divides, exists, forall};
    use std::cmp::Ordering;

    #[test]
    fn rational_values_are_normalized_and_exact() {
        let half = Rational::new(2, 4).unwrap();
        let third = Rational::new(1, 3).unwrap();
        assert_eq!(half, Rational::new(1, 2).unwrap());
        assert_eq!(
            Rational::new(i128::MIN, 1_u128 << 127).unwrap(),
            Rational::integer(-1)
        );
        assert_eq!(Rational::new(0, u128::MAX).unwrap(), Rational::integer(0));
        assert_eq!(half.checked_add(third).unwrap(), Rational::new(5, 6).unwrap());
        assert_eq!(half.checked_mul(third).unwrap(), Rational::new(1, 6).unwrap());
        assert_eq!(half.checked_div(third).unwrap(), Rational::new(3, 2).unwrap());
        assert_eq!(half.checked_cmp(third).unwrap(), Ordering::Greater);
    }

    #[test]
    fn rational_arithmetic_reports_zero_division_and_overflow() {
        assert_eq!(Rational::new(1, 0), Err(MathError::DivisionByZero));
        assert_eq!(
            Rational::integer(1).checked_div(Rational::integer(0)),
            Err(MathError::DivisionByZero)
        );
        assert_eq!(
            Rational::integer(i128::MAX).checked_add(Rational::integer(1)),
            Err(MathError::Overflow)
        );
    }

    #[test]
    fn finite_sets_obey_union_intersection_difference_and_subset() {
        let left = FiniteSet::new([1, 2, 3]);
        let right = FiniteSet::new([3, 4]);
        assert_eq!(left.union(&right), FiniteSet::new([1, 2, 3, 4]));
        assert_eq!(left.intersection(&right), FiniteSet::new([3]));
        assert_eq!(left.difference(&right), FiniteSet::new([1, 2]));
        assert!(FiniteSet::new([1, 2]).is_subset(&left));
        assert!(!right.is_subset(&left));
    }

    #[test]
    fn divisibility_and_congruence_use_integer_definitions() {
        assert!(divides(0, 0));
        assert!(!divides(0, 7));
        assert!(divides(-3, 12));
        assert!(divides(-1, i128::MIN));
        assert!(congruent(-1, 5, 6).unwrap());
        assert!(!congruent(1, 5, 6).unwrap());
        assert_eq!(congruent(1, 2, 0), Err(MathError::DivisionByZero));
    }

    #[test]
    fn finite_quantifiers_follow_empty_domain_laws() {
        assert!(forall(Vec::<i32>::new(), |_| false));
        assert!(!exists(Vec::<i32>::new(), |_| true));
        assert!(forall([2, 4, 6], |value| *value % 2 == 0));
        assert!(exists([1, 3, 4], |value| value % 2 == 0));
    }
}
