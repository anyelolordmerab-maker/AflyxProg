//! Checked dense linear algebra primitives for scientific workloads.
//!
//! This module is a portable scalar F64 reference implementation. It is not a
//! BLAS replacement and does not provide tensor storage or GPU execution.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinearAlgebraError {
    DimensionOverflow,
    InvalidDataLength,
    DimensionMismatch,
    NotSquare,
    SingularMatrix,
    NonFiniteValue,
    InvalidTolerance,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MatrixF64 {
    rows: usize,
    cols: usize,
    data: Vec<f64>,
}

impl MatrixF64 {
    pub fn new(rows: usize, cols: usize, data: Vec<f64>) -> Result<Self, LinearAlgebraError> {
        let expected = rows
            .checked_mul(cols)
            .ok_or(LinearAlgebraError::DimensionOverflow)?;
        if data.len() != expected {
            return Err(LinearAlgebraError::InvalidDataLength);
        }
        if data.iter().any(|value| !value.is_finite()) {
            return Err(LinearAlgebraError::NonFiniteValue);
        }
        Ok(Self { rows, cols, data })
    }

    pub fn zeros(rows: usize, cols: usize) -> Result<Self, LinearAlgebraError> {
        let len = rows
            .checked_mul(cols)
            .ok_or(LinearAlgebraError::DimensionOverflow)?;
        Self::new(rows, cols, vec![0.0; len])
    }

    pub fn identity(size: usize) -> Result<Self, LinearAlgebraError> {
        let mut matrix = Self::zeros(size, size)?;
        for index in 0..size {
            matrix.data[index * size + index] = 1.0;
        }
        Ok(matrix)
    }

    pub fn rows(&self) -> usize {
        self.rows
    }
    pub fn cols(&self) -> usize {
        self.cols
    }
    pub fn as_slice(&self) -> &[f64] {
        &self.data
    }

    pub fn get(&self, row: usize, col: usize) -> Option<f64> {
        if row >= self.rows || col >= self.cols {
            return None;
        }
        self.data.get(row * self.cols + col).copied()
    }

    pub fn transpose(&self) -> Result<Self, LinearAlgebraError> {
        let mut output = Self::zeros(self.cols, self.rows)?;
        for row in 0..self.rows {
            for col in 0..self.cols {
                output.data[col * self.rows + row] = self.data[row * self.cols + col];
            }
        }
        Ok(output)
    }

    pub fn add(&self, rhs: &Self) -> Result<Self, LinearAlgebraError> {
        if (self.rows, self.cols) != (rhs.rows, rhs.cols) {
            return Err(LinearAlgebraError::DimensionMismatch);
        }
        let data = self
            .data
            .iter()
            .zip(&rhs.data)
            .map(|(a, b)| a + b)
            .collect::<Vec<_>>();
        Self::new(self.rows, self.cols, data)
    }

    pub fn multiply(&self, rhs: &Self) -> Result<Self, LinearAlgebraError> {
        if self.cols != rhs.rows {
            return Err(LinearAlgebraError::DimensionMismatch);
        }
        let mut output = Self::zeros(self.rows, rhs.cols)?;
        for row in 0..self.rows {
            for inner in 0..self.cols {
                let left = self.data[row * self.cols + inner];
                for col in 0..rhs.cols {
                    let index = row * rhs.cols + col;
                    output.data[index] += left * rhs.data[inner * rhs.cols + col];
                }
            }
        }
        if output.data.iter().any(|value| !value.is_finite()) {
            return Err(LinearAlgebraError::NonFiniteValue);
        }
        Ok(output)
    }

