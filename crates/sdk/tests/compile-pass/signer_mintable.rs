#![allow(unexpected_cfgs)]

use thruput_sdk::mintable::{AuthTokenPreimage, MintableType};
use thruput_sdk::signer::Signed;
use thruput_sdk::*;

#[contract_type]
pub struct TransferAuth {
    pub amount: u64,
}

#[contract_type]
pub struct Payment {
    pub memo: u32,
    pub auth: Signed<TransferAuth>,
}

type PaymentPreimage = <Payment as MintableType>::Preimage;
type TransferAuthPreimage = <TransferAuth as MintableType>::Preimage;

fn main() {
    // The smallest and largest nonempty tuples supported by XDR.
    fn assert_mintable<T: Mintable<Preimage = T>>(_: T) {}
    assert_mintable((1,));
    assert_mintable((1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16));

    let preimage = AuthTokenPreimage {
        consumer: ContractAddress::default(),
        data: PaymentPreimage {
            memo: 42,
            auth: AuthTokenPreimage {
                consumer: ContractAddress::default(),
                data: TransferAuthPreimage { amount: 100 },
            },
        },
    };

    let _node =
        thruput_sdk::mintable::build_auth_token_node::<Payment>(preimage);
}
