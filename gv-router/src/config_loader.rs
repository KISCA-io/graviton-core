use std::collections::HashMap;

use serde::Deserialize;

use gv_types::channel::ProtectionChannel;
use gv_types::error::{GvError, GvResult};
use sf_core::types::chain::ChainId;

use crate::config::GravitonConfig;

// ---------------------------------------------------------------------------
// TOML file structures
// ---------------------------------------------------------------------------

/// Root wrapper — TOML files are `[graviton] ...`.
#[derive(Deserialize)]
struct ConfigFile {
    graviton: GravitonSection,
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct GravitonSection {
    #[serde(default)]
    enable_intents: bool,
    #[serde(default)]
    enable_builders: bool,
    #[serde(default)]
    enable_countermeasures: bool,
    #[serde(default = "default_max_latency")]
    max_latency_ms: u64,
    #[serde(default = "default_chain")]
    default_chain: String,
    #[serde(default)]
    rpc: RpcSection,
    #[serde(default)]
    signing: SigningSection,
    #[serde(default)]
    channels: ChannelsSection,
    #[serde(default)]
    api: ApiSection,
    #[serde(default)]
    storage: StorageSection,
}

#[derive(Deserialize, Default)]
struct RpcSection {
    #[serde(default)]
    ethereum: Option<String>,
    #[serde(default)]
    solana: Option<String>,
    #[serde(default)]
    arbitrum: Option<String>,
    #[serde(default)]
    base: Option<String>,
    #[serde(default)]
    optimism: Option<String>,
    #[serde(default)]
    polygon: Option<String>,
    #[serde(default)]
    bsc: Option<String>,
    #[serde(default)]
    avalanche: Option<String>,
}

#[derive(Deserialize, Default)]
#[allow(dead_code)]
struct SigningSection {
    #[serde(default)]
    flashbots_key: String,
}

#[derive(Deserialize, Default)]
struct ChannelsSection {
    #[serde(default)]
    flashbots: bool,
    #[serde(default)]
    mev_blocker: bool,
    #[serde(default)]
    mev_share: bool,
    #[serde(default)]
    uniswapx: bool,
    #[serde(default)]
    cow_protocol: bool,
    #[serde(default)]
    jito: bool,
    #[serde(default)]
    timeboost: bool,
    #[serde(default)]
    sequencer: bool,
    #[serde(default)]
    fast_lane: bool,
    #[serde(default)]
    bloxroute: bool,
    #[serde(flatten)]
    _extra: HashMap<String, toml::Value>,
}

#[derive(Deserialize, Default)]
#[allow(dead_code)]
struct ApiSection {
    #[serde(default = "default_api_host")]
    host: String,
    #[serde(default = "default_api_port")]
    port: u16,
    #[serde(default)]
    cors_origins: Vec<String>,
    #[serde(default)]
    rate_limits: Option<RateLimitsSection>,
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct RateLimitsSection {
    #[serde(default = "default_free_limit")]
    free_per_day: u64,
    #[serde(default = "default_pro_limit")]
    pro_per_day: u64,
    #[serde(default = "default_business_limit")]
    business_per_day: u64,
}

#[derive(Deserialize, Default)]
#[allow(dead_code)]
struct StorageSection {
    #[serde(default)]
    postgres_url: String,
    #[serde(default)]
    redis_url: String,
}

// ---------------------------------------------------------------------------
// Defaults
// ---------------------------------------------------------------------------

const fn default_max_latency() -> u64 {
    2000
}
fn default_chain() -> String {
    "ethereum".into()
}
fn default_api_host() -> String {
    "0.0.0.0".into()
}
const fn default_api_port() -> u16 {
    3000
}
const fn default_free_limit() -> u64 {
    100
}
const fn default_pro_limit() -> u64 {
    10_000
}
const fn default_business_limit() -> u64 {
    100_000
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Load a [`GravitonConfig`] from a TOML file, applying environment variable
/// overrides for secrets and RPC URLs.
pub fn load_config(path: &str) -> GvResult<GravitonConfig> {
    let content = std::fs::read_to_string(path)
        .map_err(|e| GvError::Config(format!("Failed to read {path}: {e}")))?;

    let file: ConfigFile = toml::from_str(&content)
        .map_err(|e| GvError::Config(format!("Failed to parse TOML: {e}")))?;

    let gv = file.graviton;

    // -- RPC URLs: env vars override TOML values --------------------------------
    let mut rpc_urls = HashMap::new();

    let rpc_entries: &[(ChainId, Option<String>, &str)] = &[
        (ChainId::Ethereum, gv.rpc.ethereum, "ETHEREUM_RPC_URL"),
        (ChainId::Custom(0), gv.rpc.solana, "SOLANA_RPC_URL"), // Solana has no numeric EVM id
        (ChainId::Arbitrum, gv.rpc.arbitrum, "ARBITRUM_RPC_URL"),
        (ChainId::Base, gv.rpc.base, "BASE_RPC_URL"),
        (ChainId::Custom(10), gv.rpc.optimism, "OPTIMISM_RPC_URL"),
        (ChainId::Polygon, gv.rpc.polygon, "POLYGON_RPC_URL"),
        (ChainId::Bsc, gv.rpc.bsc, "BSC_RPC_URL"),
        (ChainId::Avalanche, gv.rpc.avalanche, "AVALANCHE_RPC_URL"),
    ];

    for (chain, toml_val, env_key) in rpc_entries {
        let url = std::env::var(env_key)
            .ok()
            .or_else(|| toml_val.clone())
            .unwrap_or_default();
        if !url.is_empty() {
            rpc_urls.insert(chain.clone(), url);
        }
    }

    // Solana: remap Custom(0) → ChainId::Solana
    if let Some(url) = rpc_urls.remove(&ChainId::Custom(0)) {
        rpc_urls.insert(ChainId::Solana, url);
    }

    // -- Preferred channels per chain -------------------------------------------
    let enabled_channels = resolve_enabled_channels(&gv.channels);

    let mut preferred_channels: HashMap<ChainId, Vec<ProtectionChannel>> = HashMap::new();

    // Ethereum: all enabled EVM channels
    let eth_channels: Vec<ProtectionChannel> = enabled_channels
        .iter()
        .filter(|ch| !matches!(ch, ProtectionChannel::Jito))
        .cloned()
        .collect();
    if !eth_channels.is_empty() {
        preferred_channels.insert(ChainId::Ethereum, eth_channels);
    }

    // Solana: only Jito
    if enabled_channels.contains(&ProtectionChannel::Jito) {
        preferred_channels.insert(ChainId::Solana, vec![ProtectionChannel::Jito]);
    }

    // Arbitrum: Timeboost + FastLane + Sequencer
    let arb_channels: Vec<ProtectionChannel> = enabled_channels
        .iter()
        .filter(|ch| {
            matches!(
                ch,
                ProtectionChannel::Timeboost
                    | ProtectionChannel::FastLane
                    | ProtectionChannel::Sequencer
            )
        })
        .cloned()
        .collect();
    if !arb_channels.is_empty() {
        preferred_channels.insert(ChainId::Arbitrum, arb_channels);
    }

    Ok(GravitonConfig {
        rpc_urls,
        preferred_channels,
        max_latency_ms: gv.max_latency_ms,
        enable_intents: gv.enable_intents,
        enable_builders: gv.enable_builders,
    })
}

/// Collect all [`ProtectionChannel`] variants that are enabled in the config.
fn resolve_enabled_channels(ch: &ChannelsSection) -> Vec<ProtectionChannel> {
    let mut out = Vec::new();
    if ch.flashbots {
        out.push(ProtectionChannel::Flashbots);
    }
    if ch.mev_blocker {
        out.push(ProtectionChannel::MevBlocker);
    }
    if ch.mev_share {
        out.push(ProtectionChannel::MevShare);
    }
    if ch.uniswapx {
        out.push(ProtectionChannel::UniswapX);
    }
    if ch.cow_protocol {
        out.push(ProtectionChannel::CowProtocol);
    }
    if ch.jito {
        out.push(ProtectionChannel::Jito);
    }
    if ch.timeboost {
        out.push(ProtectionChannel::Timeboost);
    }
    if ch.sequencer {
        out.push(ProtectionChannel::Sequencer);
    }
    if ch.fast_lane {
        out.push(ProtectionChannel::FastLane);
    }
    // bloxroute maps to DirectBuilder
    if ch.bloxroute {
        out.push(ProtectionChannel::DirectBuilder);
    }
    out
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::Mutex;

    /// Serialize all tests that touch env vars to avoid races.
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    fn write_temp_toml(content: &str) -> tempfile::NamedTempFile {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(content.as_bytes()).unwrap();
        f
    }

    /// Clear RPC env vars so they don't leak between tests.
    fn clear_rpc_env_vars() {
        for key in [
            "ETHEREUM_RPC_URL",
            "SOLANA_RPC_URL",
            "ARBITRUM_RPC_URL",
            "BASE_RPC_URL",
            "OPTIMISM_RPC_URL",
            "POLYGON_RPC_URL",
            "BSC_RPC_URL",
            "AVALANCHE_RPC_URL",
        ] {
            std::env::remove_var(key);
        }
    }

    #[test]
    fn parse_dev_config() {
        let _lock = ENV_LOCK.lock().unwrap();
        clear_rpc_env_vars();
        let toml = r#"
[graviton]
enable_intents = true
enable_builders = false
max_latency_ms = 2000
default_chain = "ethereum"

[graviton.rpc]
ethereum = "https://eth.test/rpc"
solana = "https://sol.test/rpc"

[graviton.channels]
flashbots = true
mev_blocker = true
jito = true
timeboost = true
sequencer = false
fast_lane = false

[graviton.api]
host = "0.0.0.0"
port = 3000
cors_origins = ["http://localhost:5173"]

[graviton.storage]
postgres_url = "postgres://localhost/test"
redis_url = "redis://localhost:6379"
"#;
        let f = write_temp_toml(toml);
        let cfg = load_config(f.path().to_str().unwrap()).unwrap();

        assert!(cfg.enable_intents);
        assert!(!cfg.enable_builders);
        assert_eq!(cfg.max_latency_ms, 2000);
        assert_eq!(
            cfg.rpc_urls.get(&ChainId::Ethereum).unwrap(),
            "https://eth.test/rpc"
        );
        assert_eq!(
            cfg.rpc_urls.get(&ChainId::Solana).unwrap(),
            "https://sol.test/rpc"
        );
        assert!(cfg.preferred_channels.contains_key(&ChainId::Ethereum));
        assert!(cfg.preferred_channels.contains_key(&ChainId::Solana));
        assert!(cfg.preferred_channels.contains_key(&ChainId::Arbitrum));
    }

    #[test]
    fn env_var_overrides_toml() {
        let _lock = ENV_LOCK.lock().unwrap();
        clear_rpc_env_vars();
        let toml = r#"
[graviton]
enable_intents = true

[graviton.rpc]
ethereum = "https://from-toml.test"

[graviton.channels]
flashbots = true

[graviton.storage]
postgres_url = "postgres://localhost/test"
"#;
        std::env::set_var("ETHEREUM_RPC_URL", "https://from-env.test");
        let f = write_temp_toml(toml);
        let cfg = load_config(f.path().to_str().unwrap()).unwrap();
        std::env::remove_var("ETHEREUM_RPC_URL");

        assert_eq!(
            cfg.rpc_urls.get(&ChainId::Ethereum).unwrap(),
            "https://from-env.test"
        );
    }

    #[test]
    fn missing_file_returns_error() {
        let result = load_config("/tmp/__gv_nonexistent__.toml");
        assert!(result.is_err());
        let msg = result.unwrap_err().to_string();
        assert!(msg.contains("Failed to read"));
    }

    #[test]
    fn invalid_toml_returns_error() {
        let f = write_temp_toml("this is not valid toml {{{{");
        let result = load_config(f.path().to_str().unwrap());
        assert!(result.is_err());
        let msg = result.unwrap_err().to_string();
        assert!(msg.contains("Failed to parse TOML"));
    }

    #[test]
    fn empty_rpc_urls_excluded() {
        let _lock = ENV_LOCK.lock().unwrap();
        clear_rpc_env_vars();
        let toml = r#"
[graviton]
enable_intents = false

[graviton.rpc]
ethereum = ""
solana = ""

[graviton.channels]

[graviton.storage]
"#;
        let f = write_temp_toml(toml);
        let cfg = load_config(f.path().to_str().unwrap()).unwrap();
        assert!(cfg.rpc_urls.is_empty());
    }
}
