use std::io::Result;

use axum::{Json, Router, routing::get, serve};
use serde::Serialize;
use tokio::net::TcpListener;

use crate::{
    config::configurations::SystemConfig, database::db::establish_connection,
    ledger::worker::ledger_worker, shutdown, state::State,
};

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

fn router(state: State) -> Router {
    Router::new()
        .route("/ps/v1/health", get(healthcheck))
        .with_state(state)
}

pub async fn start_server(configs: SystemConfig) -> Result<()> {
    // establishing database connection
    let pool = establish_connection(configs.database.db_url).await.unwrap();

    let worker = tokio::spawn(ledger_worker(pool.clone()));

    let app_state = State {
        db: pool,
        base_url: configs.server.base_url.clone(),
    };

    // spinning up a server
    let listener =
        TcpListener::bind(format!("{}:{}", configs.server.host, configs.server.port)).await?;

    serve(listener, router(app_state))
        .with_graceful_shutdown(shutdown::shutdown_signal())
        .await?;

    println!("System is up at: {}", configs.server.base_url);

    worker.abort();
    Ok(())
}
