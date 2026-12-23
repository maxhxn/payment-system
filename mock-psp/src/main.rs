mod store;

use std::{
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
};
use tokio::{net::TcpListener, sync::RwLock, time::sleep};
use uuid::Uuid;

use store::{
    CreateSessionRequest, CreateSessionResponse, PspSession, WebhookPayload, decide_outcome,
    find_by_reference, new_session,
};

#[derive(Clone)]
struct AppState {
    inner: Arc<Inner>,
}

struct Inner {
    sessions: RwLock<HashMap<Uuid, PspSession>>,
    http: reqwest::Client,
    metrics: Metrics,
    min_latency_ms: u64,
    max_latency_ms: u64,
    fail_rate_percent: u8,
}

#[derive(Default)]
struct Metrics {
    sessions_created: AtomicU64,
    webhooks_sent: AtomicU64,
    webhooks_failed: AtomicU64,
    success_count: AtomicU64,
    failure_count: AtomicU64,
}

#[derive(serde::Serialize)]
struct HealthResponse {
    service: &'static str,
    status: &'static str,
}

#[derive(serde::Serialize)]
struct MetricsResponse {
    sessions_created: u64,
    webhooks_sent: u64,
    webhooks_failed: u64,
    success_count: u64,
    failure_count: u64,
    in_memory_sessions: usize,
}

use std::collections::HashMap;

fn env_u64(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}
fn env_u8(name: &str, default: u8) -> u8 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn jitter_ms(min: u64, max: u64, seed: u128) -> u64 {
    let max = max.max(min);
    let span = (max - min).max(1);
    min + (seed as u64) % span
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "mock_psp=info".into()),
        )
        .with_target(false)
        .compact()
        .init();

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8081);
    let host = std::env::var("HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
    let state = AppState {
        inner: Arc::new(Inner {
            sessions: RwLock::new(HashMap::new()),
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(10))
                .build()
                .expect("http client"),
            metrics: Metrics::default(),
            min_latency_ms: env_u64("PSP_MIN_LATENCY_MS", 200),
            max_latency_ms: env_u64("PSP_MAX_LATENCY_MS", 1500),
            fail_rate_percent: env_u8("PSP_FAIL_RATE_PERCENT", 15),
        }),
    };

    let app = Router::new()
        .route("/health", get(health))
        .route("/metrics", get(metrics))
        .route("/psp/v1/sessions", post(create_session))
        .route("/psp/v1/sessions/:psp_reference", get(get_session))
        .with_state(state);

    let addr: SocketAddr = format!("{}:{}", host, port).parse().expect("valid addr");
    let listener = TcpListener::bind(addr).await.expect("bind");
    tracing::info!(%addr, "mock psp started");
    axum::serve(listener, app).await.expect("server");
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        service: "mock-psp",
        status: "ok",
    })
}

async fn metrics(State(state): State<AppState>) -> Json<MetricsResponse> {
    Json(MetricsResponse {
        sessions_created: state.inner.metrics.sessions_created.load(Ordering::Relaxed),
        webhooks_sent: state.inner.metrics.webhooks_sent.load(Ordering::Relaxed),
        webhooks_failed: state.inner.metrics.webhooks_failed.load(Ordering::Relaxed),
        success_count: state.inner.metrics.success_count.load(Ordering::Relaxed),
        failure_count: state.inner.metrics.failure_count.load(Ordering::Relaxed),
        in_memory_sessions: state.inner.sessions.read().await.len(),
    })
}

async fn create_session(
    State(state): State<AppState>,
    Json(req): Json<CreateSessionRequest>,
) -> (StatusCode, Json<CreateSessionResponse>) {
    let session = new_session(&req);
    let response = CreateSessionResponse {
        psp_reference: session.psp_reference.clone(),
        status: session.status.clone(),
        redirect_url: session.redirect_url.clone(),
    };
    state
        .inner
        .sessions
        .write()
        .await
        .insert(req.order_id, session);
    state
        .inner
        .metrics
        .sessions_created
        .fetch_add(1, Ordering::Relaxed);
    tracing::info!(order_id = %req.order_id, psp_reference = %response.psp_reference, "session created");

    let worker_state = state.clone();
    let order_id = req.order_id;
    let psp_reference = response.psp_reference.clone();
    tokio::spawn(async move { process_payment(worker_state, order_id, psp_reference).await });

    (StatusCode::CREATED, Json(response))
}

