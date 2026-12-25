//! Numerically checked loss functions and first-order optimizers.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptimizationError {
    EmptyInput,
    DimensionMismatch,
    InvalidTarget,
    InvalidHyperparameter,
    NonFiniteValue,
    StepOverflow,
}

fn validate_vector(values: &[f64]) -> Result<(), OptimizationError> {
    if values.is_empty() {
        return Err(OptimizationError::EmptyInput);
    }
    if values.iter().any(|value| !value.is_finite()) {
        return Err(OptimizationError::NonFiniteValue);
    }
    Ok(())
}

fn sigmoid(value: f64) -> f64 {
    if value >= 0.0 {
        1.0 / (1.0 + (-value).exp())
    } else {
        let exp = value.exp();
        exp / (1.0 + exp)
    }
}

pub fn mean_squared_error(
    predictions: &[f64],
    targets: &[f64],
) -> Result<(f64, Vec<f64>), OptimizationError> {
    validate_vector(predictions)?;
    validate_vector(targets)?;
    if predictions.len() != targets.len() {
        return Err(OptimizationError::DimensionMismatch);
    }
    let scale = 1.0 / predictions.len() as f64;
    let mut loss = 0.0;
    let mut gradient = Vec::with_capacity(predictions.len());
    for (prediction, target) in predictions.iter().zip(targets) {
        let difference = prediction - target;
        loss += difference * difference * scale;
        gradient.push(2.0 * difference * scale);
    }
    if !loss.is_finite() || gradient.iter().any(|value| !value.is_finite()) {
        return Err(OptimizationError::NonFiniteValue);
    }
    Ok((loss, gradient))
}

/// Stable binary cross-entropy computed directly from logits.
pub fn binary_cross_entropy_with_logits(
    logits: &[f64],
    targets: &[f64],
) -> Result<(f64, Vec<f64>), OptimizationError> {
    validate_vector(logits)?;
    validate_vector(targets)?;
    if logits.len() != targets.len() {
        return Err(OptimizationError::DimensionMismatch);
    }
    if targets.iter().any(|target| !(0.0..=1.0).contains(target)) {
        return Err(OptimizationError::InvalidTarget);
    }
    let scale = 1.0 / logits.len() as f64;
    let mut loss = 0.0;
    let mut gradient = Vec::with_capacity(logits.len());
    for (logit, target) in logits.iter().zip(targets) {
        loss += (logit.max(0.0) - logit * target + (-logit.abs()).exp().ln_1p()) * scale;
        gradient.push((sigmoid(*logit) - target) * scale);
    }
    if !loss.is_finite() || gradient.iter().any(|value| !value.is_finite()) {
        return Err(OptimizationError::NonFiniteValue);
    }
    Ok((loss, gradient))
}

pub fn softmax(logits: &[f64]) -> Result<Vec<f64>, OptimizationError> {
    validate_vector(logits)?;
    let maximum = logits.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mut probabilities = logits
        .iter()
        .map(|value| (value - maximum).exp())
        .collect::<Vec<_>>();
    let sum = probabilities.iter().sum::<f64>();
    if !sum.is_finite() || sum <= 0.0 {
        return Err(OptimizationError::NonFiniteValue);
    }
    for probability in &mut probabilities {
        *probability /= sum;
    }
    Ok(probabilities)
}

/// Categorical cross-entropy from logits; returns loss and d(loss)/d(logits).
pub fn categorical_cross_entropy_with_logits(
    logits: &[f64],
    target_index: usize,
) -> Result<(f64, Vec<f64>), OptimizationError> {
    validate_vector(logits)?;
    if target_index >= logits.len() {
        return Err(OptimizationError::InvalidTarget);
    }
    let maximum = logits.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let sum_exp = logits
        .iter()
        .map(|value| (value - maximum).exp())
        .sum::<f64>();
    let log_sum_exp = maximum + sum_exp.ln();
    let loss = log_sum_exp - logits[target_index];
    let mut gradient = softmax(logits)?;
    gradient[target_index] -= 1.0;
    if !loss.is_finite() {
        return Err(OptimizationError::NonFiniteValue);
    }
    Ok((loss, gradient))
}

