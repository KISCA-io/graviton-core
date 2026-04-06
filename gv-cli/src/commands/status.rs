use gv_router::Graviton;
use sf_core::types::chain::ChainId;

/// Show the Graviton engine status and configuration.
#[allow(clippy::unused_async)]
pub async fn run() -> anyhow::Result<()> {
    let gv = Graviton::with_defaults();
    let config = gv.config();

    println!("Graviton MEV Protection Engine");
    println!("==============================");
    println!("Intents:         {}", if config.enable_intents { "enabled" } else { "disabled" });
    println!("Builders:        {}", if config.enable_builders { "enabled" } else { "disabled" });
    println!("Max latency:     {}ms", config.max_latency_ms);
    println!();

    let eth_channels = gv.channels_for(&ChainId::Ethereum);
    println!("Ethereum channels: {}", eth_channels.len());
    for ch in &eth_channels {
        println!("  - {} ({}ms)", ch.name, ch.latency_ms);
    }

    Ok(())
}