    pub fn lu(&self, tolerance: f64) -> Result<LuDecomposition, LinearAlgebraError> {
        validate_tolerance(tolerance)?;
        if self.rows != self.cols {
            return Err(LinearAlgebraError::NotSquare);
        }
        let size = self.rows;
        let mut factors = self.clone();
        let mut permutation = (0..size).collect::<Vec<_>>();
        let mut parity = 1_i8;
        for pivot_col in 0..size {
            let mut pivot_row = pivot_col;
            for row in (pivot_col + 1)..size {
                if factors.data[row * size + pivot_col].abs()
                    > factors.data[pivot_row * size + pivot_col].abs()
                {
                    pivot_row = row;
                }
            }
            let pivot = factors.data[pivot_row * size + pivot_col];
            if pivot.abs() <= tolerance {
                return Err(LinearAlgebraError::SingularMatrix);
            }
            if pivot_row != pivot_col {
                for col in 0..size {
                    factors
                        .data
                        .swap(pivot_row * size + col, pivot_col * size + col);
                }
                permutation.swap(pivot_row, pivot_col);
                parity = -parity;
            }
            let diagonal = factors.data[pivot_col * size + pivot_col];
            for row in (pivot_col + 1)..size {
                let index = row * size + pivot_col;
                factors.data[index] /= diagonal;
                let multiplier = factors.data[index];
                for col in (pivot_col + 1)..size {
                    factors.data[row * size + col] -=
                        multiplier * factors.data[pivot_col * size + col];
                }
            }
        }
        if factors.data.iter().any(|value| !value.is_finite()) {
            return Err(LinearAlgebraError::NonFiniteValue);
        }
        Ok(LuDecomposition {
            factors,
            permutation,
            parity,
        })
    }

    pub fn determinant(&self, tolerance: f64) -> Result<f64, LinearAlgebraError> {
        let lu = self.lu(tolerance)?;
        let mut determinant = f64::from(lu.parity);
        for index in 0..self.rows {
            determinant *= lu.factors.data[index * self.cols + index];
        }
        if determinant.is_finite() {
            Ok(determinant)
        } else {
            Err(LinearAlgebraError::NonFiniteValue)
        }
    }

    pub fn solve(&self, rhs: &[f64], tolerance: f64) -> Result<Vec<f64>, LinearAlgebraError> {
        if rhs.len() != self.rows {
            return Err(LinearAlgebraError::DimensionMismatch);
        }
        if rhs.iter().any(|value| !value.is_finite()) {
            return Err(LinearAlgebraError::NonFiniteValue);
        }
        self.lu(tolerance)?.solve(rhs)
    }

