use std::time::Duration;

use gv_channels::ProtectionChannelProvider;
use gv_types::channel::RebatePolicy;

/// Weighted score for a channel across four dimensions.
#[derive(Debug, Clone)]
pub struct ChannelScore {
    pub name: &'static str,
    pub total: f64,
    pub latency_score: f64,
    pub reliability_score: f64,
    pub protection_score: f64,
    pub cost_score: f64,
}

/// Scores protection channels on a 0-100 scale across four weighted factors:
///
/// - Latency (30%): lower expected latency scores higher
/// - Reliability (25%): Active > Degraded > Offline
/// - Protection level (25%): scored by channel type
/// - Cost / rebate (20%): channels with rebates score higher
pub struct ChannelScorer {
    max_latency: Duration,
}

impl ChannelScorer {
    #[must_use]
    pub fn new(max_latency_ms: u64) -> Self {
        Self {
            max_latency: Duration::from_millis(max_latency_ms),
        }
    }

    /// Score a single channel provider.
    pub async fn score(&self, provider: &dyn ProtectionChannelProvider) -> ChannelScore {
        let latency_score = self.score_latency(provider);
        let reliability_score = self.score_reliability(provider).await;
        let protection_score = Self::score_protection(provider);
        let cost_score = Self::score_cost(provider);

        let total = latency_score * 0.30
            + reliability_score * 0.25
            + protection_score * 0.25
            + cost_score * 0.20;

        ChannelScore {
            name: provider.name(),
            total,
            latency_score,
            reliability_score,
            protection_score,
            cost_score,
        }
    }

    /// Score all providers and return them sorted best-first.
    pub async fn score_all(
        &self,
        providers: &[&dyn ProtectionChannelProvider],
    ) -> Vec<ChannelScore> {
        let mut scores = Vec::with_capacity(providers.len());
        for p in providers {
            scores.push(self.score(*p).await);
        }
        scores.sort_by(|a, b| b.total.partial_cmp(&a.total).unwrap_or(std::cmp::Ordering::Equal));
        scores
    }

    /// Latency: 100 if instant, 0 if at or above the configured maximum.
    #[allow(clippy::cast_precision_loss)]
    fn score_latency(&self, provider: &dyn ProtectionChannelProvider) -> f64 {
        let latency = provider.expected_latency();
        if latency >= self.max_latency {
            return 0.0;
        }
        let ratio = latency.as_millis() as f64 / self.max_latency.as_millis() as f64;
        (1.0 - ratio) * 100.0
    }

    /// Reliability: Active = 100, Degraded = 40, Offline = 0.
    async fn score_reliability(&self, provider: &dyn ProtectionChannelProvider) -> f64 {
        match provider.status().await {
            Ok(gv_types::channel::ChannelStatus::Active) => 100.0,
            Ok(gv_types::channel::ChannelStatus::Degraded) => 40.0,
            _ => 0.0,
        }
    }

    /// Protection level based on channel type.
    fn score_protection(provider: &dyn ProtectionChannelProvider) -> f64 {
        use gv_types::channel::ProtectionChannel;
        match provider.channel() {
            ProtectionChannel::UniswapX | ProtectionChannel::CowProtocol => 100.0,
            ProtectionChannel::MevBlocker | ProtectionChannel::MevShare => 85.0,
            ProtectionChannel::Flashbots => 75.0,
            ProtectionChannel::Jito | ProtectionChannel::Timeboost => 80.0,
            ProtectionChannel::FastLane => 70.0,
            ProtectionChannel::Sequencer => 60.0,
            ProtectionChannel::DirectBuilder => 50.0,
        }
    }

    /// Cost: channels with rebates score higher.
    fn score_cost(provider: &dyn ProtectionChannelProvider) -> f64 {
        match provider.rebate_policy() {
            RebatePolicy::Variable { .. } => 100.0,
            RebatePolicy::Fixed(_) => 70.0,
            RebatePolicy::None => 40.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scorer_creation() {
        let scorer = ChannelScorer::new(2000);
        assert_eq!(scorer.max_latency, Duration::from_millis(2000));
    }
}
