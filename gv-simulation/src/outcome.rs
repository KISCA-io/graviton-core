use gv_types::risk::MevRiskScore;
use gv_types::transaction::UserTransaction;
use serde::{Deserialize, Serialize};

/// Predicted execution outcome with and without MEV protection.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ExecutionOutcome {
    /// Expected output amount without MEV protection (in token base units).
    pub expected_output_unprotected: u64,
    /// Expected output amount with MEV protection (in token base units).
    pub expected_output_protected: u64,
    /// Probability of a sandwich attack (0.0 to 1.0).
    pub sandwich_probability: f64,
    /// Estimated MEV exposure in USD if unprotected.
    pub estimated_mev_exposure_usd: f64,
    /// Estimated savings in USD from using protection.
    pub estimated_savings_usd: f64,
}

/// Approximate ETH price in USD for MEV exposure estimation.
/// In production this would come from a price oracle.
const ETH_PRICE_USD: f64 = 3200.0;

/// Predicts execution outcomes based on transaction parameters and risk scores.
pub struct OutcomePredictor;

impl OutcomePredictor {
    /// Predict execution outcome with and without MEV protection.
    ///
    /// Derives sandwich probability directly from the risk score, estimates the
    /// USD-denominated MEV exposure, and models the savings from Graviton
    /// protection (~90% of MEV prevented).
    #[must_use]
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    pub fn predict(&self, tx: &UserTransaction, risk: &MevRiskScore) -> ExecutionOutcome {
        let sandwich_prob = f64::from(risk.score) / 100.0;

        // Estimate trade value in USD
        let value_usd = tx.value as f64 / 1e18 * ETH_PRICE_USD;

        // MEV exposure: ~3% slippage on a successful sandwich, scaled by probability
        let mev_exposure = value_usd * sandwich_prob * 0.03;

        // Graviton prevents ~90% of MEV extraction
        let savings = mev_exposure * 0.9;

        // Convert MEV loss back to wei for output delta
        let mev_loss_wei = (mev_exposure / ETH_PRICE_USD * 1e18) as u64;
        let expected_output_unprotected = tx.value
            .saturating_sub(u128::from(mev_loss_wei));
        let unprotected_u64 = u64::try_from(expected_output_unprotected).unwrap_or(u64::MAX);

        // Protected output preserves the full transaction value
        let protected_u64 = u64::try_from(tx.value).unwrap_or(u64::MAX);

        ExecutionOutcome {
            expected_output_unprotected: unprotected_u64,
            expected_output_protected: protected_u64,
            sandwich_probability: sandwich_prob,
            estimated_mev_exposure_usd: mev_exposure,
            estimated_savings_usd: savings,
        }
    }
}

#[cfg(test)]
mod tests {
    use gv_types::risk::RiskFactor;
    use sf_core::types::chain::{Address, ChainId};

    use super::*;

    fn make_tx(value: u128) -> UserTransaction {
        UserTransaction {
            chain: ChainId::Ethereum,
            from: Address("0xaaa".into()),
            to: Address("0xbbb".into()),
            data: vec![0x38, 0xed, 0x17, 0x39],
            value,
            gas_limit: 300_000,
            nonce: None,
        }
    }

    fn make_risk(score: u8) -> MevRiskScore {
        MevRiskScore {
            score,
            level: crate::MevRiskAnalyzer::risk_level(score),
            factors: vec![RiskFactor {
                name: "test".into(),
                weight: 1.0,
                value: f64::from(score),
                description: "test factor".into(),
            }],
        }
    }

    #[test]
    fn low_risk_has_low_sandwich_probability() {
        let predictor = OutcomePredictor;
        let tx = make_tx(1_000_000_000_000_000_000);
        let risk = make_risk(10);
        let outcome = predictor.predict(&tx, &risk);
        // score=10 -> probability = 10/100 = 0.10
        assert!(
            outcome.sandwich_probability <= 0.10,
            "prob={}",
            outcome.sandwich_probability
        );
    }

    #[test]
    fn critical_risk_has_high_sandwich_probability() {
        let predictor = OutcomePredictor;
        let tx = make_tx(10_000_000_000_000_000_000);
        let risk = make_risk(90);
        let outcome = predictor.predict(&tx, &risk);
        // score=90 -> probability = 90/100 = 0.90
        assert!(
            outcome.sandwich_probability > 0.70,
            "prob={}",
            outcome.sandwich_probability
        );
    }

    #[test]
    fn protected_output_gte_unprotected() {
        let predictor = OutcomePredictor;
        let tx = make_tx(5_000_000_000_000_000_000);
        let risk = make_risk(60);
        let outcome = predictor.predict(&tx, &risk);
        assert!(outcome.expected_output_protected >= outcome.expected_output_unprotected);
    }

    #[test]
    fn savings_non_negative() {
        let predictor = OutcomePredictor;
        let tx = make_tx(1_000_000_000_000_000_000);
        for score in [0, 20, 50, 80, 100] {
            let risk = make_risk(score);
            let outcome = predictor.predict(&tx, &risk);
            assert!(
                outcome.estimated_savings_usd >= 0.0,
                "score={score}, savings={}",
                outcome.estimated_savings_usd
            );
        }
    }

    #[test]
    fn zero_value_tx_produces_zero_output() {
        let predictor = OutcomePredictor;
        let tx = make_tx(0);
        let risk = make_risk(50);
        let outcome = predictor.predict(&tx, &risk);
        assert_eq!(outcome.expected_output_protected, 0);
        assert_eq!(outcome.expected_output_unprotected, 0);
    }

    #[test]
    fn mev_exposure_scales_with_risk_and_value() {
        let predictor = OutcomePredictor;
        let low = predictor.predict(&make_tx(1_000_000_000_000_000_000), &make_risk(10));
        let high = predictor.predict(&make_tx(1_000_000_000_000_000_000), &make_risk(80));
        assert!(
            high.estimated_mev_exposure_usd > low.estimated_mev_exposure_usd,
            "high={} should be > low={}",
            high.estimated_mev_exposure_usd,
            low.estimated_mev_exposure_usd
        );
    }

    #[test]
    fn savings_is_ninety_percent_of_exposure() {
        let predictor = OutcomePredictor;
        let outcome = predictor.predict(&make_tx(10_000_000_000_000_000_000), &make_risk(50));
        let expected = outcome.estimated_mev_exposure_usd * 0.9;
        assert!(
            (outcome.estimated_savings_usd - expected).abs() < 1e-10,
            "savings={}, expected={}",
            outcome.estimated_savings_usd,
            expected
        );
    }
}