    /// Modified Gram-Schmidt QR for full-column-rank matrices.
    /// Use Householder QR or SVD for ill-conditioned/rank-deficient problems.
    pub fn qr(&self, tolerance: f64) -> Result<(Self, Self), LinearAlgebraError> {
        validate_tolerance(tolerance)?;
        if self.rows < self.cols {
            return Err(LinearAlgebraError::DimensionMismatch);
        }
        let mut q = Self::zeros(self.rows, self.cols)?;
        let mut r = Self::zeros(self.cols, self.cols)?;
        for col in 0..self.cols {
            let mut vector = (0..self.rows)
                .map(|row| self.data[row * self.cols + col])
                .collect::<Vec<_>>();
            for previous in 0..col {
                let mut projection = 0.0;
                for (row, value) in vector.iter().enumerate() {
                    projection += q.data[row * self.cols + previous] * value;
                }
                r.data[previous * self.cols + col] = projection;
                for (row, value) in vector.iter_mut().enumerate() {
                    *value -= projection * q.data[row * self.cols + previous];
                }
            }
            let norm = vector.iter().map(|value| value * value).sum::<f64>().sqrt();
            if !norm.is_finite() {
                return Err(LinearAlgebraError::NonFiniteValue);
            }
            if norm <= tolerance {
                return Err(LinearAlgebraError::SingularMatrix);
            }
            r.data[col * self.cols + col] = norm;
            for (row, value) in vector.iter().enumerate() {
                q.data[row * self.cols + col] = *value / norm;
            }
        }
        Ok((q, r))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LuDecomposition {
    factors: MatrixF64,
    permutation: Vec<usize>,
    parity: i8,
}

impl LuDecomposition {
    pub fn size(&self) -> usize {
        self.permutation.len()
    }
    pub fn permutation(&self) -> &[usize] {
        &self.permutation
    }

    pub fn solve(&self, rhs: &[f64]) -> Result<Vec<f64>, LinearAlgebraError> {
        let size = self.size();
        if rhs.len() != size {
            return Err(LinearAlgebraError::DimensionMismatch);
        }
        if rhs.iter().any(|value| !value.is_finite()) {
            return Err(LinearAlgebraError::NonFiniteValue);
        }
        let mut solution = self
            .permutation
            .iter()
            .map(|index| rhs[*index])
            .collect::<Vec<_>>();
        for row in 0..size {
            for col in 0..row {
                solution[row] -= self.factors.data[row * size + col] * solution[col];
            }
        }
        for row in (0..size).rev() {
            for col in (row + 1)..size {
                solution[row] -= self.factors.data[row * size + col] * solution[col];
            }
            solution[row] /= self.factors.data[row * size + row];
        }
        if solution.iter().any(|value| !value.is_finite()) {
            return Err(LinearAlgebraError::NonFiniteValue);
        }
        Ok(solution)
    }
}

fn validate_tolerance(tolerance: f64) -> Result<(), LinearAlgebraError> {
    if tolerance.is_finite() && tolerance >= 0.0 {
        Ok(())
    } else {
        Err(LinearAlgebraError::InvalidTolerance)
    }
}

#[cfg(test)]
mod tests {
    use super::{LinearAlgebraError as Error, MatrixF64};

    #[test]
    fn validates_dimensions_and_finite_values() {
        assert_eq!(
            MatrixF64::new(2, 2, vec![1.0]),
            Err(Error::InvalidDataLength)
        );
        assert_eq!(
            MatrixF64::new(1, 1, vec![f64::NAN]),
            Err(Error::NonFiniteValue)
        );
        assert_eq!(
            MatrixF64::zeros(usize::MAX, 2),
            Err(Error::DimensionOverflow)
        );
    }

    #[test]
    fn transpose_add_and_multiply_are_dimension_checked() {
        let a = MatrixF64::new(2, 2, vec![1.0, 2.0, 3.0, 4.0]).unwrap();
        let b = MatrixF64::new(2, 2, vec![5.0, 6.0, 7.0, 8.0]).unwrap();
        assert_eq!(a.transpose().unwrap().as_slice(), &[1.0, 3.0, 2.0, 4.0]);
        assert_eq!(a.add(&b).unwrap().as_slice(), &[6.0, 8.0, 10.0, 12.0]);
        assert_eq!(
            a.multiply(&b).unwrap().as_slice(),
            &[19.0, 22.0, 43.0, 50.0]
        );
        assert_eq!(
            a.multiply(&MatrixF64::identity(3).unwrap()),
            Err(Error::DimensionMismatch)
        );
    }

    #[test]
    fn lu_pivots_and_solves_linear_systems() {
        let a = MatrixF64::new(2, 2, vec![0.0, 2.0, 1.0, 3.0]).unwrap();
        let solution = a.solve(&[4.0, 7.0], 1e-12).unwrap();
        assert!((solution[0] - 1.0).abs() < 1e-12);
        assert!((solution[1] - 2.0).abs() < 1e-12);
        assert!((a.determinant(1e-12).unwrap() + 2.0).abs() < 1e-12);
    }

    #[test]
    fn singular_and_non_square_systems_are_rejected() {
        let singular = MatrixF64::new(2, 2, vec![1.0, 2.0, 2.0, 4.0]).unwrap();
        assert_eq!(singular.lu(1e-12), Err(Error::SingularMatrix));
        let rectangular = MatrixF64::new(2, 3, vec![1.0; 6]).unwrap();
        assert_eq!(rectangular.determinant(1e-12), Err(Error::NotSquare));
    }

    #[test]
    fn qr_reconstructs_full_rank_matrix() {
        let matrix = MatrixF64::new(3, 2, vec![1.0, 1.0, 1.0, 0.0, 0.0, 1.0]).unwrap();
        let (q, r) = matrix.qr(1e-12).unwrap();
        let reconstructed = q.multiply(&r).unwrap();
        for (actual, expected) in reconstructed.as_slice().iter().zip(matrix.as_slice()) {
            assert!((actual - expected).abs() < 1e-10);
        }
        let qtq = q.transpose().unwrap().multiply(&q).unwrap();
        assert!((qtq.get(0, 0).unwrap() - 1.0).abs() < 1e-10);
        assert!(qtq.get(0, 1).unwrap().abs() < 1e-10);
    }
}
