//! Streaming descriptive statistics and elementary probability distributions.

use std::f64::consts::TAU;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatisticsError {
    NonFiniteSample,
    CountOverflow,
    InvalidProbability,
    InvalidParameter,
    DimensionMismatch,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OnlineStats {
    count: u64,
    mean: f64,
    m2: f64,
    min: f64,
    max: f64,
}

impl Default for OnlineStats {
    fn default() -> Self {
        Self::new()
    }
}

impl OnlineStats {
    pub const fn new() -> Self {
        Self {
            count: 0,
            mean: 0.0,
            m2: 0.0,
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
        }
    }

    pub fn count(&self) -> u64 {
        self.count
    }
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
    pub fn mean(&self) -> Option<f64> {
        (self.count > 0).then_some(self.mean)
    }
    pub fn min(&self) -> Option<f64> {
        (self.count > 0).then_some(self.min)
    }
    pub fn max(&self) -> Option<f64> {
        (self.count > 0).then_some(self.max)
    }

    pub fn push(&mut self, value: f64) -> Result<(), StatisticsError> {
        if !value.is_finite() {
            return Err(StatisticsError::NonFiniteSample);
        }
        let count = self
            .count
            .checked_add(1)
            .ok_or(StatisticsError::CountOverflow)?;
        let delta = value - self.mean;
        let mean = self.mean + delta / count as f64;
        let m2 = self.m2 + delta * (value - mean);
        if !mean.is_finite() || !m2.is_finite() {
            return Err(StatisticsError::NonFiniteSample);
        }
        self.count = count;
        self.mean = mean;
        self.m2 = m2;
        self.min = self.min.min(value);
        self.max = self.max.max(value);
        Ok(())
    }

    pub fn merge(&mut self, other: &Self) -> Result<(), StatisticsError> {
        if other.is_empty() {
            return Ok(());
        }
        if self.is_empty() {
            *self = *other;
            return Ok(());
        }
        let count = self
            .count
            .checked_add(other.count)
            .ok_or(StatisticsError::CountOverflow)?;
        let delta = other.mean - self.mean;
        let right_weight = other.count as f64 / count as f64;
        let cross_weight = self.count as f64 * right_weight;
        let mean = self.mean + delta * right_weight;
        let m2 = self.m2 + other.m2 + delta * delta * cross_weight;
        if !mean.is_finite() || !m2.is_finite() {
            return Err(StatisticsError::NonFiniteSample);
        }
        self.count = count;
        self.mean = mean;
        self.m2 = m2;
        self.min = self.min.min(other.min);
        self.max = self.max.max(other.max);
        Ok(())
    }

    pub fn population_variance(&self) -> Option<f64> {
        (self.count > 0).then(|| (self.m2 / self.count as f64).max(0.0))
    }

    pub fn sample_variance(&self) -> Option<f64> {
        (self.count > 1).then(|| (self.m2 / (self.count - 1) as f64).max(0.0))
    }

    pub fn population_std_dev(&self) -> Option<f64> {
        self.population_variance().map(f64::sqrt)
    }
    pub fn sample_std_dev(&self) -> Option<f64> {
        self.sample_variance().map(f64::sqrt)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OnlineCovariance {
    count: u64,
    mean_x: f64,
    mean_y: f64,
    co_moment: f64,
    m2_x: f64,
    m2_y: f64,
}

impl Default for OnlineCovariance {
    fn default() -> Self {
        Self::new()
    }
}

impl OnlineCovariance {
    pub const fn new() -> Self {
        Self {
            count: 0,
            mean_x: 0.0,
            mean_y: 0.0,
            co_moment: 0.0,
            m2_x: 0.0,
            m2_y: 0.0,
        }
    }

    pub fn count(&self) -> u64 {
        self.count
    }

    pub fn push(&mut self, x: f64, y: f64) -> Result<(), StatisticsError> {
        if !x.is_finite() || !y.is_finite() {
            return Err(StatisticsError::NonFiniteSample);
        }
        let count = self
            .count
            .checked_add(1)
            .ok_or(StatisticsError::CountOverflow)?;
        let dx = x - self.mean_x;
        let dy = y - self.mean_y;
        let mean_x = self.mean_x + dx / count as f64;
        let mean_y = self.mean_y + dy / count as f64;
        let m2_x = self.m2_x + dx * (x - mean_x);
        let m2_y = self.m2_y + dy * (y - mean_y);
        let co_moment = self.co_moment + dx * (y - mean_y);
        if [mean_x, mean_y, m2_x, m2_y, co_moment]
            .iter()
            .any(|v| !v.is_finite())
        {
            return Err(StatisticsError::NonFiniteSample);
        }
        self.count = count;
        self.mean_x = mean_x;
        self.mean_y = mean_y;
        self.m2_x = m2_x;
        self.m2_y = m2_y;
        self.co_moment = co_moment;
        Ok(())
    }

    pub fn merge(&mut self, other: &Self) -> Result<(), StatisticsError> {
        if other.count == 0 {
            return Ok(());
        }
        if self.count == 0 {
            *self = *other;
            return Ok(());
        }
        let count = self
            .count
            .checked_add(other.count)
            .ok_or(StatisticsError::CountOverflow)?;
        let dx = other.mean_x - self.mean_x;
        let dy = other.mean_y - self.mean_y;
        let weight = self.count as f64 * (other.count as f64 / count as f64);
        let mean_x = self.mean_x + dx * (other.count as f64 / count as f64);
        let mean_y = self.mean_y + dy * (other.count as f64 / count as f64);
        let m2_x = self.m2_x + other.m2_x + dx * dx * weight;
        let m2_y = self.m2_y + other.m2_y + dy * dy * weight;
        let co_moment = self.co_moment + other.co_moment + dx * dy * weight;
        if [mean_x, mean_y, m2_x, m2_y, co_moment]
            .iter()
            .any(|v| !v.is_finite())
        {
            return Err(StatisticsError::NonFiniteSample);
        }
        self.count = count;
        self.mean_x = mean_x;
        self.mean_y = mean_y;
        self.m2_x = m2_x;
        self.m2_y = m2_y;
        self.co_moment = co_moment;
        Ok(())
    }

    pub fn population_covariance(&self) -> Option<f64> {
        (self.count > 0).then_some(self.co_moment / self.count as f64)
    }

    pub fn sample_covariance(&self) -> Option<f64> {
        (self.count > 1).then(|| self.co_moment / (self.count - 1) as f64)
    }

    pub fn correlation(&self) -> Option<f64> {
        if self.count < 2 || self.m2_x <= 0.0 || self.m2_y <= 0.0 {
            return None;
        }
        let value = self.co_moment / (self.m2_x * self.m2_y).sqrt();
        value.is_finite().then_some(value.clamp(-1.0, 1.0))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bernoulli {
    probability: f64,
}

impl Bernoulli {
    pub fn new(probability: f64) -> Result<Self, StatisticsError> {
        if probability.is_finite() && (0.0..=1.0).contains(&probability) {
            Ok(Self { probability })
        } else {
            Err(StatisticsError::InvalidProbability)
        }
    }

    pub fn probability(&self) -> f64 {
        self.probability
    }
    pub fn mean(&self) -> f64 {
        self.probability
    }
    pub fn variance(&self) -> f64 {
        self.probability * (1.0 - self.probability)
    }
    pub fn pmf(&self, success: bool) -> f64 {
        if success {
            self.probability
        } else {
            1.0 - self.probability
        }
    }
    /// Shannon entropy in nats.
    pub fn entropy(&self) -> f64 {
        let p = self.probability;
        let q = 1.0 - p;
        let left = if p == 0.0 { 0.0 } else { -p * p.ln() };
        let right = if q == 0.0 { 0.0 } else { -q * q.ln() };
        left + right
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NormalDistribution {
    mean: f64,
    standard_deviation: f64,
}

impl NormalDistribution {
    pub fn new(mean: f64, standard_deviation: f64) -> Result<Self, StatisticsError> {
        if !mean.is_finite() || !standard_deviation.is_finite() || standard_deviation <= 0.0 {
            return Err(StatisticsError::InvalidParameter);
        }
        Ok(Self {
            mean,
            standard_deviation,
        })
    }

    pub fn mean(&self) -> f64 {
        self.mean
    }
    pub fn variance(&self) -> f64 {
        self.standard_deviation * self.standard_deviation
    }
    pub fn pdf(&self, value: f64) -> Result<f64, StatisticsError> {
        if !value.is_finite() {
            return Err(StatisticsError::NonFiniteSample);
        }
        let z = (value - self.mean) / self.standard_deviation;
        Ok((-0.5 * z * z).exp() / (self.standard_deviation * TAU.sqrt()))
    }

    /// Approximate CDF using a polynomial approximation to the normal tail.
    pub fn cdf(&self, value: f64) -> Result<f64, StatisticsError> {
        if !value.is_finite() {
            return Err(StatisticsError::NonFiniteSample);
        }
        let z = (value - self.mean) / self.standard_deviation;
        let x = z.abs() / 2.0_f64.sqrt();
        let t = 1.0 / (1.0 + 0.327_591_1 * x);
        let erf = 1.0
            - (((((1.061_405_429 * t - 1.453_152_027) * t) + 1.421_413_741) * t - 0.284_496_736)
                * t
                + 0.254_829_592)
                * t
                * (-x * x).exp();
        let positive_cdf = 0.5 * (1.0 + erf);
        Ok(if z < 0.0 {
            1.0 - positive_cdf
        } else {
            positive_cdf
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Bernoulli, NormalDistribution, OnlineCovariance, OnlineStats, StatisticsError};

    #[test]
    fn welford_tracks_population_and_sample_statistics() {
        let mut stats = OnlineStats::new();
        for value in [1.0, 2.0, 3.0, 4.0] {
            stats.push(value).unwrap();
        }
        assert_eq!(stats.count(), 4);
        assert_eq!(stats.mean(), Some(2.5));
        assert_eq!(stats.population_variance(), Some(1.25));
        assert!((stats.sample_variance().unwrap() - 5.0 / 3.0).abs() < 1e-12);
        assert_eq!(stats.min(), Some(1.0));
        assert_eq!(stats.max(), Some(4.0));
    }

    #[test]
    fn chan_merge_matches_single_pass_accumulation() {
        let mut left = OnlineStats::new();
        let mut right = OnlineStats::new();
        let mut all = OnlineStats::new();
        for value in [1.0, 2.0] {
            left.push(value).unwrap();
            all.push(value).unwrap();
        }
        for value in [3.0, 4.0] {
            right.push(value).unwrap();
            all.push(value).unwrap();
        }
        left.merge(&right).unwrap();
        assert!((left.mean().unwrap() - all.mean().unwrap()).abs() < 1e-12);
        assert!((left.sample_variance().unwrap() - all.sample_variance().unwrap()).abs() < 1e-12);
    }

    #[test]
    fn covariance_and_correlation_are_streaming_and_mergeable() {
        let mut covariance = OnlineCovariance::new();
        for (x, y) in [(1.0, 2.0), (2.0, 4.0), (3.0, 6.0)] {
            covariance.push(x, y).unwrap();
        }
        assert!((covariance.sample_covariance().unwrap() - 2.0).abs() < 1e-12);
        assert!((covariance.correlation().unwrap() - 1.0).abs() < 1e-12);
        let mut left = OnlineCovariance::new();
        let mut right = OnlineCovariance::new();
        left.push(1.0, 2.0).unwrap();
        right.push(3.0, 6.0).unwrap();
        left.merge(&right).unwrap();
        assert!((left.correlation().unwrap() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn probability_distributions_validate_parameters_and_evaluate() {
        let bernoulli = Bernoulli::new(0.25).unwrap();
        assert_eq!(bernoulli.pmf(true), 0.25);
        assert!((bernoulli.variance() - 0.1875).abs() < 1e-12);
        assert!(Bernoulli::new(1.1).is_err());
        let normal = NormalDistribution::new(0.0, 1.0).unwrap();
        assert!(
            (normal.pdf(0.0).unwrap() - 1.0 / (2.0 * std::f64::consts::PI).sqrt()).abs() < 1e-12
        );
        assert!((normal.cdf(0.0).unwrap() - 0.5).abs() < 1e-7);
        assert!((normal.cdf(1.0).unwrap() - 0.841_344_7).abs() < 2e-7);
    }

    #[test]
    fn non_finite_samples_are_rejected_without_mutating_state() {
        let mut stats = OnlineStats::new();
        stats.push(2.0).unwrap();
        assert_eq!(
            stats.push(f64::INFINITY),
            Err(StatisticsError::NonFiniteSample)
        );
        assert_eq!(stats.count(), 1);
        assert_eq!(stats.mean(), Some(2.0));
    }
}
