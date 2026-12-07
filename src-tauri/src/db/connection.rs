use sqlx::sqlite::SqlitePool;
use std::path::Path;

pub type DbPool = SqlitePool;

pub async fn connect<P: AsRef<Path>>(path: P) -> Result<DbPool, sqlx::Error> {
    // Ensure the parent directory exists
    if let Some(parent) = path.as_ref().parent() {
        std::fs::create_dir_all(parent).map_err(sqlx::Error::Io)?;
    }

    // Ensure the file exists and is writable
    if !path.as_ref().exists() {
        std::fs::File::create(path.as_ref()).map_err(sqlx::Error::Io)?;
    }

    let pool = SqlitePool::connect(&format!("{}", path.as_ref().display())).await?;
    Ok(pool)
}
