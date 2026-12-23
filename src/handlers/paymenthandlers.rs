use std::{sync::atomic::Ordering, time::Instant};

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use validator::Validate;

use crate::{
    handlers::error::ApiError,
    ledger::ops::post_txn,
    models::{
        ledger::LedgerEntry,
        payment::{PaymentEvent, ValidPayment},
    },
    repositories::payments as repo,
    state::AppState,
};

#[derive(Serialize)]
pub struct OrderResponse {
    pub order_id: Uuid,
    pub merchant_account_id: Uuid,
    pub amount: i64,
    pub currency: String,
    pub status: String,
    pub redirect_url: Option<String>,
}

#[derive(Serialize)]
pub struct PaymentEventResponse {
    pub event_id: Uuid,
    pub checkout_id: Uuid,
    pub status: String,
    pub orders: Vec<OrderResponse>,
}

#[derive(Serialize)]
struct PspSessionRequest {
    order_id: Uuid,
    checkout_id: Uuid,
    payer_account_id: Uuid,
    merchant_account_id: Uuid,
    amount: i64,
    currency: String,
    callback_url: String,
}

#[derive(Deserialize)]
struct PspSessionResponse {
    psp_reference: String,
    redirect_url: String,
}

#[derive(Deserialize)]
pub struct PspWebhookPayload {
    pub order_id: Uuid,
    pub checkout_id: Uuid,
    pub status: String,
    pub psp_reference: String,
    pub failure_reason: Option<String>,
}

fn to_response(o: repo::OrderRow) -> OrderResponse {
    OrderResponse {
        order_id: o.id,
        merchant_account_id: o.merchant_account_id,
        amount: o.amount,
        currency: o.currency,
        status: o.status,
        redirect_url: o.redirect_url,
    }
}

pub async fn new_payment_event(
    State(state): State<AppState>,
    Json(payload): Json<PaymentEvent>,
) -> Result<(StatusCode, Json<PaymentEventResponse>), ApiError> {
    let started = Instant::now();
    state
        .metrics()
        .payment_create_total
        .fetch_add(1, Ordering::Relaxed);
    let result = create_event(&state, payload).await;
    match &result {
        Ok((status, body)) => tracing::info!(
            checkout_id = %body.checkout_id,
            status = %status.as_u16(),
            elapsed_ms = %started.elapsed().as_millis(),
            "payment event processed"
        ),
        Err(e) => {
            state
                .metrics()
                .payment_create_failures_total
                .fetch_add(1, Ordering::Relaxed);
            tracing::warn!(error = ?e, "payment event failed");
        }
    }
    result
}

async fn create_event(
    state: &AppState,
    payload: PaymentEvent,
) -> Result<(StatusCode, Json<PaymentEventResponse>), ApiError> {
    payload
        .validate()
        .map_err(|e| ApiError::BadRequest(e.to_string()))?;
    let valid = ValidPayment::try_from(payload)?;
    let request_hash = valid.request_hash();

    let mut tx = state.db().begin().await?;
    repo::ensure_account(&mut tx, valid.payer_account_id, "user", "USD", 1_000_000).await?;
    for o in &valid.orders {
        repo::ensure_account(
            &mut tx,
            o.merchant_account_id,
            "merchant",
            o.currency.code(),
            0,
        )
        .await?;
    }

    let (event_id, created_new) =
        match repo::find_event_by_checkout(&mut tx, valid.checkout_id).await? {
            Some((id, hash)) if hash == request_hash => (id, false),
            Some(_) => {
                return Err(ApiError::Conflict(
                    "checkout_id already used with a different payload".into(),
                ));
            }
            None => {
                let id = Uuid::new_v4();
                repo::insert_event(&mut tx, id, &valid, &request_hash).await?;
                (id, true)
            }
        };

    let mut orders = Vec::new();
    if created_new {
        for o in &valid.orders {
            let order = repo::NewOrder {
                id: Uuid::new_v4(),
                merchant_account_id: o.merchant_account_id,
                amount: o.amount,
                currency: o.currency.code().to_string(),
            };
            repo::insert_order(&mut tx, &order, event_id).await?;
            orders.push(order);
        }
        tx.commit().await?;
    } else {
        tx.commit().await?;
        let rows = repo::list_orders(state.db(), event_id).await?;
        return Ok((
            StatusCode::OK,
            Json(PaymentEventResponse {
                event_id,
                checkout_id: valid.checkout_id,
                status: "existing".to_string(),
                orders: rows.into_iter().map(to_response).collect(),
            }),
        ));
    }

    let mut response_orders = Vec::with_capacity(orders.len());
    for order in orders {
        let req = PspSessionRequest {
            order_id: order.id,
            checkout_id: valid.checkout_id,
            payer_account_id: valid.payer_account_id,
            merchant_account_id: order.merchant_account_id,
            amount: order.amount,
            currency: order.currency.clone(),
            callback_url: state.psp().webhook_callback_url.clone(),
        };
        let res = state
            .http()
            .post(format!("{}/psp/v1/sessions", state.psp().base_url))
            .json(&req)
            .send()
            .await;

        let (status, redirect_url) = match res {
            Ok(resp) if resp.status().is_success() => {
                let session: PspSessionResponse = resp
                    .json()
                    .await
                    .map_err(|e| ApiError::Internal(format!("invalid psp response: {e}")))?;
                repo::mark_pending(
                    state.db(),
                    order.id,
                    &session.redirect_url,
                    &session.psp_reference,
                )
                .await?;
                ("pending", Some(session.redirect_url))
            }
            Ok(resp) => {
                let body = resp.text().await.unwrap_or_default();
                let reason = format!("psp session creation failed: {body}");
                repo::mark_failed(state.db(), order.id, &reason, None).await?;
                ("failed", None)
            }
            Err(e) => {
                repo::mark_failed(state.db(), order.id, &format!("psp unavailable: {e}"), None)
                    .await?;
                ("failed", None)
            }
        };
        response_orders.push(OrderResponse {
            order_id: order.id,
            merchant_account_id: order.merchant_account_id,
            amount: order.amount,
            currency: order.currency,
            status: status.to_string(),
            redirect_url,
        });
    }

    Ok((
        StatusCode::CREATED,
        Json(PaymentEventResponse {
            event_id,
            checkout_id: valid.checkout_id,
            status: "created".to_string(),
            orders: response_orders,
        }),
    ))
}

