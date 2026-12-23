mod app;
mod config;
mod database;
mod handlers;
mod ledger;
mod models;
mod repositories;
mod shutdown;
mod state;

use crate::config::configurations;
use std::io::Result;

#[tokio::main]
async fn main() -> Result<()> {
    let conf = configurations::SystemConfig::default();
    app::start_server(conf).await?;
    Ok(())
}
