use anyhow::Context;
use deadpool_postgres::{Manager, Pool};
use tokio_postgres::NoTls;

pub type DbPool = Pool;

pub async fn create_pool(database_url: &str) -> Result<DbPool, anyhow::Error> {
    let config: tokio_postgres::Config = database_url
        .parse()
        .context("invalid DATABASE_URL / postgres connection string")?;
    let manager = Manager::new(config, NoTls);
    Pool::builder(manager)
        .max_size(20)
        .build()
        .context("failed to build postgres pool")
}
