use iso_currency::Currency;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use validator::Validate;

use crate::models::money::{AmountError, to_minor_units};

#[derive(Deserialize, Validate)]
pub struct PaymentEvent {
    pub checkout_id: uuid::Uuid,
    pub payer_account_id: uuid::Uuid,
    #[validate(length(min = 1, max = 100))]
    pub payment_orders_list: Vec<PaymentOrder>,
}

#[derive(Deserialize, Serialize, Validate)]
pub struct PaymentOrder {
    pub merchant_account_id: uuid::Uuid,
    pub currency: Currency,
    pub amount: Decimal,
}

#[derive(Debug, Serialize)]
pub struct ValidOrder {
    pub merchant_account_id: uuid::Uuid,
    pub currency: Currency,
    pub amount: i64,
}

#[derive(Debug)]
pub struct ValidPayment {
    pub checkout_id: uuid::Uuid,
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

    pub fn orders_as_json(&self) -> Vec<serde_json::Value> {
        self.orders
            .iter()
            .map(|o| {
                serde_json::json!({
                    "merchant_account_id": o.merchant_account_id,
                    "currency": o.currency.code(),
                    "amount": o.amount,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::Decimal;
    use std::str::FromStr;
    use uuid::Uuid;

    fn event(amount: &str, payer: Uuid, merchant: Uuid) -> PaymentEvent {
        PaymentEvent {
            checkout_id: Uuid::new_v4(),
            payer_account_id: payer,
            payment_orders_list: vec![PaymentOrder {
                merchant_account_id: merchant,
                currency: iso_currency::Currency::USD,
                amount: Decimal::from_str(amount).unwrap(),
            }],
        }
    }

    #[test]
    fn validates_and_converts_amount() {
        let payer = Uuid::new_v4();
        let merchant = Uuid::new_v4();
        let v = ValidPayment::try_from(event("10.50", payer, merchant)).unwrap();
        assert_eq!(v.orders[0].amount, 1050);
    }

    #[test]
    fn rejects_self_payment() {
        let id = Uuid::new_v4();
        let err = ValidPayment::try_from(event("1.00", id, id)).unwrap_err();
        assert!(matches!(err, PaymentRequestError::SelfPayment { .. }));
    }

    #[test]
    fn hash_is_stable() {
        let payer = Uuid::new_v4();
        let merchant = Uuid::new_v4();
        let checkout = Uuid::new_v4();
        let mk = || PaymentEvent {
            checkout_id: checkout,
            payer_account_id: payer,
            payment_orders_list: vec![PaymentOrder {
                merchant_account_id: merchant,
                currency: iso_currency::Currency::USD,
                amount: Decimal::from_str("1.00").unwrap(),
            }],
        };
        let a = ValidPayment::try_from(mk()).unwrap().request_hash();
        let b = ValidPayment::try_from(mk()).unwrap().request_hash();
        assert_eq!(a, b);
    }
}
