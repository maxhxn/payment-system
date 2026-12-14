use std::io::Result;

mod app;

#[tokio::main]
async fn main() -> Result<()> {
    println!("Starting Server...");
    app::start_server().await?;
    Ok(())
}
