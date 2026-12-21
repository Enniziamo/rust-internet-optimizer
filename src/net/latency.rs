use std::time::{Duration, Instant};

use tokio::net::TcpStream;
use tokio::time::timeout;

#[derive(Debug, Clone)]
pub struct LatencyResult {
    pub target: String,
    pub samples_ms: Vec<f64>,
    pub attempted: usize,
}

impl LatencyResult {
    pub fn min(&self) -> f64 {
        self.samples_ms
            .iter()
            .copied()
            .fold(f64::INFINITY, f64::min)
    }

    pub fn avg(&self) -> f64 {
        if self.samples_ms.is_empty() {
            f64::INFINITY
        } else {
            self.samples_ms.iter().sum::<f64>() / self.samples_ms.len() as f64
        }
    }

    pub fn p95(&self) -> f64 {
        if self.samples_ms.is_empty() {
            return f64::INFINITY;
        }
        let mut sorted = self.samples_ms.clone();
        sorted.sort_by(f64::total_cmp);
        let idx = ((sorted.len() as f64) * 0.95).ceil() as usize - 1;
        sorted[idx.min(sorted.len() - 1)]
    }

    /// Mean absolute difference between consecutive samples.
    pub fn jitter(&self) -> f64 {
        if self.samples_ms.len() < 2 {
            return 0.0;
        }
        self.samples_ms
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .sum::<f64>()
            / (self.samples_ms.len() - 1) as f64
    }

    pub fn loss(&self) -> f64 {
        if self.attempted == 0 {
            1.0
        } else {
            1.0 - self.samples_ms.len() as f64 / self.attempted as f64
        }
    }
}

/// Times full TCP handshakes to `target` (e.g. `1.1.1.1:443`).
/// No raw sockets or elevated privileges are required.
pub async fn measure(target: &str, count: usize, per_sample: Duration) -> LatencyResult {
    let mut samples_ms = Vec::with_capacity(count);
    for _ in 0..count {
        let started = Instant::now();
        if timeout(per_sample, TcpStream::connect(target))
            .await
            .ok()
            .and_then(Result::ok)
            .is_some()
        {
            samples_ms.push(started.elapsed().as_secs_f64() * 1000.0);
        }
    }
    LatencyResult {
        target: target.to_string(),
        samples_ms,
        attempted: count,
    }
}

/// A single sample for the live monitoring dashboard.
pub async fn sample(target: &str, per_sample: Duration) -> Option<f64> {
    let started = Instant::now();
    timeout(per_sample, TcpStream::connect(target))
        .await
        .ok()
        .and_then(Result::ok)
        .map(|_| started.elapsed().as_secs_f64() * 1000.0)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::LatencyResult;

    #[test]
    fn statistics_are_correct() {
        let result = LatencyResult {
            target: "1.1.1.1:443".into(),
            samples_ms: vec![10.0, 20.0, 30.0, 40.0],
            attempted: 5,
        };
        assert_eq!(result.min(), 10.0);
        assert_eq!(result.avg(), 25.0);
        assert_eq!(result.jitter(), 10.0);
        assert!((result.loss() - 0.2).abs() < f64::EPSILON);
        assert_eq!(result.p95(), 40.0);
    }

    #[tokio::test]
    async fn unreachable_target_times_out_instead_of_hanging() {
        let result = super::measure("192.0.2.1:443", 1, Duration::from_millis(100)).await;
        assert!(result.samples_ms.is_empty());
        assert_eq!(result.loss(), 1.0);
    }
}
