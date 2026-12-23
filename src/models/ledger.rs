use iso_currency::Currency;

#[derive(Clone)]
pub struct LedgerEntry {
    pub transaction_id: uuid::Uuid,
    pub payer_account_id: uuid::Uuid,
    pub merchant_account_id: uuid::Uuid,
    pub amount: i64,
    pub currency: Currency,
}
