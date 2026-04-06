use std::collections::HashMap;

use alloy::primitives::{Address as AlloyAddress, U256};
use alloy::providers::{Provider, ProviderBuilder};
use alloy::rpc::types::TransactionRequest;
use gv_types::error::{GvError, GvResult};
use gv_types::transaction::UserTransaction;
use serde::{Deserialize, Serialize};
use tracing::{debug, warn};

/// Known DEX router addresses (Uniswap V2/V3, Sushiswap, 1inch, etc.).
pub const DEX_ROUTERS: &[&str] = &[
    "0x7a250d5630b4cf539739df2c5dacb4c659f2488d", // Uniswap V2 Router
    "0xe592427a0aece92de3edee1f18e0157c05861564", // Uniswap V3 SwapRouter
    "0x68b3465833fb72a70ecdf485e0e4c7bd8665fc45", // Uniswap V3 SwapRouter02
    "0x3fc91a3afd70395cd496c647d5a6cc9d4b2b7fad", // Uniswap Universal Router
    "0xdef1c0ded9bec7f1a1670819833240f027b25eff", // 0x Exchange Proxy
    "0x1111111254eeb25477b68fb85ed929f73a960582", // 1inch V5 Router
    "0xd9e1ce17f2641f24ae83637ab66a2cca9c378b9f", // SushiSwap Router
    "0x881d40237659c251811cec9c364ef91dc08d300c", // MetaMask Swap Router
];

/// Swap function selectors (first 4 bytes of calldata).
pub const SWAP_SELECTORS: &[[u8; 4]] = &[
    [0x38, 0xed, 0x17, 0x39], // swapExactTokensForTokens
    [0x8a, 0x65, 0x7e, 0x67], // swapExactETHForTokens
    [0x18, 0xcb, 0xaf, 0xe5], // swapExactTokensForETH
    [0x5a, 0xe4, 0x01, 0xdc], // exactInput (V3)
    [0x41, 0x4b, 0xf3, 0x89], // exactInputSingle (V3)
    [0x09, 0x02, 0xf1, 0xac], // swap (generic)
    [0x7f, 0xf3, 0x6a, 0xb5], // swapExactTokensForETH (V2 variant)
    [0xfb, 0x3b, 0xdb, 0x41], // swapETHForExactTokens
    [0x04, 0xe4, 0x5a, 0xaf], // exactInputSingle (V3 alt)
    [0xb8, 0x58, 0x18, 0x3f], // exactInput (V3 alt)
    [0xdb, 0x3e, 0x21, 0x98], // exactOutputSingle (V3)
];

/// Result of simulating a transaction against EVM state.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SimulationResult {
    pub success: bool,
    pub gas_used: u64,
    pub output: Vec<u8>,
    pub state_changes: Vec<StateChange>,
    pub logs: Vec<SimulatedLog>,
}

/// A single storage slot change observed during simulation.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct StateChange {
    pub address: String,
    pub key: String,
    pub old_value: String,
    pub new_value: String,
}

/// An EVM log emitted during simulation.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SimulatedLog {
    pub address: String,
    pub topics: Vec<String>,
    pub data: Vec<u8>,
}

/// Simulates transactions against EVM state via `eth_call`.
///
/// When an RPC URL is configured, performs a real `eth_call` to estimate gas and
/// detect reverts. Falls back to heuristic-only analysis when no RPC is available.
pub struct TransactionSimulator {
    rpc_url: String,
    cache: HashMap<String, SimulationResult>,
}

impl TransactionSimulator {
    #[must_use]
    pub fn new(rpc_url: String) -> Self {
        Self {
            rpc_url,
            cache: HashMap::new(),
        }
    }

