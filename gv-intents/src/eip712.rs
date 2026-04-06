use std::sync::LazyLock;

use alloy::primitives::{keccak256, Address, B256, U256};
use alloy::signers::local::PrivateKeySigner;
use alloy::signers::Signer;
use alloy::sol;
use alloy::sol_types::{Eip712Domain, SolStruct};
use gv_types::error::{GvError, GvResult};

// ---------------------------------------------------------------------------
// Contract addresses
// ---------------------------------------------------------------------------

/// `UniswapX` `ExclusiveDutchOrderReactor` on Ethereum mainnet.
pub const UNISWAPX_REACTOR_ETH: Address = Address::new([
    0x60, 0x00, 0xda, 0x47, 0x48, 0x30, 0x62, 0xa0, 0xd7, 0x34, 0xba, 0x3d, 0xc7, 0x57, 0x6c,
    0xe6, 0xa0, 0xb6, 0x45, 0xc4,
]);

/// `UniswapX` `ExclusiveDutchOrderReactor` on Arbitrum.
pub const UNISWAPX_REACTOR_ARB: Address = Address::new([
    0x1b, 0xd1, 0xaa, 0xdc, 0x9e, 0x23, 0x06, 0x26, 0xc4, 0x4a, 0x13, 0x9d, 0x7e, 0x70, 0xd8,
    0x42, 0x74, 0x93, 0x51, 0xeb,
]);

/// `CoW` Protocol `GPv2Settlement` (same on all chains).
pub const COW_SETTLEMENT: Address = Address::new([
    0x90, 0x08, 0xd1, 0x9f, 0x58, 0xaa, 0xbd, 0x9e, 0xd0, 0xd6, 0x09, 0x71, 0x56, 0x5a, 0xa8,
    0x51, 0x05, 0x60, 0xab, 0x41,
]);

// ---------------------------------------------------------------------------
// UniswapX EIP-712 types
// ---------------------------------------------------------------------------

sol! {
    #[derive(Debug)]
    struct ExclusiveDutchOrder {
        address reactor;
        address swapper;
        uint256 nonce;
        uint256 deadline;
        address inputToken;
        uint256 inputAmount;
        address outputToken;
        uint256 outputMinAmount;
    }
}

// ---------------------------------------------------------------------------
// CoW Protocol EIP-712 types
// ---------------------------------------------------------------------------

sol! {
    #[derive(Debug)]
    struct GPv2Order {
        address sellToken;
        address buyToken;
        address receiver;
        uint256 sellAmount;
        uint256 buyAmount;
        uint32 validTo;
        bytes32 appData;
        uint256 feeAmount;
        bytes32 kind;
        bool partiallyFillable;
        bytes32 sellTokenBalance;
        bytes32 buyTokenBalance;
    }
}

/// The `sell` order kind for `GPv2` (`keccak256("sell")`).
pub static COW_ORDER_KIND_SELL: LazyLock<B256> = LazyLock::new(|| keccak256("sell"));

/// The `buy` order kind for `GPv2` (`keccak256("buy")`).
pub static COW_ORDER_KIND_BUY: LazyLock<B256> = LazyLock::new(|| keccak256("buy"));

/// The `erc20` token balance type for `GPv2` (`keccak256("erc20")`).
pub static COW_BALANCE_ERC20: LazyLock<B256> = LazyLock::new(|| keccak256("erc20"));

// ---------------------------------------------------------------------------
// Domain constructors
// ---------------------------------------------------------------------------

/// Builds the EIP-712 domain for a `UniswapX` Exclusive Dutch Order.
pub fn uniswapx_domain(chain_id: u64) -> Eip712Domain {
    let reactor = match chain_id {
        42161 => UNISWAPX_REACTOR_ARB,
        _ => UNISWAPX_REACTOR_ETH,
    };
    Eip712Domain::new(
        Some("ExclusiveDutchOrder".into()),
        None,
        Some(U256::from(chain_id)),
        Some(reactor),
        None,
    )
}

/// Builds the EIP-712 domain for `CoW` Protocol `GPv2`.
pub fn cow_domain(chain_id: u64) -> Eip712Domain {
    Eip712Domain::new(
        Some("Gnosis Protocol".into()),
        Some("v2".into()),
        Some(U256::from(chain_id)),
        Some(COW_SETTLEMENT),
        None,
    )
}

// ---------------------------------------------------------------------------
// Signing helpers
// ---------------------------------------------------------------------------

/// An EIP-712 signed order: the signing hash and the 65-byte signature.
pub struct SignedOrder {
    pub signing_hash: B256,
    pub signature: Vec<u8>,
}

/// Signs a `UniswapX` Exclusive Dutch Order with EIP-712.
pub async fn sign_uniswapx_order(
    order: &ExclusiveDutchOrder,
    chain_id: u64,
    signer: &PrivateKeySigner,
) -> GvResult<SignedOrder> {
    let domain = uniswapx_domain(chain_id);
    let signing_hash = order.eip712_signing_hash(&domain);
    let signature = signer
        .sign_hash(&signing_hash)
        .await
        .map_err(|e| GvError::Intent(format!("UniswapX EIP-712 signing failed: {e}")))?;
    Ok(SignedOrder {
        signing_hash,
        signature: signature.as_bytes().to_vec(),
    })
}

