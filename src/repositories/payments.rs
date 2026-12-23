use sqlx::{Postgres, Row, Transaction};
use uuid::Uuid;

use crate::{handlers::error::ApiError, models::payment::ValidPayment};

pub struct NewOrder {
    pub id: Uuid,
    pub merchant_account_id: Uuid,
    pub amount: i64,
    pub currency: String,
}

pub struct OrderRow {
    pub id: Uuid,
    pub merchant_account_id: Uuid,
    pub amount: i64,
    pub currency: String,
    pub status: String,
    pub redirect_url: Option<String>,
}

pub async fn ensure_account(
    tx: &mut Transaction<'_, Postgres>,
    account_id: Uuid,
    account_type: &str,
    currency: &str,
    initial_balance: i64,
) -> Result<(), ApiError> {
    let row = sqlx::query("SELECT currency::text as currency FROM accounts WHERE id = $1")
        .bind(account_id)
        .fetch_optional(&mut **tx)
        .await?;
    if let Some(row) = row {
        let existing_currency: String = row.get("currency");
        if existing_currency != currency {
            return Err(ApiError::BadRequest(format!(
                "account {} currency mismatch: {} vs {}",
                account_id, existing_currency, currency
            )));
        }
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO accounts (id, account_type, currency, balance)
         VALUES ($1, $2::account_type_enum, $3, $4)
         ON CONFLICT (id) DO NOTHING",
    )
    .bind(account_id)
    .bind(account_type)
    .bind(currency)
    .bind(initial_balance)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn find_event_by_checkout(
    tx: &mut Transaction<'_, Postgres>,
    checkout_id: Uuid,
) -> Result<Option<(Uuid, Vec<u8>)>, ApiError> {
    let row = sqlx::query("SELECT id, request_hash FROM payment_events WHERE checkout_id = $1")
        .bind(checkout_id)
        .fetch_optional(&mut **tx)
        .await?;
    Ok(row.map(|r| (r.get("id"), r.get("request_hash"))))
}

pub async fn insert_event(
    tx: &mut Transaction<'_, Postgres>,
    event_id: Uuid,
    valid: &ValidPayment,
    request_hash: &[u8],
) -> Result<(), ApiError> {
    let payload_json = serde_json::to_value(valid.orders_as_json())
        .map_err(|e| ApiError::Internal(e.to_string()))?;
    sqlx::query(
        "INSERT INTO payment_events (id, checkout_id, payer_account_id, request_hash, payload)
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(event_id)
    .bind(valid.checkout_id)
    .bind(valid.payer_account_id)
    .bind(request_hash)
    .bind(&payload_json)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn insert_order(
    tx: &mut Transaction<'_, Postgres>,
    order: &NewOrder,
    event_id: Uuid,
) -> Result<(), ApiError> {
    sqlx::query(
        "INSERT INTO payment_orders (id, event_id, merchant_account_id, amount, currency, status)
         VALUES ($1, $2, $3, $4, $5, 'not_started'::order_state)",
    )
    .bind(order.id)
    .bind(event_id)
    .bind(order.merchant_account_id)
    .bind(order.amount)
    .bind(&order.currency)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn list_orders(db: &sqlx::PgPool, event_id: Uuid) -> Result<Vec<OrderRow>, ApiError> {
    let rows = sqlx::query(
        "SELECT id, merchant_account_id, amount, currency::text as currency, status::text as status, redirect_url
         FROM payment_orders WHERE event_id = $1 ORDER BY created_at ASC",
    )
    .bind(event_id)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| OrderRow {
            id: r.get("id"),
            merchant_account_id: r.get("merchant_account_id"),
            amount: r.get("amount"),
            currency: r.get("currency"),
            status: r.get("status"),
            redirect_url: r.get("redirect_url"),
        })
        .collect())
}

pub async fn get_order(db: &sqlx::PgPool, order_id: Uuid) -> Result<Option<OrderRow>, ApiError> {
    let row = sqlx::query(
        "SELECT id, merchant_account_id, amount, currency::text as currency, status::text as status, redirect_url
         FROM payment_orders WHERE id = $1",
    )
    .bind(order_id)
    .fetch_optional(db)
    .await?;
    Ok(row.map(|r| OrderRow {
        id: r.get("id"),
        merchant_account_id: r.get("merchant_account_id"),
        amount: r.get("amount"),
        currency: r.get("currency"),
        status: r.get("status"),
        redirect_url: r.get("redirect_url"),
    }))
}

pub async fn mark_pending(
    db: &sqlx::PgPool,
    order_id: Uuid,
    redirect: &str,
    psp_ref: &str,
) -> Result<(), ApiError> {
    sqlx::query(
        "UPDATE payment_orders SET status = 'pending'::order_state, redirect_url = $2, psp_reference = $3, updated_at = now() WHERE id = $1",
    )
    .bind(order_id).bind(redirect).bind(psp_ref).execute(db).await?;
    Ok(())
}

pub async fn mark_failed(
    db: &sqlx::PgPool,
    order_id: Uuid,
    reason: &str,
    psp_ref: Option<&str>,
) -> Result<(), ApiError> {
    sqlx::query(
        "UPDATE payment_orders SET status = 'failed'::order_state, psp_reference = $2, failure_reason = $3, updated_at = now() WHERE id = $1",
    )
    .bind(order_id).bind(psp_ref).bind(reason).execute(db).await?;
    Ok(())
}

pub async fn mark_success(
    db: &sqlx::PgPool,
    order_id: Uuid,
    psp_ref: &str,
) -> Result<(), ApiError> {
    sqlx::query(
        "UPDATE payment_orders SET status = 'success'::order_state, psp_reference = $2, failure_reason = NULL, updated_at = now() WHERE id = $1",
    )
    .bind(order_id).bind(psp_ref).execute(db).await?;
    Ok(())
}

pub struct WebhookOrder {
    pub status: String,
    pub amount: i64,
    pub currency: String,
    pub merchant_account_id: Uuid,
    pub payer_account_id: Uuid,
}

pub async fn get_order_for_webhook(
    db: &sqlx::PgPool,
    order_id: Uuid,
    checkout_id: Uuid,
) -> Result<Option<WebhookOrder>, ApiError> {
    let row = sqlx::query(
        "SELECT o.status::text as status, o.amount, o.currency::text as currency, o.merchant_account_id, e.payer_account_id
         FROM payment_orders o JOIN payment_events e ON e.id = o.event_id
         WHERE o.id = $1 AND e.checkout_id = $2",
    )
    .bind(order_id).bind(checkout_id).fetch_optional(db).await?;
    Ok(row.map(|r| WebhookOrder {
        status: r.get("status"),
        amount: r.get("amount"),
        currency: r.get("currency"),
        merchant_account_id: r.get("merchant_account_id"),
        payer_account_id: r.get("payer_account_id"),
    }))
}
