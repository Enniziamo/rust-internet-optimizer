use crate::net::dns::DnsResult;
use crate::net::latency::LatencyResult;
use crate::net::speed::SpeedResult;

#[derive(Debug, Clone, Default)]
pub struct HealthReport {
    pub score: u8,
    pub latency: Vec<LatencyResult>,
    pub dns: Vec<DnsResult>,
    pub speed: Option<SpeedResult>,
    pub mtu: Option<u16>,
    pub recommendations: Vec<String>,
    pub generated_at: String,
}

impl HealthReport {
    pub fn build(
        latency: Vec<LatencyResult>,
        dns: Vec<DnsResult>,
        speed: Option<SpeedResult>,
        mtu: Option<u16>,
    ) -> Self {
        let mut recommendations = Vec::new();

        let best_latency = latency
            .iter()
            .map(|l| l.min())
            .fold(f64::INFINITY, f64::min);
        let jitter = latency
            .iter()
            .map(|l| l.jitter())
            .fold(f64::INFINITY, f64::min);
        let loss = latency.iter().map(|l| l.loss()).fold(1.0, f64::min);

        let latency_score = score_range(best_latency, 20.0, 200.0);
        let jitter_score = score_range(jitter, 5.0, 50.0);
        let loss_score = score_range(loss, 0.0, 0.05);
        let down_score = speed
            .as_ref()
            .map(|s| score_range_reverse(s.download_mbps, 100.0, 5.0))
            .unwrap_or_else(|| 60.0);
        let up_score = speed
            .as_ref()
            .map(|s| score_range_reverse(s.upload_mbps, 20.0, 1.0))
            .unwrap_or_else(|| 60.0);

        let score = (latency_score * 0.30
            + jitter_score * 0.20
            + loss_score * 0.20
            + down_score * 0.20
            + up_score * 0.10)
            .round() as u8;

        if best_latency > 80.0 {
            recommendations
                .push("Latency is high. Try a closer server or a wired connection.".into());
        }
        if jitter > 15.0 {
            recommendations.push(
                "Jitter is elevated. Wi-Fi interference or bufferbloat may be the cause.".into(),
            );
        }
        if loss > 0.01 {
            recommendations
                .push("Some connections failed. Check cabling and network congestion.".into());
        }
        if let Some(s) = &speed {
            if s.download_mbps < 25.0 {
                recommendations.push(
                    "Download throughput is low. Test over Ethernet and retry off-peak.".into(),
                );
            }
            if s.upload_mbps < 5.0 {
                recommendations
                    .push("Upload throughput is low; video calls may be affected.".into());
            }
        }
        if let Some(fastest) = dns
            .iter()
            .filter(|d| d.failures == 0)
            .min_by(|a, b| a.avg().total_cmp(&b.avg()))
            .map(|d| d.resolver.clone())
        {
            recommendations.push(format!("Fastest DNS resolver in this test: {fastest}."));
        }
        if let Some(mtu) = mtu
            && mtu < 1500
        {
            recommendations.push(format!(
                "Path MTU is {mtu}; jumbo frames are not supported on this route."
            ));
        }
        if recommendations.is_empty() {
            recommendations.push("Connection looks healthy. No changes recommended.".into());
        }

        Self {
            score,
            latency,
            dns,
            speed,
            mtu,
            recommendations,
            generated_at: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        }
    }
}

fn score_range(value: f64, good: f64, bad: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    let t = ((value - good) / (bad - good)).clamp(0.0, 1.0);
    100.0 - t * 80.0
}

fn score_range_reverse(value: f64, good: f64, bad: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    if value >= good {
        return 100.0;
    }
    if value <= bad {
        return 20.0;
    }
    20.0 + (value - bad) / (good - bad) * 80.0
}

#[cfg(test)]
mod tests {
    use super::{HealthReport, score_range, score_range_reverse};
    use crate::net::latency::LatencyResult;

    #[test]
    fn score_helpers_are_bounded() {
        assert_eq!(score_range(10.0, 20.0, 200.0), 100.0);
        assert_eq!(score_range(200.0, 20.0, 200.0), 20.0);
        assert_eq!(score_range(f64::INFINITY, 20.0, 200.0), 0.0);
        assert_eq!(score_range_reverse(200.0, 100.0, 5.0), 100.0);
        assert_eq!(score_range_reverse(1.0, 100.0, 5.0), 20.0);
    }

    #[test]
    fn healthy_connection_scores_high() {
        let latency = vec![LatencyResult {
            target: "1.1.1.1:443".into(),
            samples_ms: vec![8.0, 9.0, 8.5],
            attempted: 3,
        }];
        let report = HealthReport::build(latency, Vec::new(), None, Some(1500));
        assert!((80..=100).contains(&report.score));
        assert!(!report.recommendations.is_empty());
    }
}