    /// Simulate a transaction and return the expected outcome.
    ///
    /// If an RPC URL is configured, performs a real `eth_call` to check for
    /// reverts and estimate gas. Otherwise falls back to heuristic estimation.
    pub async fn simulate(&mut self, tx: &UserTransaction) -> GvResult<SimulationResult> {
        let cache_key = format!("{}:{}", tx.from, hex::encode(&tx.data));
        if let Some(cached) = self.cache.get(&cache_key) {
            debug!(from = %tx.from, "returning cached simulation result");
            return Ok(cached.clone());
        }

        let result = if self.rpc_url.is_empty() {
            self.simulate_heuristic(tx)
        } else {
            match self.simulate_rpc(tx).await {
                Ok(r) => r,
                Err(e) => {
                    warn!(error = %e, "RPC simulation failed, falling back to heuristic");
                    self.simulate_heuristic(tx)
                }
            }
        };

        self.cache.insert(cache_key, result.clone());
        Ok(result)
    }

    /// Real simulation via `eth_call` against the configured RPC endpoint.
    async fn simulate_rpc(&self, tx: &UserTransaction) -> GvResult<SimulationResult> {
        let provider = ProviderBuilder::new()
            .connect_http(self.rpc_url.parse().map_err(|e| {
                GvError::Simulation(format!("invalid RPC URL: {e}"))
            })?);

        let from: AlloyAddress = tx.from.0.parse().map_err(|e| {
            GvError::Simulation(format!("invalid from address: {e}"))
        })?;
        let to: AlloyAddress = tx.to.0.parse().map_err(|e| {
            GvError::Simulation(format!("invalid to address: {e}"))
        })?;

        let tx_request = TransactionRequest::default()
            .from(from)
            .to(to)
            .value(U256::from(tx.value))
            .input(tx.data.clone().into())
            .gas_limit(tx.gas_limit);

        // eth_call to check for revert and get output bytes
        let call_result = provider.call(tx_request.clone()).await;
        let (success, output) = match call_result {
            Ok(bytes) => (true, bytes.to_vec()),
            Err(e) => {
                warn!(error = %e, "eth_call reverted");
                (false, Vec::new())
            }
        };

        // Estimate gas via eth_estimateGas
        let gas_used = match provider.estimate_gas(tx_request).await {
            Ok(gas) => gas,
            Err(_) => {
                // Fall back to heuristic gas estimate on estimation failure
                if self.is_dex_swap(tx) { 150_000 } else { 21_000 }
            }
        };

        let is_swap = self.is_dex_swap(tx);
        let state_changes = if is_swap {
            vec![StateChange {
                address: tx.to.0.clone(),
                key: "balance_slot_0".into(),
                old_value: "0x0".into(),
                new_value: format!("{:#x}", tx.value),
            }]
        } else {
            vec![]
        };

        let logs = if is_swap && success {
            vec![SimulatedLog {
                address: tx.to.0.clone(),
                topics: vec![
                    "0xddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef"
                        .into(),
                ],
                data: output.clone(),
            }]
        } else {
            vec![]
        };

        Ok(SimulationResult {
            success,
            gas_used,
            output,
            state_changes,
            logs,
        })
    }

    /// Heuristic-only simulation when no RPC endpoint is configured.
    fn simulate_heuristic(&self, tx: &UserTransaction) -> SimulationResult {
        let is_swap = self.is_dex_swap(tx);
        let gas_used = if is_swap { 150_000 } else { 21_000 };

        let state_changes = if is_swap {
            vec![StateChange {
                address: tx.to.0.clone(),
                key: "balance_slot_0".into(),
                old_value: "0x0".into(),
                new_value: format!("{:#x}", tx.value),
            }]
        } else {
            vec![]
        };

        let logs = if is_swap {
            vec![SimulatedLog {
                address: tx.to.0.clone(),
                topics: vec![
                    "0xddf252ad1be2c89b69c2b068fc378daa952ba7f163c4a11628f55a4df523b3ef"
                        .into(),
                ],
                data: tx.data.clone(),
            }]
        } else {
            vec![]
        };

        SimulationResult {
            success: true,
            gas_used,
            output: Vec::new(),
            state_changes,
            logs,
        }
    }

