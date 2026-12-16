use std::{io::Result, sync::Arc};

use axum::{Json, Router, routing::get, serve};
use serde::Serialize;
use tokio::net::TcpListener;

use crate::{config::configurations::SystemConfig, database::db::establish_connection, state::AppState};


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

fn router(app_state: Arc<AppState>) -> Router {
    Router::new()
        .route("/ps/v1/health", get(healthcheck))
        .with_state(app_state)
}

pub async fn start_server(configs: SystemConfig) -> Result<()> {
    // establishing database connection
    let pool = establish_connection(configs.database.db_url).await.unwrap();
    let app_state = Arc::new(AppState { db: pool.clone() });

    // spinning up a server
    let listener =
        TcpListener::bind(format!("{}:{}", configs.server.host, configs.server.port)).await?;
    serve(listener, router(app_state)).await?;

    println!("System is up at: {}", configs.server.base_url);

    Ok(())
}
