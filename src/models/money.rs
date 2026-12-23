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

#[allow(dead_code)]
pub fn from_minor_units(minor: i64, currency: Currency) -> Option<Decimal> {
    Some(Decimal::new(minor, u32::from(currency.exponent()?)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::Decimal;
    use std::str::FromStr;

    #[test]
    fn converts_usd_to_cents() {
        let v = to_minor_units(Decimal::from_str("12.34").unwrap(), Currency::USD).unwrap();
        assert_eq!(v, 1234);
    }

    #[test]
    fn rejects_too_many_decimals() {
        let err = to_minor_units(Decimal::from_str("1.001").unwrap(), Currency::USD).unwrap_err();
        assert!(matches!(err, AmountError::TooPrecise));
    }

    #[test]
    fn rejects_non_positive() {
        let err = to_minor_units(Decimal::from_str("0.00").unwrap(), Currency::USD).unwrap_err();
        assert!(matches!(err, AmountError::NotPositive));
    }
}
