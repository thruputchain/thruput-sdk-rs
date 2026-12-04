//! What the spec records for `SignedOp`'s associated types.
//!
//! The trait's method specs name `Self::Request` and `Self::Grant`, and an
//! impl's spec reads them through `<Impl as SignedOp>`, so each wallet's
//! spec records the types it chose. The interface's own spec, which
//! `export_interface_spec!` emits, knows no wallet and records `Opaque`.

use signed_op_wallet::{Allowance, GrantRequest, SignedOpWallet};
use thruput_sdk::__contract_spec::{
    ContractNamedTypeView, ContractSpecMethodView, ContractTypeName,
    ContractTypeRefSpec, ContractTypeView,
};
use thruput_sdk::signer::Opaque;
use thruput_signed_op::{Operation, SignedOp};

fn operation_of(arg: ContractTypeView<'static>) -> ContractTypeView<'static> {
    ContractTypeView::Named(ContractNamedTypeView {
        name: <Operation<Opaque> as ContractTypeName>::NAME,
        args: core::slice::from_ref(Box::leak(Box::new(arg))),
    })
}

fn execute_signed_op(
    methods: &[ContractSpecMethodView<'static>],
) -> ContractSpecMethodView<'static> {
    let [method] = methods else {
        panic!("SignedOp has one method");
    };
    assert_eq!(method.name, "execute_signed_op");
    *method
}

#[test]
fn a_wallet_spec_records_its_request_and_grant() {
    let method = execute_signed_op(
        <SignedOpWallet as SignedOp>::__THRUPUT_IFACE_METHODS,
    );
    assert_eq!(
        method.args[0].ty,
        operation_of(<GrantRequest as ContractTypeRefSpec>::INFO.ty)
    );
    assert_eq!(
        method.return_type,
        ContractTypeView::SignedToken(
            &<Allowance as ContractTypeRefSpec>::INFO.ty
        )
    );
}

#[test]
fn the_interface_spec_records_each_associated_type_as_opaque() {
    let method =
        execute_signed_op(thruput_signed_op::__THRUPUT_IFACE_METHODS_SignedOp);
    assert_eq!(method.args[0].ty, operation_of(ContractTypeView::Opaque));
    assert_eq!(
        method.return_type,
        ContractTypeView::SignedToken(&ContractTypeView::Opaque)
    );
}