async fn get_session(
    State(state): State<AppState>,
    Path(psp_reference): Path<String>,
) -> Result<Json<PspSession>, StatusCode> {
    let sessions = state.inner.sessions.read().await;
    find_by_reference(&sessions, &psp_reference)
        .cloned()
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

async fn process_payment(state: AppState, order_id: Uuid, psp_reference: String) {
    let delay = jitter_ms(
        state.inner.min_latency_ms,
        state.inner.max_latency_ms,
        Uuid::new_v4().as_u128(),
    );
    sleep(Duration::from_millis(delay)).await;

    let (status, failure_reason, callback_url) = {
        let mut sessions = state.inner.sessions.write().await;
        let Some(session) = sessions.get_mut(&order_id) else {
            return;
        };
        let roll = (Uuid::new_v4().as_u128() % 100) as u8;
        let (s, reason) = decide_outcome(session.amount, roll, state.inner.fail_rate_percent);
        session.status = s.to_string();
        session.failure_reason = reason.clone();
        if s == "success" {
            state
                .inner
                .metrics
                .success_count
                .fetch_add(1, Ordering::Relaxed);
        } else {
            state
                .inner
                .metrics
                .failure_count
                .fetch_add(1, Ordering::Relaxed);
        }
        (s.to_string(), reason, session.callback_url.clone())
    };

    let payload = WebhookPayload {
        order_id,
        checkout_id: {
            let sessions = state.inner.sessions.read().await;
            let Some(s) = sessions.get(&order_id) else {
                return;
            };
            s.checkout_id
        },
        status: status.clone(),
        psp_reference,
        failure_reason,
    };

    for attempt in 1..=5 {
        match state
            .inner
            .http
            .post(&callback_url)
            .json(&payload)
            .send()
            .await
        {
            Ok(r) if r.status().is_success() => {
                state
                    .inner
                    .metrics
                    .webhooks_sent
                    .fetch_add(1, Ordering::Relaxed);
                tracing::info!(order_id = %order_id, status = %status, attempt, "webhook delivered");
                return;
            }
            Ok(r) => {
                tracing::warn!(order_id = %order_id, attempt, status = %r.status(), "webhook delivery failed")
            }
            Err(e) => {
                tracing::warn!(order_id = %order_id, attempt, error = %e, "webhook delivery error")
            }
        }
        sleep(Duration::from_millis(200 * attempt)).await;
    }
    state
        .inner
        .metrics
        .webhooks_failed
        .fetch_add(1, Ordering::Relaxed);
    tracing::error!(order_id = %order_id, "webhook delivery exhausted retries");
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt;

    fn test_state() -> AppState {
        AppState {
            inner: Arc::new(Inner {
                sessions: RwLock::new(HashMap::new()),
                http: reqwest::Client::new(),
                metrics: Metrics::default(),
                min_latency_ms: 0,
                max_latency_ms: 0,
                fail_rate_percent: 0,
            }),
        }
    }

    fn router(state: AppState) -> Router {
        Router::new()
            .route("/health", get(health))
            .route("/metrics", get(metrics))
            .route("/psp/v1/sessions", post(create_session))
            .route("/psp/v1/sessions/:psp_reference", get(get_session))
            .with_state(state)
    }

    #[tokio::test]
    async fn health_and_metrics_ok() {
        let app = router(test_state());
        for uri in ["/health", "/metrics"] {
            let res = app
                .clone()
                .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(res.status(), StatusCode::OK);
        }
    }

    #[tokio::test]
    async fn session_lifecycle() {
        let state = test_state();
        let app = router(state.clone());
        let req = CreateSessionRequest {
            order_id: Uuid::new_v4(),
            checkout_id: Uuid::new_v4(),
            payer_account_id: Uuid::new_v4(),
            merchant_account_id: Uuid::new_v4(),
            amount: 1000,
            currency: "USD".into(),
            callback_url: "http://127.0.0.1:1/webhooks/psp".into(),
        };
        let body = serde_json::to_string(&req).unwrap();
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/psp/v1/sessions")
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);
        let bytes = axum::body::to_bytes(res.into_body(), 1024).await.unwrap();
        let created: CreateSessionResponse = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(created.status, "pending");
        assert_eq!(state.inner.sessions.read().await.len(), 1);

        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/psp/v1/sessions/{}", created.psp_reference))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn unknown_session_not_found() {
        let res = router(test_state())
            .oneshot(
                Request::builder()
                    .uri("/psp/v1/sessions/psp_missing")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
    }
}
