use gv_types::risk::{MevRiskScore, RiskFactor, RiskLevel};
use gv_types::transaction::UserTransaction;

use crate::simulator::{SimulationResult, DEX_ROUTERS, SWAP_SELECTORS};

/// Known lending protocol addresses (Aave, Compound) -- medium MEV targets.
const KNOWN_LENDING_PROTOCOLS: &[&str] = &[
    "0x7d2768de32b0b80b7a3454c06bdac94a69ddc7a9", // Aave V2 LendingPool
    "0x87870bca3f3fd6335c3f4ce8392d69350b4fa4e2", // Aave V3 Pool
    "0x3d9819210a31b4961b30ef54be2aed79b9c9cd3b", // Compound Comptroller
    "0xc3d688b66703497daa19211eedff47f25384cdc3", // Compound V3 cUSDCv3
];

/// Analyzes MEV risk for transactions using five weighted heuristic factors.
pub struct MevRiskAnalyzer;

impl MevRiskAnalyzer {
    /// Compute MEV risk score for a transaction.
    ///
    /// Five factors, each scored 0-100 then combined via weighted sum:
    /// 1. Transaction type (25%): DEX swaps are high-MEV targets
    /// 2. Trade size (25%): larger value = more attractive to sandwich
    /// 3. Known target address (20%): DEX routers and lending pools
    /// 4. Gas complexity (15%): high gas limit suggests complex interaction
    /// 5. Calldata complexity (15%): longer calldata = more complex swap
    #[must_use]
    pub fn analyze(&self, tx: &UserTransaction, _sim: &SimulationResult) -> MevRiskScore {
        let mut factors = Vec::with_capacity(5);
        let mut total_score: f64 = 0.0;

        // Factor 1: Transaction type (25%)
        let is_swap = self.is_dex_swap(tx);
        let swap_score = if is_swap { 60.0 } else { 5.0 };
        factors.push(RiskFactor {
            name: "transaction_type".into(),
            weight: 0.25,
            value: swap_score,
            description: if is_swap {
                "DEX swap detected".into()
            } else {
                "Non-swap transaction".into()
            },
        });
        total_score += swap_score * 0.25;

        // Factor 2: Trade size relative to typical (25%)
        #[allow(clippy::cast_precision_loss)]
        let value_eth = tx.value as f64 / 1e18;
        let size_score = (value_eth / 10.0 * 100.0).min(100.0); // 10 ETH = max risk
        factors.push(RiskFactor {
            name: "trade_size".into(),
            weight: 0.25,
            value: size_score,
            description: format!("{value_eth:.4} ETH value"),
        });
        total_score += size_score * 0.25;

        // Factor 3: Known high-MEV target address (20%)
        let target_score = self.known_target_score(tx);
        factors.push(RiskFactor {
            name: "target_address".into(),
            weight: 0.20,
            value: target_score,
            description: format!("Target address MEV exposure ({target_score:.0}/100)"),
        });
        total_score += target_score * 0.20;

        // Factor 4: Gas limit complexity (15%)
        let gas_score = if tx.gas_limit > 200_000 {
            70.0
        } else if tx.gas_limit > 100_000 {
            40.0
        } else {
            10.0
        };
        factors.push(RiskFactor {
            name: "gas_complexity".into(),
            weight: 0.15,
            value: gas_score,
            description: format!("Gas limit {} suggests {} interaction",
                tx.gas_limit,
                if tx.gas_limit > 200_000 { "complex" }
                else if tx.gas_limit > 100_000 { "moderate" }
                else { "simple" }),
        });
        total_score += gas_score * 0.15;

        // Factor 5: Calldata complexity (15%)
        let data_len = tx.data.len();
        let data_score = if data_len > 200 {
            60.0
        } else if data_len > 68 {
            40.0
        } else {
            10.0
        };
        factors.push(RiskFactor {
            name: "calldata_complexity".into(),
            weight: 0.15,
            value: data_score,
            description: format!("{data_len} bytes of calldata"),
        });
        total_score += data_score * 0.15;

        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let score = total_score.clamp(0.0, 100.0).round() as u8;
        let level = Self::risk_level(score);

        MevRiskScore {
            score,
            level,
            factors,
        }
    }

    /// Classify risk level from score.
    #[must_use]
    pub fn risk_level(score: u8) -> RiskLevel {
        match score {
            0..=20 => RiskLevel::Low,
            21..=50 => RiskLevel::Medium,
            51..=80 => RiskLevel::High,
            _ => RiskLevel::Critical,
        }
    }

    /// Check if a transaction targets a known DEX router with a swap selector.
    #[allow(clippy::unused_self)]
    fn is_dex_swap(&self, tx: &UserTransaction) -> bool {
        let target = tx.to.0.to_lowercase();
        let is_dex_target = DEX_ROUTERS.iter().any(|r| target == *r);
        if !is_dex_target {
            return false;
        }
        if tx.data.len() < 4 {
            return false;
        }
        let selector: [u8; 4] = [tx.data[0], tx.data[1], tx.data[2], tx.data[3]];
        SWAP_SELECTORS.contains(&selector)
    }

    /// Score based on whether the target address is a known high-MEV contract.
    #[allow(clippy::unused_self)]
    fn known_target_score(&self, tx: &UserTransaction) -> f64 {
        let addr = tx.to.0.to_lowercase();
        // Known DEX routers = high MEV risk
        if DEX_ROUTERS.iter().any(|r| addr == *r) {
            return 80.0;
        }
        // Known lending protocols = medium MEV risk
        if KNOWN_LENDING_PROTOCOLS.iter().any(|r| addr == *r) {
            return 50.0;
        }
        // Unknown address = low baseline
        20.0
    }
}

