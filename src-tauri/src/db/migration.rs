use sqlx::sqlite::SqlitePool;
use std::path::Path;

pub async fn init_database<P: AsRef<Path>>(path: P) -> Result<SqlitePool, sqlx::Error> {
    let pool = super::connection::connect(path.as_ref()).await?;

    sqlx::migrate!("src/db/migrations").run(&pool).await?;

    Ok(pool)
}
