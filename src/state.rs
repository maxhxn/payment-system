use sqlx::PgPool;

#[allow(unused)]
#[derive(Clone)]
pub struct State {
    pub db: PgPool,
    pub base_url: String,
}