    /// Check if a transaction targets a known DEX router with a swap selector.
    #[must_use]
    pub fn is_dex_swap(&self, tx: &UserTransaction) -> bool {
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

    /// Estimate the output amount for a swap transaction.
    ///
    /// Uses a conservative 0.3% slippage model. In production this would decode
    /// the actual return data from the `eth_call` simulation.
    #[allow(clippy::unused_async)]
    pub async fn estimate_output(&self, tx: &UserTransaction) -> GvResult<u64> {
        if !self.is_dex_swap(tx) {
            return Err(GvError::Simulation(
                "transaction is not a DEX swap".into(),
            ));
        }

        let input = tx.value;
        let slippage_bps: u128 = 30;
        let output = input.saturating_sub(input * slippage_bps / 10_000);

        u64::try_from(output).map_err(|_| {
            GvError::Simulation("output value exceeds u64 range".into())
        })
    }

    /// Returns the configured RPC URL.
    #[must_use]
    pub fn rpc_url(&self) -> &str {
        &self.rpc_url
    }
}

/// Hex-encode bytes (used for cache keys).
mod hex {
    use std::fmt::Write;

    pub fn encode(bytes: &[u8]) -> String {
        bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
    }
}

#[cfg(test)]
mod tests {
    use sf_core::types::chain::{Address, ChainId};

    use super::*;

    fn make_swap_tx() -> UserTransaction {
        UserTransaction {
            chain: ChainId::Ethereum,
            from: Address("0xabcdef".into()),
            to: Address("0x7a250d5630b4cf539739df2c5dacb4c659f2488d".into()),
            // swapExactTokensForTokens selector + padding
            data: vec![0x38, 0xed, 0x17, 0x39, 0x00, 0x00, 0x00, 0x00],
            value: 1_000_000_000_000_000_000, // 1 ETH in wei
            gas_limit: 300_000,
            nonce: Some(42),
        }
    }

    fn make_transfer_tx() -> UserTransaction {
        UserTransaction {
            chain: ChainId::Ethereum,
            from: Address("0xabcdef".into()),
            to: Address("0x1234567890abcdef".into()),
            data: vec![],
            value: 1_000_000_000_000_000_000,
            gas_limit: 21_000,
            nonce: Some(1),
        }
    }

    #[test]
    fn detects_dex_swap() {
        let sim = TransactionSimulator::new("http://localhost:8545".into());
        assert!(sim.is_dex_swap(&make_swap_tx()));
    }

    #[test]
    fn rejects_non_swap() {
        let sim = TransactionSimulator::new("http://localhost:8545".into());
        assert!(!sim.is_dex_swap(&make_transfer_tx()));
    }

    #[tokio::test]
    async fn simulate_swap() {
        let mut sim = TransactionSimulator::new("http://localhost:8545".into());
        let tx = make_swap_tx();
        let result = sim.simulate(&tx).await.unwrap();
        assert!(result.success);
        assert_eq!(result.gas_used, 150_000);
        assert!(!result.state_changes.is_empty());
        assert!(!result.logs.is_empty());
    }

    #[tokio::test]
    async fn simulate_transfer() {
        let mut sim = TransactionSimulator::new("http://localhost:8545".into());
        let tx = make_transfer_tx();
        let result = sim.simulate(&tx).await.unwrap();
        assert!(result.success);
        assert_eq!(result.gas_used, 21_000);
        assert!(result.state_changes.is_empty());
    }

    #[tokio::test]
    async fn estimate_output_swap() {
        let sim = TransactionSimulator::new("http://localhost:8545".into());
        let tx = make_swap_tx();
        let output = sim.estimate_output(&tx).await.unwrap();
        // 1 ETH minus 0.3% slippage
        assert!(output > 0);
        assert!(output < 1_000_000_000_000_000_000);
    }

    #[tokio::test]
    async fn estimate_output_non_swap_fails() {
        let sim = TransactionSimulator::new("http://localhost:8545".into());
        let tx = make_transfer_tx();
        assert!(sim.estimate_output(&tx).await.is_err());
    }

    #[tokio::test]
    async fn cache_hit() {
        let mut sim = TransactionSimulator::new("http://localhost:8545".into());
        let tx = make_swap_tx();
        let r1 = sim.simulate(&tx).await.unwrap();
        let r2 = sim.simulate(&tx).await.unwrap();
        assert_eq!(r1.gas_used, r2.gas_used);
    }
}
