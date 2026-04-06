//! Example: Protect a DEX swap transaction through Graviton
//!
//! ```bash
//! cargo run --example protect_transaction
//! ```

use gv_router::Graviton;
use gv_types::transaction::UserTransaction;
use sf_core::types::chain::{Address, ChainId};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt::init();

    let mut graviton = Graviton::with_defaults();

    // A Uniswap V2 swapExactTokensForTokens call
    let swap_calldata = vec![
        0x38, 0xed, 0x17, 0x39, // swapExactTokensForTokens selector
        0x00, 0x00, 0x00, 0x00, // (truncated for example)
    ];

    let tx = UserTransaction {
        chain: ChainId::Ethereum,
        from: Address("0xYourAddress".into()),
        to: Address("0x7a250d5630B4cF539739dF2C5dAcb4c659F2488D".into()), // Uniswap V2 Router
        data: swap_calldata,
        value: 1_000_000_000_000_000_000, // 1 ETH
        gas_limit: 300_000,
        nonce: None,
    };

    // List available channels
    let channels = graviton.channels_for(&tx.chain);
    println!("Available channels for {:?}:", tx.chain);
    for ch in &channels {
        println!("  - {} (latency: {}ms)", ch.name, ch.latency_ms);
    }

    // Protect the transaction
    match graviton.protect(tx).await {
        Ok(result) => {
            println!("\nTransaction protected!");
            println!("  Channel: {}", result.channel_used);
            println!("  Risk score: {}/100", result.risk_score.score);
            println!("  Savings: ${:.2}", result.estimated_savings_usd);
            println!("  Reason: {}", result.route_reason);
        }
        Err(e) => {
            println!("\nProtection failed: {e}");
            println!("(This is expected without configured channels)");
        }
    }

    Ok(())
}
