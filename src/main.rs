mod app;
mod config;
mod database;
mod ledger;
mod state;
mod handlers;
mod models;
mod repositories;
mod shutdown;

use crate::config::configurations;
use std::io::Result;

#[tokio::main]
async fn main() -> Result<()> {
    println!("Starting Server...");
    let conf = configurations::SystemConfig::default();

    app::start_server(conf).await?;

    Ok(())
}
