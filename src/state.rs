use sqlx::PgPool;

pub struct State {
    pub db: PgPool
}