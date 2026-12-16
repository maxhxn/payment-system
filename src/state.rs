use sqlx::PgPool;

#[allow(unused)]
pub struct AppState {
    pub db: PgPool,
}