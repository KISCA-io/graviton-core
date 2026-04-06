use alloy::primitives::keccak256;
use alloy::signers::local::PrivateKeySigner;
use alloy::signers::Signer;
use gv_types::error::{GvError, GvResult};

/// Generates the `X-Flashbots-Signature` header value.
///
/// Signs the keccak256 hash of `body` with the given key and returns
/// `<signer_address>:0x<signature_hex>`.
pub async fn flashbots_sign(body: &[u8], signer: &PrivateKeySigner) -> GvResult<String> {
    let hash = keccak256(body);
    let signature = signer
        .sign_hash(&hash)
        .await
        .map_err(|e| GvError::Channel(format!("Signing failed: {e}")))?;
    Ok(format!(
        "{}:0x{}",
        signer.address(),
        alloy::hex::encode(signature.as_bytes())
    ))
}

/// Load a [`PrivateKeySigner`] from a hex private key string (with or without `0x` prefix).
pub fn load_signer(key: &str) -> GvResult<PrivateKeySigner> {
    let key = key.strip_prefix("0x").unwrap_or(key);
    key.parse::<PrivateKeySigner>()
        .map_err(|e| GvError::Config(format!("Invalid signing key: {e}")))
}

/// Attempt to load the Flashbots reputation signer from the `FLASHBOTS_SIGNING_KEY` env var.
pub fn signer_from_env() -> Option<PrivateKeySigner> {
    std::env::var("FLASHBOTS_SIGNING_KEY")
        .ok()
        .and_then(|k| load_signer(&k).ok())
}
