use std::io::Result;

use crate::config::configurations;

mod app;
mod config;

#[tokio::main]
async fn main() -> Result<()> {
    println!("Starting Server...");
    let conf = configurations::SystemConfig::default();
    
    app::start_server(conf).await?;

    
    Ok(())
}
