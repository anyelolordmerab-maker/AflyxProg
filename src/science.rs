//! Scientific and machine-learning type semantics for Aflyx.
//!
//! Metadata-level shape/type inference and scalar forward-mode automatic
//! differentiation. This does not allocate tensors, execute kernels, train
//! models, or provide CUDA/PyTorch interoperability by itself.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NumericType {
    Bool,
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    F16,
    BF16,
    F32,
    F64,
    C64,
    C128,
}

impl NumericType {
    pub const fn is_float(self) -> bool {
        matches!(self, Self::F16 | Self::BF16 | Self::F32 | Self::F64)
    }
    pub const fn is_complex(self) -> bool {
        matches!(self, Self::C64 | Self::C128)
    }
    pub const fn is_integer(self) -> bool {
        matches!(
            self,
            Self::I8
                | Self::I16
                | Self::I32
                | Self::I64
                | Self::U8
                | Self::U16
                | Self::U32
                | Self::U64
        )
    }

    /// Conservative promotion. Unsafe signed/unsigned combinations require an explicit cast.
    pub fn promote(self, other: Self) -> Result<Self, ShapeError> {
        use NumericType::*;
        if self == other {
            return Ok(self);
        }
        if self == Bool {
            return Ok(other);
        }
        if other == Bool {
            return Ok(self);
        }
        if self == C128 || other == C128 {
            return Ok(C128);
        }
        if self == C64 || other == C64 {
            let other = if self == C64 { other } else { self };
            return Ok(if matches!(other, F64 | I32 | I64 | U32 | U64) {
                C128
            } else {
                C64
            });
        }
        if self == F64 || other == F64 {
            return Ok(F64);
        }
        if self == F32 || other == F32 {
            let other = if self == F32 { other } else { self };
            if matches!(other, I64 | U64) {
                return Err(ShapeError::UnsafeNumericPromotion);
            }
            return Ok(F32);
        }
        if self.is_float() || other.is_float() {
            return Ok(F32);
        }
        if (self == U64 && matches!(other, I8 | I16 | I32 | I64))
            || (other == U64 && matches!(self, I8 | I16 | I32 | I64))
        {
            return Err(ShapeError::UnsafeNumericPromotion);
        }
        if self == U64 || other == U64 {
            return Ok(U64);
        }
        if self == I64 || other == I64 {
            return Ok(I64);
        }
        if self == U32 || other == U32 {
            return Ok(I64);
        }
        if self == I32 || other == I32 {
            return Ok(I32);
        }
        if self == U16 || other == U16 || self == I16 || other == I16 {
            return Ok(I32);
        }
        if self == U8 || other == U8 {
            return Ok(I16);
        }
        Ok(I16)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ComputeTarget {
    Host,
    Cuda,
    Rocm,
    Metal,
    Vulkan,
    WebGpu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemoryLayout {
    RowMajor,
    ColumnMajor,
    ExplicitStrides,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShapeConstraint {
    Broadcastable { axis: usize },
    MatmulInnerDimensions,
    ConvolutionInputChannels { groups: u64 },
    ConvolutionOutputChannelsDivisible { groups: u64 },
    ConcatenationDimensionsEqual { axis: usize },
    ReshapeElementCount,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TensorType {
    /// None means a symbolic/dynamic extent, not zero.
    pub shape: Vec<Option<u64>>,
    pub element: NumericType,
    pub target: ComputeTarget,
    pub layout: MemoryLayout,
    /// Runtime guards required because one or more dimensions are dynamic.
    pub constraints: Vec<ShapeConstraint>,
}

impl TensorType {
    pub fn new(shape: Vec<Option<u64>>, element: NumericType) -> Self {
        Self {
            shape,
            element,
            target: ComputeTarget::Host,
            layout: MemoryLayout::RowMajor,
            constraints: Vec::new(),
        }
    }
    pub fn rank(&self) -> usize {
        self.shape.len()
    }
    pub fn numel(&self) -> Option<u64> {
        self.shape
            .iter()
            .try_fold(1_u64, |n, d| n.checked_mul((*d)?))
    }
    pub fn with_target(mut self, target: ComputeTarget) -> Self {
        self.target = target;
        self
    }

    pub fn broadcast(&self, other: &Self) -> Result<Self, ShapeError> {
        if self.target != other.target {
            return Err(ShapeError::TargetMismatch);
        }
        let element = self.element.promote(other.element)?;
        let rank = self.rank().max(other.rank());
        let mut shape = Vec::with_capacity(rank);
        let mut constraints = self
            .constraints
            .iter()
            .chain(&other.constraints)
            .cloned()
            .collect::<Vec<_>>();
        for axis in 0..rank {
            let a = self
                .shape
                .iter()
                .rev()
                .nth(axis)
                .copied()
                .unwrap_or(Some(1));
            let b = other
                .shape
                .iter()
                .rev()
                .nth(axis)
                .copied()
                .unwrap_or(Some(1));
            let (dimension, needs_guard) = broadcast_dim(a, b)?;
            if needs_guard {
                constraints.push(ShapeConstraint::Broadcastable {
                    axis: rank - 1 - axis,
                });
            }
            shape.push(dimension);
        }
        shape.reverse();
        Ok(Self {
            shape,
            element,
            target: self.target,
            layout: MemoryLayout::RowMajor,
            constraints,
        })
    }

    /// NumPy/PyTorch-style batched matrix multiplication shape inference.
    pub fn matmul(&self, other: &Self) -> Result<Self, ShapeError> {
        if self.rank() < 2 || other.rank() < 2 {
            return Err(ShapeError::MatmulRank);
        }
        if self.target != other.target {
            return Err(ShapeError::TargetMismatch);
        }
        let m = self.shape[self.rank() - 2];
        let kl = self.shape[self.rank() - 1];
        let kr = other.shape[other.rank() - 2];
        let n = other.shape[other.rank() - 1];
        if let (Some(a), Some(b)) = (kl, kr) {
            if a != b {
                return Err(ShapeError::MatmulInnerDimension { left: a, right: b });
            }
        }
        let left = Self {
            shape: self.shape[..self.rank() - 2].to_vec(),
            element: self.element,
            target: self.target,
            layout: self.layout,
            constraints: self.constraints.clone(),
        };
        let right = Self {
            shape: other.shape[..other.rank() - 2].to_vec(),
            element: other.element,
            target: other.target,
            layout: other.layout,
            constraints: other.constraints.clone(),
        };
        let batch = left.broadcast(&right)?;
        let mut shape = batch.shape;
        shape.push(m);
        shape.push(n);
        let mut constraints = batch.constraints;
        if kl.is_none() || kr.is_none() {
            constraints.push(ShapeConstraint::MatmulInnerDimensions);
        }
        Ok(Self {
            shape,
            element: self.element.promote(other.element)?,
            target: self.target,
            layout: MemoryLayout::RowMajor,
            constraints,
        })
    }

    /// Infer NCHW 2-D convolution output; padding is symmetric per spatial axis.
    pub fn conv2d_nchw(
        &self,
        weight: &Self,
        stride: [u64; 2],
        padding: [u64; 2],
        dilation: [u64; 2],
        groups: u64,
    ) -> Result<Self, ShapeError> {
        if self.rank() != 4 || weight.rank() != 4 {
            return Err(ShapeError::ConvRank);
        }
        if self.target != weight.target {
            return Err(ShapeError::TargetMismatch);
        }
        if groups == 0 || stride.contains(&0) || dilation.contains(&0) {
            return Err(ShapeError::InvalidConvolutionParameter);
        }
        let (batch, channels, height, width) =
            (self.shape[0], self.shape[1], self.shape[2], self.shape[3]);
        let (outputs, per_group, kh, kw) = (
            weight.shape[0],
            weight.shape[1],
            weight.shape[2],
            weight.shape[3],
        );
        if let Some(output_channels) = outputs {
            if output_channels % groups != 0 {
                return Err(ShapeError::ConvolutionChannels);
            }
        }
        let mut constraints = self
            .constraints
            .iter()
            .chain(&weight.constraints)
            .cloned()
            .collect::<Vec<_>>();
        if let (Some(c), Some(wc)) = (channels, per_group) {
            if c != wc
                .checked_mul(groups)
                .ok_or(ShapeError::DimensionOverflow)?
            {
                return Err(ShapeError::ConvolutionChannels);
            }
        } else {
            constraints.push(ShapeConstraint::ConvolutionInputChannels { groups });
        }
        if outputs.is_none() && groups > 1 {
            constraints.push(ShapeConstraint::ConvolutionOutputChannelsDivisible { groups });
        }
        let oh = conv_output(height, kh, stride[0], padding[0], dilation[0])?;
        let ow = conv_output(width, kw, stride[1], padding[1], dilation[1])?;
        Ok(Self {
            shape: vec![batch, outputs, oh, ow],
            element: self.element.promote(weight.element)?,
            target: self.target,
            layout: MemoryLayout::RowMajor,
            constraints,
        })
    }

    pub fn reduce_sum(&self, axes: &[usize], keep_dimensions: bool) -> Result<Self, ShapeError> {
        let mut normalized = axes.to_vec();
        normalized.sort_unstable();
        normalized.dedup();
        if normalized.iter().any(|axis| *axis >= self.rank()) {
            return Err(ShapeError::AxisOutOfBounds);
        }
        let shape = self
            .shape
            .iter()
            .enumerate()
            .filter_map(|(axis, dim)| {
                if normalized.binary_search(&axis).is_ok() {
                    keep_dimensions.then_some(Some(1))
                } else {
                    Some(*dim)
                }
            })
            .collect();
        Ok(Self {
            shape,
            element: self.element,
            target: self.target,
            layout: MemoryLayout::RowMajor,
            constraints: self.constraints.clone(),
        })
    }
    pub fn reshape(&self, new_shape: Vec<Option<u64>>) -> Result<Self, ShapeError> {
        let old_count = self.numel();
        let new_count = new_shape
            .iter()
            .try_fold(1_u64, |n, d| n.checked_mul((*d)?));
        if let (Some(old), Some(new)) = (old_count, new_count) {
            if old != new {
                return Err(ShapeError::ReshapeElementCount { old, new });
            }
        }
        let mut constraints = self.constraints.clone();
        if old_count.is_none() || new_count.is_none() {
            constraints.push(ShapeConstraint::ReshapeElementCount);
        }
        Ok(Self {
            shape: new_shape,
            element: self.element,
            target: self.target,
            layout: MemoryLayout::RowMajor,
            constraints,
        })
    }

    pub fn transpose(&self, axes: &[usize]) -> Result<Self, ShapeError> {
        if axes.len() != self.rank() {
            return Err(ShapeError::InvalidPermutation);
        }
        let mut seen = vec![false; self.rank()];
        for axis in axes {
            if *axis >= self.rank() || seen[*axis] {
                return Err(ShapeError::InvalidPermutation);
            }
            seen[*axis] = true;
        }
        let shape = axes.iter().map(|axis| self.shape[*axis]).collect();
        Ok(Self {
            shape,
            element: self.element,
            target: self.target,
            layout: MemoryLayout::ExplicitStrides,
            constraints: self.constraints.clone(),
        })
    }

    pub fn concatenate(tensors: &[Self], axis: usize) -> Result<Self, ShapeError> {
        let first = tensors.first().ok_or(ShapeError::EmptyConcatenation)?;
        if axis >= first.rank() {
            return Err(ShapeError::AxisOutOfBounds);
        }
        let mut shape = first.shape.clone();
        let mut total = first.shape[axis];
        let mut element = first.element;
        let mut constraints = tensors
            .iter()
            .flat_map(|tensor| tensor.constraints.iter().cloned())
            .collect::<Vec<_>>();
        for tensor in tensors.iter().skip(1) {
            if tensor.rank() != first.rank() {
                return Err(ShapeError::ConcatenationRank);
            }
            if tensor.target != first.target {
                return Err(ShapeError::TargetMismatch);
            }
            element = element.promote(tensor.element)?;
            for (dim, output_dimension) in shape.iter_mut().enumerate() {
                if dim != axis {
                    match (*output_dimension, tensor.shape[dim]) {
                        (Some(a), Some(b)) if a != b => {
                            return Err(ShapeError::ConcatenationDimension);
                        }
                        (None, _) | (_, None) => {
                            *output_dimension = None;
                            constraints
                                .push(ShapeConstraint::ConcatenationDimensionsEqual { axis: dim });
                        }
                        _ => {}
                    }
                }
            }
            total = match (total, tensor.shape[axis]) {
                (Some(a), Some(b)) => Some(a.checked_add(b).ok_or(ShapeError::DimensionOverflow)?),
                _ => None,
            };
        }
        shape[axis] = total;
        Ok(Self {
            shape,
            element,
            target: first.target,
            layout: MemoryLayout::RowMajor,
            constraints,
        })
    }

    /// Reduction accumulation type, independent from the stored output type.
    pub const fn accumulation_type(&self) -> NumericType {
        match self.element {
            NumericType::F16 | NumericType::BF16 => NumericType::F32,
            NumericType::C64 => NumericType::C128,
            other => other,
        }
    }

    /// Softmax preserves shape; low-precision accumulation is promoted to F32.
    pub fn softmax_output(&self, axis: usize) -> Result<Self, ShapeError> {
        if axis >= self.rank() {
            return Err(ShapeError::AxisOutOfBounds);
        }
        Ok(Self {
            shape: self.shape.clone(),
            element: self.accumulation_type(),
            target: self.target,
            layout: self.layout,
            constraints: self.constraints.clone(),
        })
    }
}

fn broadcast_dim(a: Option<u64>, b: Option<u64>) -> Result<(Option<u64>, bool), ShapeError> {
    match (a, b) {
        (Some(1), value) | (value, Some(1)) => Ok((value, false)),
        (Some(x), Some(y)) if x == y => Ok((Some(x), false)),
        (None, None) | (None, Some(_)) | (Some(_), None) => Ok((None, true)),
        (Some(x), Some(y)) => Err(ShapeError::BroadcastMismatch { left: x, right: y }),
    }
}

fn conv_output(
    input: Option<u64>,
    kernel: Option<u64>,
    stride: u64,
    padding: u64,
    dilation: u64,
) -> Result<Option<u64>, ShapeError> {
    let (Some(input), Some(kernel)) = (input, kernel) else {
        return Ok(None);
    };
    if kernel == 0 {
        return Err(ShapeError::InvalidConvolutionParameter);
    }
    let effective = dilation
        .checked_mul(kernel.saturating_sub(1))
        .and_then(|v| v.checked_add(1))
        .ok_or(ShapeError::DimensionOverflow)?;
    let padded = input
        .checked_add(
            padding
                .checked_mul(2)
                .ok_or(ShapeError::DimensionOverflow)?,
        )
        .ok_or(ShapeError::DimensionOverflow)?;
    if padded < effective {
        return Err(ShapeError::ConvolutionKernelTooLarge);
    }
    Ok(Some((padded - effective) / stride + 1))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShapeError {
    BroadcastMismatch { left: u64, right: u64 },
    MatmulRank,
    MatmulInnerDimension { left: u64, right: u64 },
    ConvRank,
    ConvolutionChannels,
    ConvolutionKernelTooLarge,
    InvalidConvolutionParameter,
    AxisOutOfBounds,
    TargetMismatch,
    UnsafeNumericPromotion,
    DimensionOverflow,
    ReshapeElementCount { old: u64, new: u64 },
    InvalidPermutation,
    EmptyConcatenation,
    ConcatenationRank,
    ConcatenationDimension,
}
impl fmt::Display for ShapeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for ShapeError {}

/// Forward-mode scalar automatic differentiation using dual numbers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dual64 {
    pub value: f64,
    pub tangent: f64,
}
impl Dual64 {
    pub const fn variable(value: f64) -> Self {
        Self {
            value,
            tangent: 1.0,
        }
    }
    pub const fn constant(value: f64) -> Self {
        Self {
            value,
            tangent: 0.0,
        }
    }
    pub fn exp(self) -> Self {
        let value = self.value.exp();
        Self {
            value,
            tangent: value * self.tangent,
        }
    }
    pub fn ln(self) -> Self {
        Self {
            value: self.value.ln(),
            tangent: self.tangent / self.value,
        }
    }
    pub fn sin(self) -> Self {
        Self {
            value: self.value.sin(),
            tangent: self.value.cos() * self.tangent,
        }
    }
    pub fn cos(self) -> Self {
        Self {
            value: self.value.cos(),
            tangent: -self.value.sin() * self.tangent,
        }
    }
    pub fn sqrt(self) -> Self {
        let value = self.value.sqrt();
        Self {
            value,
            tangent: self.tangent / (2.0 * value),
        }
    }
    pub fn tan(self) -> Self {
        let value = self.value.tan();
        let cosine = self.value.cos();
        Self {
            value,
            tangent: self.tangent / (cosine * cosine),
        }
    }
    pub fn powf(self, exponent: f64) -> Self {
        let value = self.value.powf(exponent);
        Self {
            value,
            tangent: exponent * self.value.powf(exponent - 1.0) * self.tangent,
        }
    }
}
impl std::ops::Add for Dual64 {
    type Output = Self;
    fn add(self, r: Self) -> Self {
        Self {
            value: self.value + r.value,
            tangent: self.tangent + r.tangent,
        }
    }
}
impl std::ops::Sub for Dual64 {
    type Output = Self;
    fn sub(self, r: Self) -> Self {
        Self {
            value: self.value - r.value,
            tangent: self.tangent - r.tangent,
        }
    }
}
impl std::ops::Mul for Dual64 {
    type Output = Self;
    fn mul(self, r: Self) -> Self {
        Self {
            value: self.value * r.value,
            tangent: self.tangent * r.value + self.value * r.tangent,
        }
    }
}
impl std::ops::Div for Dual64 {
    type Output = Self;
    fn div(self, r: Self) -> Self {
        Self {
            value: self.value / r.value,
            tangent: (self.tangent * r.value - self.value * r.tangent) / (r.value * r.value),
        }
    }
}

/// Complex scalar with IEEE-754 f64 components.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Complex64 {
    pub re: f64,
    pub im: f64,
}
impl Complex64 {
    pub const fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }
    pub const fn conjugate(self) -> Self {
        Self {
            re: self.re,
            im: -self.im,
        }
    }
    pub fn norm_sqr(self) -> f64 {
        self.re * self.re + self.im * self.im
    }
    pub fn abs(self) -> f64 {
        self.norm_sqr().sqrt()
    }
}
impl std::ops::Add for Complex64 {
    type Output = Self;
    fn add(self, r: Self) -> Self {
        Self::new(self.re + r.re, self.im + r.im)
    }
}
impl std::ops::Sub for Complex64 {
    type Output = Self;
    fn sub(self, r: Self) -> Self {
        Self::new(self.re - r.re, self.im - r.im)
    }
}
impl std::ops::Div for Complex64 {
    type Output = Self;
    fn div(self, r: Self) -> Self {
        let d = r.norm_sqr();
        Self::new(
            (self.re * r.re + self.im * r.im) / d,
            (self.im * r.re - self.re * r.im) / d,
        )
    }
}
impl std::ops::Mul for Complex64 {
    type Output = Self;
    fn mul(self, r: Self) -> Self {
        Self::new(
            self.re * r.re - self.im * r.im,
            self.re * r.im + self.im * r.re,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Complex64, ComputeTarget, Dual64, MemoryLayout, NumericType, ShapeConstraint, ShapeError,
        TensorType,
    };

    #[test]
    fn broadcasting_obeys_trailing_axis_rules() {
        let a = TensorType::new(vec![Some(2), Some(1), Some(4)], NumericType::F32);
        let b = TensorType::new(vec![Some(3), Some(4)], NumericType::F16);
        let out = a.broadcast(&b).unwrap();
        assert_eq!(out.shape, vec![Some(2), Some(3), Some(4)]);
        assert_eq!(out.element, NumericType::F32);
        assert_eq!(out.layout, MemoryLayout::RowMajor);
    }
    #[test]
    fn incompatible_broadcast_is_rejected() {
        let a = TensorType::new(vec![Some(2), Some(3)], NumericType::F32);
        let b = TensorType::new(vec![Some(4), Some(3)], NumericType::F32);
        assert!(matches!(
            a.broadcast(&b),
            Err(ShapeError::BroadcastMismatch { .. })
        ));
    }
    #[test]
    fn batched_matmul_infers_shape_and_checks_inner_dimension() {
        let a = TensorType::new(vec![Some(8), Some(16), Some(32)], NumericType::F16);
        let b = TensorType::new(vec![Some(1), Some(32), Some(64)], NumericType::F16);
        assert_eq!(
            a.matmul(&b).unwrap().shape,
            vec![Some(8), Some(16), Some(64)]
        );
        let wrong = TensorType::new(vec![Some(3), Some(12)], NumericType::F32);
        assert!(matches!(
            a.matmul(&wrong),
            Err(ShapeError::MatmulInnerDimension { .. })
        ));
    }
    #[test]
    fn convolution_shape_checks_channels_and_parameters() {
        let input = TensorType::new(vec![Some(4), Some(8), Some(32), Some(32)], NumericType::F32);
        let weight = TensorType::new(vec![Some(16), Some(8), Some(3), Some(3)], NumericType::F32);
        let output = input
            .conv2d_nchw(&weight, [1, 1], [1, 1], [1, 1], 1)
            .unwrap();
        assert_eq!(output.shape, vec![Some(4), Some(16), Some(32), Some(32)]);
        assert!(
            input
                .conv2d_nchw(&weight, [0, 1], [1, 1], [1, 1], 1)
                .is_err()
        );
    }
    #[test]
    fn reductions_and_dynamic_dimensions_are_preserved() {
        let tensor = TensorType::new(vec![Some(2), None, Some(4)], NumericType::F64)
            .with_target(ComputeTarget::Cuda);
        assert_eq!(tensor.numel(), None);
        assert_eq!(
            tensor.reduce_sum(&[1], true).unwrap().shape,
            vec![Some(2), Some(1), Some(4)]
        );
        assert_eq!(
            tensor.reduce_sum(&[3], false),
            Err(ShapeError::AxisOutOfBounds)
        );
    }
    #[test]
    fn dual_numbers_compute_derivatives() {
        let x = Dual64::variable(2.0);
        let y = x * x + Dual64::constant(3.0) * x;
        assert!((y.value - 10.0).abs() < 1e-12);
        assert!((y.tangent - 7.0).abs() < 1e-12);
        assert!((x.sin().tangent - 2.0_f64.cos()).abs() < 1e-12);
    }
    #[test]
    fn complex_arithmetic_has_expected_algebra() {
        let z = Complex64::new(1.0, 2.0);
        let w = Complex64::new(3.0, -1.0);
        assert_eq!(z + w, Complex64::new(4.0, 1.0));
        assert_eq!(z * w, Complex64::new(5.0, 5.0));
        assert_eq!(z.conjugate(), Complex64::new(1.0, -2.0));
    }

    #[test]
    fn reshape_transpose_and_concatenation_validate_shapes() {
        let tensor = TensorType::new(vec![Some(2), Some(3), Some(4)], NumericType::F32);
        assert_eq!(
            tensor.reshape(vec![Some(6), Some(4)]).unwrap().shape,
            vec![Some(6), Some(4)]
        );
        assert!(matches!(
            tensor.reshape(vec![Some(5), Some(4)]),
            Err(ShapeError::ReshapeElementCount { .. })
        ));
        assert_eq!(
            tensor.transpose(&[2, 0, 1]).unwrap().shape,
            vec![Some(4), Some(2), Some(3)]
        );
        assert!(tensor.transpose(&[0, 0, 2]).is_err());
        let a = TensorType::new(vec![Some(2), Some(3)], NumericType::F32);
        let b = TensorType::new(vec![Some(2), Some(5)], NumericType::F16);
        assert_eq!(
            TensorType::concatenate(&[a, b], 1).unwrap().shape,
            vec![Some(2), Some(8)]
        );
    }

    #[test]
    fn low_precision_reductions_accumulate_in_wider_types() {
        let half = TensorType::new(vec![Some(128), Some(64)], NumericType::F16);
        assert_eq!(half.accumulation_type(), NumericType::F32);
        assert_eq!(half.softmax_output(1).unwrap().element, NumericType::F32);
        assert_eq!(half.reduce_sum(&[1], false).unwrap().shape, vec![Some(128)]);
        assert_eq!(half.softmax_output(2), Err(ShapeError::AxisOutOfBounds));
    }

    #[test]
    fn unsafe_integer_promotion_requires_explicit_cast() {
        assert_eq!(
            NumericType::I64.promote(NumericType::U64),
            Err(ShapeError::UnsafeNumericPromotion)
        );
        assert_eq!(
            NumericType::I32.promote(NumericType::U64),
            Err(ShapeError::UnsafeNumericPromotion)
        );
        assert_eq!(
            NumericType::C64.promote(NumericType::I64),
            Ok(NumericType::C128)
        );
    }

    #[test]
    fn convolution_rejects_output_channels_not_divisible_by_groups() {
        let input = TensorType::new(vec![Some(1), Some(4), Some(16), Some(16)], NumericType::F32);
        let weight = TensorType::new(vec![Some(5), Some(2), Some(3), Some(3)], NumericType::F32);
        assert_eq!(
            input.conv2d_nchw(&weight, [1, 1], [0, 0], [1, 1], 2),
            Err(ShapeError::ConvolutionChannels)
        );
    }

    #[test]
    fn dynamic_shapes_emit_runtime_constraints_instead_of_claiming_proofs() {
        let dynamic = TensorType::new(vec![None, Some(3)], NumericType::F32);
        let fixed = TensorType::new(vec![Some(4), Some(3)], NumericType::F32);
        let broadcast = dynamic.broadcast(&fixed).unwrap();
        assert_eq!(broadcast.shape, vec![None, Some(3)]);
        assert!(
            broadcast
                .constraints
                .contains(&ShapeConstraint::Broadcastable { axis: 0 })
        );

        let left = TensorType::new(vec![Some(2), None], NumericType::F32);
        let right = TensorType::new(vec![None, Some(8)], NumericType::F32);
        assert!(
            left.matmul(&right)
                .unwrap()
                .constraints
                .contains(&ShapeConstraint::MatmulInnerDimensions)
        );
        assert!(
            dynamic
                .reshape(vec![Some(3), None])
                .unwrap()
                .constraints
                .contains(&ShapeConstraint::ReshapeElementCount)
        );
    }
}
