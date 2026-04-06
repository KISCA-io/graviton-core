use gv_types::GvError;
use serde::Deserialize;

/// JSON-RPC 2.0 response from builder endpoints.
#[derive(Deserialize)]
pub struct JsonRpcResponse {
    pub result: Option<serde_json::Value>,
    pub error: Option<JsonRpcError>,
}

#[derive(Deserialize)]
pub struct JsonRpcError {
    pub code: i64,
    pub message: String,
}

/// Extracts the bundle hash from a successful `eth_sendBundle` response,
/// or maps the JSON-RPC / HTTP error into [`GvError`].
pub fn parse_bundle_response(
    builder_name: &str,
    response_text: &str,
) -> Result<String, GvError> {
    let rpc: JsonRpcResponse = serde_json::from_str(response_text)
        .map_err(|e| GvError::Builder(format!("{builder_name}: invalid JSON-RPC response: {e}")))?;

    if let Some(err) = rpc.error {
        return Err(GvError::Builder(format!(
            "{builder_name}: JSON-RPC error {}: {}",
            err.code, err.message
        )));
    }

    match rpc.result {
        Some(val) => {
            let hash = val
                .get("bundleHash")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            Ok(hash)
        }
        None => Err(GvError::Builder(format!(
            "{builder_name}: response missing both result and error"
        ))),
    }
}

/// Builds the standard `eth_sendBundle` JSON-RPC payload.
pub fn build_send_bundle_payload(txs: &[String], block_number: u64) -> serde_json::Value {
    serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "eth_sendBundle",
        "params": [{
            "txs": txs,
            "blockNumber": format!("0x{:x}", block_number),
            "minTimestamp": 0,
            "maxTimestamp": 0,
        }],
    })
}
