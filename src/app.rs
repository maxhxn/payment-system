use std::{io::Result, time::Instant};

use axum::{
    Json, Router,
    extract::{MatchedPath, Request, State},
    middleware::{self, Next},
    response::IntoResponse,
    routing::{get, post},
    serve,
};
use serde::Serialize;
use tokio::net::TcpListener;

use crate::{
    config::configurations::SystemConfig,
    database::db::establish_connection,
    handlers::paymenthandlers,
    ledger::worker::ledger_worker,
    shutdown,
    state::{AppState, MetricsSnapshot},
};

#[derive(Serialize)]
struct HealthCheckResponse {
    service: String,
    api_version: String,
    status: String,
}

async fn healthcheck() -> Json<HealthCheckResponse> {
    Json(HealthCheckResponse {
        service: "Payment System".to_string(),
        api_version: "1.0".to_string(),
        status: "ok".to_string(),
    })
}

async fn metrics(State(state): State<AppState>) -> Json<MetricsSnapshot> {
    Json(state.metrics().snapshot())
}

async fn trace_requests(req: Request, next: Next) -> impl IntoResponse {
    let method = req.method().clone();
    let path = req
        .extensions()
        .get::<MatchedPath>()
        .map(|p| p.as_str().to_string())
        .unwrap_or_else(|| req.uri().path().to_string());
    let start = Instant::now();
    let response = next.run(req).await;
    let status = response.status().as_u16();
    tracing::info!(method = %method, path = %path, status = status, elapsed_ms = %start.elapsed().as_millis(), "request");
    response
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/ps/v1/health", get(healthcheck))
        .route("/ps/v1/metrics", get(metrics))
        .route("/ps/v1/payments", post(paymenthandlers::new_payment_event))
        .route(
            "/ps/v1/orders/:order_id",
            get(paymenthandlers::payment_status),
        )
        .route("/webhooks/psp", post(paymenthandlers::psp_webhook))
        .layer(middleware::from_fn(trace_requests))
        .with_state(state)
}

pub async fn start_server(configs: SystemConfig) -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "payment_system=info".into()),
        )
        .with_target(false)
        .compact()
        .init();

    let pool = establish_connection(configs.database.db_url.clone())
        .await
        .unwrap();
    let worker = tokio::spawn(ledger_worker(pool.clone()));
    let app_state = AppState::new(pool, configs.server.base_url.clone(), configs.psp.clone());

    let listener =
        TcpListener::bind(format!("{}:{}", configs.server.host, configs.server.port)).await?;
    tracing::info!(addr = %configs.server.base_url, "server started");

    serve(listener, router(app_state))
        .with_graceful_shutdown(shutdown::shutdown_signal())
        .await?;

    worker.abort();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::configurations::PspConfig;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    fn test_state() -> AppState {
        AppState::new(
            sqlx::postgres::PgPoolOptions::new()
                .connect_lazy("postgres://u:p@localhost/db")
                .unwrap(),
            "http://localhost".into(),
            PspConfig {
                base_url: "http://localhost:8081".into(),
                webhook_callback_url: "http://localhost:8080/webhooks/psp".into(),
                webhook_secret: "test".into(),
            },
        )
    }

    #[tokio::test]
    async fn healthcheck_ok() {
        let res = router(test_state())
            .oneshot(
                Request::builder()
                    .uri("/ps/v1/health")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn invalid_payload_is_rejected() {
        let res = router(test_state())
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/webhooks/psp")
                    .header("content-type", "application/json")
                    .body(axum::body::Body::from(r#"{"status":"weird"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::UNPROCESSABLE_ENTITY);
    }

    #[tokio::test]
    async fn metrics_endpoint_ok() {
        let res = router(test_state())
            .oneshot(
                Request::builder()
                    .uri("/ps/v1/metrics")
                    .body(axum::body::Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
    }
}
