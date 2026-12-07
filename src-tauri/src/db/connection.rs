use sqlx::sqlite::SqlitePool;
use std::path::Path;

pub type DbPool = SqlitePool;

pub async fn connect<P: AsRef<Path>>(path: P) -> Result<DbPool, sqlx::Error> {
    let pool = SqlitePool::connect(&format!("{}", path.as_ref().display())).await?;
    Ok(pool)
}
