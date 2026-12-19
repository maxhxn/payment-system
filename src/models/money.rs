use iso_currency::Currency;
use rust_decimal::{Decimal, prelude::ToPrimitive};

#[derive(Debug, thiserror::Error)]
pub enum AmountError {
    #[error("currency has no minor unit")]
    NoMinorUnit,
    #[error("too many decimal places for this currency")]
    TooPrecise,
    #[error("amount must be positive")]
    NotPositive,
    #[error("amount out of range")]
    Overflow,
}

pub fn to_minor_units(amount: Decimal, currency: Currency) -> Result<i64, AmountError> {
    let exp = u32::from(currency.exponent().ok_or(AmountError::NoMinorUnit)?);

    if amount <= Decimal::ZERO {
        return Err(AmountError::NotPositive);
    }
    if amount.normalize().scale() > exp {
        return Err(AmountError::TooPrecise);
    }
    amount
        .checked_mul(Decimal::new(10_i64.pow(exp), 0))
        .and_then(|d| d.to_i64())
        .ok_or(AmountError::Overflow)
}

pub fn from_minor_units(minor: i64, currency: Currency) -> Option<Decimal> {
    Some(Decimal::new(minor, u32::from(currency.exponent()?)))
}
