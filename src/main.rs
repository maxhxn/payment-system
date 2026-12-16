mod app;
mod state;
mod config;
mod database;

use crate::config::configurations;
use std::io::Result;

#[tokio::main]
async fn main() -> Result<()> {
    println!("Starting Server...");
    let conf = configurations::SystemConfig::default();

    app::start_server(conf).await?;

    Ok(())
}
