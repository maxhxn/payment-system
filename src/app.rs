use std::io::Result;

use axum::{Json, Router, routing::get, serve};
use serde::Serialize;
use tokio::net::TcpListener;

#[derive(Serialize)]
struct HealthCheckResponse {
    service: String,
    api_version: String,
    status: String,
}

async fn healthcheck() -> Json<HealthCheckResponse> {
    Json(HealthCheckResponse {
        service: String::from("Payment System").to_string(),
        api_version: String::from("1.0").to_string(),
        status: String::from("Server is up and running").to_string(),
    })
}

fn router() -> Router {
    Router::new().route("/ps/v1/health", get(healthcheck))
}

pub async fn start_server() -> Result<()> {
    let listener = TcpListener::bind("0.0.0.0:3000").await?;
    serve(listener, router()).await?;
    Ok(())
}
