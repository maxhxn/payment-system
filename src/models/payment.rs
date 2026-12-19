use iso_currency::Currency;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use validator::Validate;

use crate::models::money::{AmountError, to_minor_units};

// incoming payload for POST
#[derive(Deserialize, Validate)]
pub struct PaymentEvent {
    pub checkout_id: uuid::Uuid, // used as idempotency check at POST endpoint
    pub payer_account_id: uuid::Uuid,

    #[validate(length(min = 1, max = 100))]
    pub payment_orders_list: Vec<PaymentOrder>,
}

// orders list structure
#[derive(Deserialize, Serialize, Validate)]
pub struct PaymentOrder {
    // uuid id generated for this will txn_id in ledger table for idempotency
    pub merchant_account_id: uuid::Uuid,
    pub currency: Currency,
    pub amount: Decimal,
}

// validated version of incoming structs

#[derive(Serialize)]
pub struct ValidOrder {
    pub merchant_account_id: uuid::Uuid,
    pub currency: Currency,
    pub amount: i64,
}

pub struct ValidPayment {
    pub checkout_id: uuid::Uuid, // used as idempotency check at POST endpoint
    pub payer_account_id: uuid::Uuid,
    pub orders: Vec<ValidOrder>,
}

#[derive(Debug, thiserror::Error)]
pub enum PaymentRequestError {
    #[error("order {index}: {source}")]
    Amount { index: usize, source: AmountError },
    #[error("order {index}: payer and merchant are the same account")]
    SelfPayment { index: usize },
}

impl TryFrom<PaymentEvent> for ValidPayment {
    type Error = PaymentRequestError;
    fn try_from(e: PaymentEvent) -> Result<Self, Self::Error> {
        let orders = e
            .payment_orders_list
            .into_iter()
            .enumerate()
            .map(|(idx, o)| {
                if o.merchant_account_id == e.payer_account_id {
                    return Err(PaymentRequestError::SelfPayment { index: idx });
                }
                let amount = to_minor_units(o.amount, o.currency)
                    .map_err(|source| PaymentRequestError::Amount { index: idx, source })?;
                Ok(ValidOrder {
                    merchant_account_id: o.merchant_account_id,
                    currency: o.currency,
                    amount,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;

        Ok(Self {
            checkout_id: e.checkout_id,
            payer_account_id: e.payer_account_id,
            orders,
        })
    }
}

impl ValidPayment {
    pub fn request_hash(&self) -> Vec<u8> {
        let mut orders: Vec<&ValidOrder> = self.orders.iter().collect();
        orders.sort_by_key(|o| (o.merchant_account_id, o.amount, o.currency.code()));

        let cannonical = serde_json::to_vec(&(self.checkout_id, self.payer_account_id, orders))
            .expect("plain data always serializes");

        Sha256::digest(cannonical).to_vec()
    }
}
