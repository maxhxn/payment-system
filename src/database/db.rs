use std::path::Path;
use sqlx::{PgPool, migrate::Migrator, postgres::PgPoolOptions};

pub async fn establish_connection(db_url: String) -> Result<PgPool, sqlx::Error> {
    let pool = PgPoolOptions::new()
        .max_connections(20)
        .min_connections(1)
        .connect(&db_url)
        .await?;

    // running migrations
    let migrator = Migrator::new(Path::new("./migrations")).await?;
    migrator.run(&pool).await?;

    Ok(pool)
}