pub async fn payment_status(
    State(state): State<AppState>,
    Path(order_id): Path<Uuid>,
) -> Result<Json<OrderResponse>, ApiError> {
    let row = repo::get_order(state.db(), order_id)
        .await?
        .ok_or_else(|| ApiError::NotFound("order not found".into()))?;
    Ok(Json(to_response(row)))
}

pub async fn psp_webhook(
    State(state): State<AppState>,
    Json(payload): Json<PspWebhookPayload>,
) -> Result<StatusCode, ApiError> {
    state
        .metrics()
        .webhook_total
        .fetch_add(1, Ordering::Relaxed);
    let result = handle_webhook(&state, &payload).await;
    if result.is_err() {
        state
            .metrics()
            .webhook_failures_total
            .fetch_add(1, Ordering::Relaxed);
    } else {
        tracing::info!(order_id = %payload.order_id, status = %payload.status, "psp webhook handled");
    }
    result
}

async fn handle_webhook(
    state: &AppState,
    payload: &PspWebhookPayload,
) -> Result<StatusCode, ApiError> {
    let order = repo::get_order_for_webhook(state.db(), payload.order_id, payload.checkout_id)
        .await?
        .ok_or_else(|| ApiError::NotFound("order not found".into()))?;

    if order.status == "success" || order.status == "failed" {
        return Ok(StatusCode::OK);
    }

    match payload.status.as_str() {
        "success" => {
            let currency = order
                .currency
                .parse::<iso_currency::Currency>()
                .map_err(|_| ApiError::Internal("invalid currency stored".into()))?;
            let entry = LedgerEntry {
                transaction_id: payload.order_id,
                payer_account_id: order.payer_account_id,
                merchant_account_id: order.merchant_account_id,
                amount: order.amount,
                currency,
            };
            match post_txn(state.db(), &entry).await {
                Ok(()) => {
                    repo::mark_success(state.db(), payload.order_id, &payload.psp_reference).await?
                }
                Err(e) => {
                    repo::mark_failed(
                        state.db(),
                        payload.order_id,
                        &format!("ledger posting failed: {e}"),
                        Some(&payload.psp_reference),
                    )
                    .await?
                }
            }
        }
        "failed" => {
            let reason = payload
                .failure_reason
                .as_deref()
                .unwrap_or("payment failed");
            repo::mark_failed(
                state.db(),
                payload.order_id,
                reason,
                Some(&payload.psp_reference),
            )
            .await?;
        }
        "pending" => {
            sqlx::query(
                "UPDATE payment_orders SET status = 'pending'::order_state, psp_reference = $2, updated_at = now() WHERE id = $1",
            )
            .bind(payload.order_id)
            .bind(&payload.psp_reference)
            .execute(state.db())
            .await?;
        }
        other => return Err(ApiError::BadRequest(format!("unknown status: {other}"))),
    }
    Ok(StatusCode::OK)
}