#[cfg(test)]
mod tests {
    use sf_core::types::chain::{Address, ChainId};

    use super::*;

    fn swap_tx(value: u128) -> UserTransaction {
        UserTransaction {
            chain: ChainId::Ethereum,
            from: Address("0xaaa".into()),
            to: Address("0x7a250d5630b4cf539739df2c5dacb4c659f2488d".into()),
            data: vec![0x38, 0xed, 0x17, 0x39, 0x00, 0x00, 0x00, 0x00,
                       0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
                       0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
                       0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
                       0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
                       0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
                       0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
                       0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
                       0x00, 0x00, 0x00, 0x00, 0x00],
            value,
            gas_limit: 300_000,
            nonce: Some(1),
        }
    }

    fn sim_result(gas: u64) -> SimulationResult {
        SimulationResult {
            success: true,
            gas_used: gas,
            output: vec![],
            state_changes: vec![],
            logs: vec![],
        }
    }

    #[test]
    fn small_transfer_is_low_risk() {
        let analyzer = MevRiskAnalyzer;
        let tx = UserTransaction {
            chain: ChainId::Ethereum,
            from: Address("0xaaa".into()),
            to: Address("0xbbb".into()),
            data: vec![],
            value: 1000,
            gas_limit: 21_000,
            nonce: None,
        };
        let sim = sim_result(21_000);
        let risk = analyzer.analyze(&tx, &sim);
        assert_eq!(risk.level, RiskLevel::Low);
        assert!(risk.score <= 20, "score={}", risk.score);
    }

    #[test]
    fn large_swap_is_high_risk() {
        let analyzer = MevRiskAnalyzer;
        let tx = swap_tx(50_000_000_000_000_000_000); // 50 ETH
        let sim = sim_result(250_000);
        let risk = analyzer.analyze(&tx, &sim);
        assert!(risk.score > 50, "score={} should be >50", risk.score);
        assert!(
            risk.level == RiskLevel::High || risk.level == RiskLevel::Critical,
            "level={:?}",
            risk.level
        );
    }

    #[test]
    fn medium_swap_is_medium_risk() {
        let analyzer = MevRiskAnalyzer;
        let tx = swap_tx(1_000_000_000_000_000_000); // 1 ETH
        let sim = sim_result(150_000);
        let risk = analyzer.analyze(&tx, &sim);
        assert!(risk.score > 15, "score={} should be >15", risk.score);
        assert!(risk.score < 70, "score={} should be <70", risk.score);
    }

    #[test]
    fn risk_level_boundaries() {
        assert_eq!(MevRiskAnalyzer::risk_level(0), RiskLevel::Low);
        assert_eq!(MevRiskAnalyzer::risk_level(20), RiskLevel::Low);
        assert_eq!(MevRiskAnalyzer::risk_level(21), RiskLevel::Medium);
        assert_eq!(MevRiskAnalyzer::risk_level(50), RiskLevel::Medium);
        assert_eq!(MevRiskAnalyzer::risk_level(51), RiskLevel::High);
        assert_eq!(MevRiskAnalyzer::risk_level(80), RiskLevel::High);
        assert_eq!(MevRiskAnalyzer::risk_level(81), RiskLevel::Critical);
        assert_eq!(MevRiskAnalyzer::risk_level(100), RiskLevel::Critical);
    }

    #[test]
    fn five_factors_returned() {
        let analyzer = MevRiskAnalyzer;
        let tx = swap_tx(1_000_000_000_000_000_000);
        let sim = sim_result(150_000);
        let risk = analyzer.analyze(&tx, &sim);
        assert_eq!(risk.factors.len(), 5);

        let names: Vec<&str> = risk.factors.iter().map(|f| f.name.as_str()).collect();
        assert!(names.contains(&"transaction_type"));
        assert!(names.contains(&"trade_size"));
        assert!(names.contains(&"target_address"));
        assert!(names.contains(&"gas_complexity"));
        assert!(names.contains(&"calldata_complexity"));
    }

    #[test]
    fn weights_sum_to_one() {
        let analyzer = MevRiskAnalyzer;
        let tx = swap_tx(1_000_000_000_000_000_000);
        let sim = sim_result(150_000);
        let risk = analyzer.analyze(&tx, &sim);
        let total: f64 = risk.factors.iter().map(|f| f.weight).sum();
        assert!(
            (total - 1.0).abs() < f64::EPSILON,
            "weights sum to {total}, expected 1.0"
        );
    }

    #[test]
    fn lending_protocol_target_gets_medium_score() {
        let analyzer = MevRiskAnalyzer;
        // Aave V3 Pool
        let tx = UserTransaction {
            chain: ChainId::Ethereum,
            from: Address("0xaaa".into()),
            to: Address("0x87870bca3f3fd6335c3f4ce8392d69350b4fa4e2".into()),
            data: vec![0x00; 100],
            value: 1_000_000_000_000_000_000,
            gas_limit: 200_000,
            nonce: None,
        };
        let sim = sim_result(180_000);
        let risk = analyzer.analyze(&tx, &sim);
        // Not a swap (no swap selector), but target address is a lending protocol
        let target_factor = risk.factors.iter().find(|f| f.name == "target_address").unwrap();
        assert!((target_factor.value - 50.0).abs() < f64::EPSILON);
    }
}
