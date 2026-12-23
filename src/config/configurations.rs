use std::env;

#[derive(Clone)]
pub struct SystemConfig {
    pub database: DbConfig,
    pub server: ServerConfig,
    pub psp: PspConfig,
}

#[derive(Clone)]
pub struct DbConfig {
    pub db_url: String,
}

#[derive(Clone)]
pub struct ServerConfig {
    pub port: u16,
    pub host: String,
    pub base_url: String,
}

#[derive(Clone)]
pub struct PspConfig {
    pub base_url: String,
    pub webhook_callback_url: String,
    #[allow(dead_code)]
    pub webhook_secret: String,
}

impl Default for SystemConfig {
    fn default() -> Self {
        let _ = dotenvy::dotenv();
        let p: u16 = env::var("PORT")
            .expect("env varaible PORT should be set")
            .parse()
            .unwrap();
        let h = env::var("HOST").expect("env varaible HOST should be set");
        let base_url = env::var("BASE_URL").unwrap_or_else(|_| format!("http://{}:{}", h, p));
        SystemConfig {
            database: DbConfig {
                db_url: env::var("DATABASE_URL").expect("env varaible DATABASE_URL should be set"),
            },
            server: ServerConfig {
                port: p,
                host: h,
                base_url,
            },
            psp: PspConfig {
                base_url: env::var("PSP_BASE_URL")
                    .expect("env varaible PSP_BASE_URL should be set"),
                webhook_callback_url: env::var("WEBHOOK_CALLBACK_URL")
                    .expect("env varaible WEBHOOK_CALLBACK_URL should be set"),
                webhook_secret: env::var("PSP_WEBHOOK_SECRET")
                    .unwrap_or_else(|_| "dev-webhook-secret".to_string()),
            },
        }
    }
}
