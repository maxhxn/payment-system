use sqlx::PgPool;

use crate::config::configurations::PspConfig;

#[derive(Default)]
pub struct Metrics {
    pub http_requests_total: std::sync::atomic::AtomicU64,
    pub http_request_errors_total: std::sync::atomic::AtomicU64,
    pub payment_create_total: std::sync::atomic::AtomicU64,
    pub payment_create_failures_total: std::sync::atomic::AtomicU64,
    pub webhook_total: std::sync::atomic::AtomicU64,
    pub webhook_failures_total: std::sync::atomic::AtomicU64,
}

impl Metrics {
    pub fn snapshot(&self) -> MetricsSnapshot {
        use std::sync::atomic::Ordering::Relaxed;
        MetricsSnapshot {
            http_requests_total: self.http_requests_total.load(Relaxed),
            http_request_errors_total: self.http_request_errors_total.load(Relaxed),
            payment_create_total: self.payment_create_total.load(Relaxed),
            payment_create_failures_total: self.payment_create_failures_total.load(Relaxed),
            webhook_total: self.webhook_total.load(Relaxed),
            webhook_failures_total: self.webhook_failures_total.load(Relaxed),
        }
    }
}

#[derive(serde::Serialize)]
pub struct MetricsSnapshot {
    pub http_requests_total: u64,
    pub http_request_errors_total: u64,
    pub payment_create_total: u64,
    pub payment_create_failures_total: u64,
    pub webhook_total: u64,
    pub webhook_failures_total: u64,
}

#[derive(Clone)]
pub struct AppState {
    pub inner: std::sync::Arc<AppStateInner>,
}

pub struct AppStateInner {
    pub db: PgPool,
    pub psp: PspConfig,
    pub http: reqwest::Client,
    pub metrics: Metrics,
}

impl AppState {
    pub fn new(db: PgPool, _base_url: String, psp: PspConfig) -> Self {
        Self {
            inner: std::sync::Arc::new(AppStateInner {
                db,
                psp,
                http: reqwest::Client::builder()
                    .timeout(std::time::Duration::from_secs(10))
                    .build()
                    .expect("http client"),
                metrics: Metrics::default(),
            }),
        }
    }

    pub fn db(&self) -> &PgPool {
        &self.inner.db
    }
    pub fn psp(&self) -> &PspConfig {
        &self.inner.psp
    }
    pub fn http(&self) -> &reqwest::Client {
        &self.inner.http
    }
    pub fn metrics(&self) -> &Metrics {
        &self.inner.metrics
    }
}
