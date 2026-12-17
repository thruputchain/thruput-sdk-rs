//! This wallet verifies signed permit requests against the current owner key
//! and mints grants for the requested token contract.

#![cfg_attr(not(feature = "dev"), no_std)]

thruput_sdk::declare_mock_contract!();

use thruput_sdk::mintable::{AuthTokenPreimage, MintableType};
use thruput_sdk::signer::{AnyOf, Signed};
use thruput_sdk::storage::Value;
use thruput_sdk::types::transaction::Uniquifier;
use thruput_sdk::types::{Ed25519PublicKey, Ed25519Signature};
use thruput_sdk::*;
use thruput_signed_op::{Operation, SignedOp, SignedOpReplayCache};
use thruput_token_permit_if::{
    DeleteAllowanceGrant, DeleteAllowanceRequest, PermitGrant, PermitRequest,
};

/// What goes into a grant mint: `#[contract_type]` generates a preimage mirror
/// of every mintable type, and these name them.
type PermitGrantPreimage = <PermitGrant as MintableType>::Preimage;
type DeleteAllowanceGrantPreimage =
    <DeleteAllowanceGrant as MintableType>::Preimage;

/// The owner signs this request to select the grant. Adding a variant
/// changes `TYPE_DEF` and invalidates outstanding signatures.
#[contract_type]
pub enum WalletRequest {
    /// Mint a [`PermitGrant`]: a transfer or allowance of up to `amount`.
    Permit(PermitRequest) = 0,
    /// Mint a [`DeleteAllowanceGrant`] revoking the spender's allowance.
    DeleteAllowance(DeleteAllowanceRequest) = 1,
}

/// Wallet errors. Signature verification failures use
/// [`SignedOpError`](thruput_signed_op::SignedOpError).
#[contract_exception]
#[non_exhaustive]
#[cfg_attr(feature = "dev", derive(thiserror::Error))]
pub enum WalletError {
    #[cfg_attr(feature = "dev", error("Wallet already initialized"))]
    AlreadyInitialized = 1,
    /// `rotate_owner` called by anyone other than the administrator.
    #[cfg_attr(
        feature = "dev",
        error("Caller is not the wallet administrator")
    )]
    NotAdministrator = 2,
}

#[thruput_sdk::storage]
pub struct PermitWallet {
    /// Who may rotate the owner key. A wallet with richer governance would put
    /// a multisig or a timelock here; the point is only that rotation is not
    /// open.
    administrator: Value<ContractAddress>,
    owner: Value<Ed25519PublicKey>,
    replay: SignedOpReplayCache,
}

#[contract(client = PermitWalletClient, throws = WalletError)]
impl PermitWallet {
    /// Set the key this wallet accepts and the address allowed to change it.
    /// Throws [`WalletError::AlreadyInitialized`] if called more than once.
    pub fn initialize(
        &mut self,
        administrator: &ContractAddress,
        owner: &Ed25519PublicKey,
    ) {
        if self.owner.try_get().none_if_missing().is_some() {
            throw(WalletError::AlreadyInitialized);
        }
        self.administrator.set(administrator);
        self.owner.set(owner);
    }

    /// Replace the accepted key. Throws [`WalletError::NotAdministrator`]
    /// unless the caller is the administrator.
    ///
    /// The wallet rejects permits signed by the previous key. Restoring that
    /// key makes its unused, unexpired permits valid again.
    pub fn rotate_owner(&mut self, new_owner: &Ed25519PublicKey) {
        if get_caller() != self.administrator.get() {
            throw(WalletError::NotAdministrator);
        }
        self.owner.set(new_owner);
    }

    /// The key this wallet currently accepts.
    pub fn owner(&self) -> Ed25519PublicKey {
        self.owner.get()
    }

    /// Drop a consumed uniquifier once its expiry has passed. Open to anyone:
    /// it can only remove entries for operations that could no longer execute.
    pub fn prune(&mut self, block_expiry_height: BlockHeight, nonce: u64) {
        self.replay.prune(&Uniquifier {
            block_expiry_height,
            nonce,
        });
    }
}

#[contract]
impl SignedOp for PermitWallet {
    type Request = WalletRequest;
    /// Each request mints one of these, so the spec lists both.
    type Grant = AnyOf<(PermitGrant, DeleteAllowanceGrant)>;

    fn execute_signed_op(
        &mut self,
        op: Operation<WalletRequest>,
        signature: &Ed25519Signature,
    ) -> Signed<Self::Grant> {
        // Expiry, replay, body decode and signature under the current owner
        // key, then the pair is consumed. A refusal throws and reverts the
        // frame, consuming nothing: a permit signed by a former key fails
        // as InvalidSignature while that key is not the owner, and is
        // honored again if the key is rotated back.
        let request = self.replay.consume(&op, signature, &self.owner.get());

        // The submitter carries the token to the Token in this same frame, so
        // it need not outlive the current block.
        let expiry = thruput_sdk::block::get_block_height();

        // `consumer` comes from the signed body, so the owner picks which
        // token may consume this grant. Taking it from `get_caller()` instead
        // would let whoever submits the operation point it at a different
        // Token the owner also holds.
        match request {
            WalletRequest::Permit(request) => {
                thruput_sdk::signer::mint_auth_token::<PermitGrant>(
                    expiry,
                    AuthTokenPreimage {
                        consumer: request.token,
                        data: PermitGrantPreimage {
                            spender: request.spender,
                            amount: request.amount,
                        },
                    },
                )
                .into_any_of()
            }
            WalletRequest::DeleteAllowance(request) => {
                thruput_sdk::signer::mint_auth_token::<DeleteAllowanceGrant>(
                    expiry,
                    AuthTokenPreimage {
                        consumer: request.token,
                        data: DeleteAllowanceGrantPreimage {
                            spender: request.spender,
                        },
                    },
                )
                .into_any_of()
            }
        }
    }
}
