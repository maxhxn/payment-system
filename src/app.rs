use std::{io::Result, };

use axum::{Json, Router, routing::get, serve};
use serde::Serialize;
use sqlx::PgPool;
use tokio::net::TcpListener;

use crate::{config::configurations::SystemConfig, database::db::establish_connection};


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

fn router(pool: PgPool) -> Router {
    Router::new()
        .route("/ps/v1/health", get(healthcheck))
        .with_state(pool)
}

pub async fn start_server(configs: SystemConfig) -> Result<()> {
    // establishing database connection
    let pool = establish_connection(configs.database.db_url).await.unwrap();

    // spinning up a server
    let listener =
        TcpListener::bind(format!("{}:{}", configs.server.host, configs.server.port)).await?;
    serve(listener, router(pool)).await?;

    println!("System is up at: {}", configs.server.base_url);

    Ok(())
}