/// Clips a gradient vector by its global L2 norm and returns the original norm.
pub fn clip_by_global_norm(
    gradients: &mut [f64],
    maximum_norm: f64,
) -> Result<f64, OptimizationError> {
    validate_vector(gradients)?;
    if !maximum_norm.is_finite() || maximum_norm <= 0.0 {
        return Err(OptimizationError::InvalidHyperparameter);
    }
    let norm = gradients
        .iter()
        .fold(0.0_f64, |acc, value| acc.hypot(*value));
    if !norm.is_finite() {
        return Err(OptimizationError::NonFiniteValue);
    }
    if norm > maximum_norm {
        let scale = maximum_norm / norm;
        for gradient in gradients {
            *gradient *= scale;
        }
    }
    Ok(norm)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sgd {
    learning_rate: f64,
    momentum: f64,
    velocity: Vec<f64>,
}

impl Sgd {
    pub fn new(learning_rate: f64, momentum: f64) -> Result<Self, OptimizationError> {
        if !learning_rate.is_finite()
            || learning_rate <= 0.0
            || !momentum.is_finite()
            || !(0.0..1.0).contains(&momentum)
        {
            return Err(OptimizationError::InvalidHyperparameter);
        }
        Ok(Self {
            learning_rate,
            momentum,
            velocity: Vec::new(),
        })
    }

    pub fn step(
        &mut self,
        parameters: &mut [f64],
        gradients: &[f64],
    ) -> Result<(), OptimizationError> {
        validate_vector(parameters)?;
        validate_vector(gradients)?;
        if parameters.len() != gradients.len() {
            return Err(OptimizationError::DimensionMismatch);
        }
        if !self.velocity.is_empty() && self.velocity.len() != parameters.len() {
            return Err(OptimizationError::DimensionMismatch);
        }
        let previous = if self.velocity.is_empty() {
            vec![0.0; parameters.len()]
        } else {
            self.velocity.clone()
        };
        let velocity = previous
            .iter()
            .zip(gradients)
            .map(|(old, gradient)| self.momentum * old + gradient)
            .collect::<Vec<_>>();
        let updated = parameters
            .iter()
            .zip(&velocity)
            .map(|(parameter, velocity)| parameter - self.learning_rate * velocity)
            .collect::<Vec<_>>();
        if velocity
            .iter()
            .chain(&updated)
            .any(|value| !value.is_finite())
        {
            return Err(OptimizationError::NonFiniteValue);
        }
        parameters.copy_from_slice(&updated);
        self.velocity = velocity;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Adam {
    learning_rate: f64,
    beta1: f64,
    beta2: f64,
    epsilon: f64,
    step: u64,
    first_moment: Vec<f64>,
    second_moment: Vec<f64>,
}

impl Adam {
    pub fn new(
        learning_rate: f64,
        beta1: f64,
        beta2: f64,
        epsilon: f64,
    ) -> Result<Self, OptimizationError> {
        if !learning_rate.is_finite()
            || learning_rate <= 0.0
            || !beta1.is_finite()
            || !(0.0..1.0).contains(&beta1)
            || !beta2.is_finite()
            || !(0.0..1.0).contains(&beta2)
            || !epsilon.is_finite()
            || epsilon <= 0.0
        {
            return Err(OptimizationError::InvalidHyperparameter);
        }
        Ok(Self {
            learning_rate,
            beta1,
            beta2,
            epsilon,
            step: 0,
            first_moment: Vec::new(),
            second_moment: Vec::new(),
        })
    }

    pub fn step_count(&self) -> u64 {
        self.step
    }

    pub fn step(
        &mut self,
        parameters: &mut [f64],
        gradients: &[f64],
    ) -> Result<(), OptimizationError> {
        validate_vector(parameters)?;
        validate_vector(gradients)?;
        if parameters.len() != gradients.len() {
            return Err(OptimizationError::DimensionMismatch);
        }
        if (!self.first_moment.is_empty() && self.first_moment.len() != parameters.len())
            || (!self.second_moment.is_empty() && self.second_moment.len() != parameters.len())
        {
            return Err(OptimizationError::DimensionMismatch);
        }
        let step = self
            .step
            .checked_add(1)
            .ok_or(OptimizationError::StepOverflow)?;
        let first = if self.first_moment.is_empty() {
            vec![0.0; parameters.len()]
        } else {
            self.first_moment.clone()
        };
        let second = if self.second_moment.is_empty() {
            vec![0.0; parameters.len()]
        } else {
            self.second_moment.clone()
        };
        let correction1 = 1.0 - self.beta1.powf(step as f64);
        let correction2 = 1.0 - self.beta2.powf(step as f64);
        let mut next_first = Vec::with_capacity(parameters.len());
        let mut next_second = Vec::with_capacity(parameters.len());
        let mut updated = Vec::with_capacity(parameters.len());
        for ((parameter, gradient), (old_first, old_second)) in parameters
            .iter()
            .zip(gradients)
            .zip(first.iter().zip(&second))
        {
            let moment1 = self.beta1 * old_first + (1.0 - self.beta1) * gradient;
            let moment2 = self.beta2 * old_second + (1.0 - self.beta2) * gradient * gradient;
            let estimate1 = moment1 / correction1;
            let estimate2 = moment2 / correction2;
            let value =
                parameter - self.learning_rate * estimate1 / (estimate2.sqrt() + self.epsilon);
            next_first.push(moment1);
            next_second.push(moment2);
            updated.push(value);
        }
        if next_first
            .iter()
            .chain(&next_second)
            .chain(&updated)
            .any(|value| !value.is_finite())
        {
            return Err(OptimizationError::NonFiniteValue);
        }
        parameters.copy_from_slice(&updated);
        self.first_moment = next_first;
        self.second_moment = next_second;
        self.step = step;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Adam, OptimizationError, Sgd, binary_cross_entropy_with_logits,
        categorical_cross_entropy_with_logits, clip_by_global_norm, mean_squared_error, softmax,
    };

    #[test]
    fn mse_returns_mean_loss_and_analytic_gradient() {
        let (loss, gradient) = mean_squared_error(&[2.0, 4.0], &[1.0, 2.0]).unwrap();
        assert_eq!(loss, 2.5);
        assert_eq!(gradient, vec![1.0, 2.0]);
    }

    #[test]
    fn binary_cross_entropy_is_stable_for_extreme_logits() {
        let (loss, gradient) =
            binary_cross_entropy_with_logits(&[1000.0, -1000.0], &[1.0, 0.0]).unwrap();
        assert!(loss < 1e-12);
        assert!(gradient.iter().all(|value| value.abs() < 1e-12));
    }

    #[test]
    fn softmax_and_categorical_loss_are_stable() {
        let probabilities = softmax(&[1000.0, 1001.0, 999.0]).unwrap();
        assert!((probabilities.iter().sum::<f64>() - 1.0).abs() < 1e-12);
        let (loss, gradient) =
            categorical_cross_entropy_with_logits(&[1000.0, 1001.0, 999.0], 1).unwrap();
        assert!(loss.is_finite() && loss >= 0.0);
        assert!((gradient.iter().sum::<f64>()).abs() < 1e-12);
    }

    #[test]
    fn gradient_clipping_limits_global_norm() {
        let mut gradient = vec![3.0, 4.0];
        assert_eq!(clip_by_global_norm(&mut gradient, 1.0).unwrap(), 5.0);
        assert!((gradient[0].hypot(gradient[1]) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn sgd_and_adam_reduce_a_quadratic_objective() {
        let mut sgd = Sgd::new(0.1, 0.0).unwrap();
        let mut sgd_parameter = [2.0];
        for _ in 0..10 {
            let gradient = [2.0 * sgd_parameter[0]];
            sgd.step(&mut sgd_parameter, &gradient).unwrap();
        }
        assert!(sgd_parameter[0].abs() < 0.3);

        let mut adam = Adam::new(0.1, 0.9, 0.999, 1e-8).unwrap();
        let mut adam_parameter = [2.0];
        for _ in 0..20 {
            let gradient = [2.0 * adam_parameter[0]];
            adam.step(&mut adam_parameter, &gradient).unwrap();
        }
        assert!(adam_parameter[0].abs() < 1.0);
        assert_eq!(adam.step_count(), 20);
    }

    #[test]
    fn invalid_inputs_do_not_partially_update_optimizer_state() {
        let mut adam = Adam::new(0.01, 0.9, 0.999, 1e-8).unwrap();
        let mut parameters = [1.0];
        assert_eq!(
            adam.step(&mut parameters, &[f64::NAN]),
            Err(OptimizationError::NonFiniteValue)
        );
        assert_eq!(adam.step_count(), 0);
        assert_eq!(parameters, [1.0]);
        assert!(Sgd::new(0.0, 0.9).is_err());
    }
}
