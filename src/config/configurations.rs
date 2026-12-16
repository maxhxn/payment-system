use std::env;

pub struct SystemConfig {
    pub database: DbConfig,
    pub server: ServerConfig,
}

pub struct DbConfig {
    pub db_url: String,
}

pub struct ServerConfig {
    pub port: u16,
    pub host: String,
    pub base_url: String,
}

impl Default for SystemConfig {
    fn default() -> Self {
        let _ = dotenvy::dotenv();
        let p: u16 = env::var("PORT")
            .expect("env varaible PORT should be set")
            .parse()
            .unwrap();
        let h = env::var("HOST").expect("env varaible HOST should be set");
        SystemConfig {
            database: DbConfig {
                db_url: env::var("DATABASE_URL").expect("env varaible DATABASE_URL should be set"),
            },
            server: {
                ServerConfig {
                    port: p,
                    host: h.clone(),
                    base_url: format!("http://{}:{}", h, p),
                }
            },
        }
    }
}