/// Signs a `CoW` Protocol `GPv2Order` with EIP-712.
pub async fn sign_cow_order(
    order: &GPv2Order,
    chain_id: u64,
    signer: &PrivateKeySigner,
) -> GvResult<SignedOrder> {
    let domain = cow_domain(chain_id);
    let signing_hash = order.eip712_signing_hash(&domain);
    let signature = signer
        .sign_hash(&signing_hash)
        .await
        .map_err(|e| GvError::Intent(format!("CoW EIP-712 signing failed: {e}")))?;
    Ok(SignedOrder {
        signing_hash,
        signature: signature.as_bytes().to_vec(),
    })
}

/// Parses a hex address string (e.g. `0xdead...`) into an alloy `Address`.
pub fn parse_address(s: &str) -> GvResult<Address> {
    s.parse::<Address>()
        .map_err(|e| GvError::Intent(format!("Invalid address '{s}': {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloy::primitives::keccak256;

    #[test]
    fn cow_kind_constants_are_correct() {
        assert_eq!(*COW_ORDER_KIND_SELL, keccak256("sell"));
        assert_eq!(*COW_ORDER_KIND_BUY, keccak256("buy"));
        assert_eq!(*COW_BALANCE_ERC20, keccak256("erc20"));
    }

    #[test]
    fn uniswapx_domain_mainnet() {
        let domain = uniswapx_domain(1);
        let hash = domain.hash_struct();
        assert_ne!(hash, B256::ZERO);
    }

    #[test]
    fn cow_domain_mainnet() {
        let domain = cow_domain(1);
        let hash = domain.hash_struct();
        assert_ne!(hash, B256::ZERO);
    }

    #[test]
    fn uniswapx_signing_hash_deterministic() {
        let order = ExclusiveDutchOrder {
            reactor: UNISWAPX_REACTOR_ETH,
            swapper: Address::ZERO,
            nonce: U256::from(1),
            deadline: U256::from(1_700_000_000u64),
            inputToken: Address::ZERO,
            inputAmount: U256::from(1_000_000_000_000_000_000u128),
            outputToken: Address::ZERO,
            outputMinAmount: U256::from(900_000_000_000_000_000u128),
        };
        let domain = uniswapx_domain(1);
        let hash1 = order.eip712_signing_hash(&domain);
        let hash2 = order.eip712_signing_hash(&domain);
        assert_eq!(hash1, hash2);
        assert_ne!(hash1, B256::ZERO);
    }

    #[test]
    fn cow_signing_hash_deterministic() {
        let order = GPv2Order {
            sellToken: Address::ZERO,
            buyToken: Address::ZERO,
            receiver: Address::ZERO,
            sellAmount: U256::from(1_000_000u64),
            buyAmount: U256::from(900_000u64),
            validTo: 1_700_000_000u32,
            appData: B256::ZERO,
            feeAmount: U256::ZERO,
            kind: *COW_ORDER_KIND_SELL,
            partiallyFillable: false,
            sellTokenBalance: *COW_BALANCE_ERC20,
            buyTokenBalance: *COW_BALANCE_ERC20,
        };
        let domain = cow_domain(1);
        let hash1 = order.eip712_signing_hash(&domain);
        let hash2 = order.eip712_signing_hash(&domain);
        assert_eq!(hash1, hash2);
        assert_ne!(hash1, B256::ZERO);
    }

    #[tokio::test]
    async fn sign_uniswapx_roundtrip() {
        let signer: PrivateKeySigner =
            "0xac0974bec39a17e36ba4a6b4d238ff944bacb478cbed5efcae784d7bf4f2ff80"
                .parse()
                .unwrap();
        let order = ExclusiveDutchOrder {
            reactor: UNISWAPX_REACTOR_ETH,
            swapper: signer.address(),
            nonce: U256::from(1),
            deadline: U256::from(1_700_000_000u64),
            inputToken: Address::ZERO,
            inputAmount: U256::from(1_000_000_000_000_000_000u128),
            outputToken: Address::ZERO,
            outputMinAmount: U256::from(900_000_000_000_000_000u128),
        };
        let signed = sign_uniswapx_order(&order, 1, &signer).await.unwrap();
        assert_eq!(signed.signature.len(), 65);
        assert_ne!(signed.signing_hash, B256::ZERO);
    }

    #[tokio::test]
    async fn sign_cow_roundtrip() {
        let signer: PrivateKeySigner =
            "0xac0974bec39a17e36ba4a6b4d238ff944bacb478cbed5efcae784d7bf4f2ff80"
                .parse()
                .unwrap();
        let order = GPv2Order {
            sellToken: Address::ZERO,
            buyToken: Address::ZERO,
            receiver: signer.address(),
            sellAmount: U256::from(1_000_000u64),
            buyAmount: U256::from(900_000u64),
            validTo: 1_700_000_000u32,
            appData: B256::ZERO,
            feeAmount: U256::ZERO,
            kind: *COW_ORDER_KIND_SELL,
            partiallyFillable: false,
            sellTokenBalance: *COW_BALANCE_ERC20,
            buyTokenBalance: *COW_BALANCE_ERC20,
        };
        let signed = sign_cow_order(&order, 1, &signer).await.unwrap();
        assert_eq!(signed.signature.len(), 65);
        assert_ne!(signed.signing_hash, B256::ZERO);
    }
}
