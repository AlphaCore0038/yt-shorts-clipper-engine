use crate::DbPool;
use crate::db::models::project::{CreateProjectInput, Project, ProjectSummary};
use sqlx::Error;

pub struct ProjectRepository {
    pool: DbPool,
}

impl ProjectRepository {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }

    pub async fn create(&self, input: CreateProjectInput) -> Result<Project, Error> {
        let project = Project::new(input.name, input.description);
        sqlx::query(
            r#"
            INSERT INTO projects (id, name, description, created_at, updated_at, rights_confirmed)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            "#,
        )
        .bind(&project.id)
        .bind(&project.name)
        .bind(&project.description)
        .bind(&project.created_at)
        .bind(&project.updated_at)
        .bind(project.rights_confirmed as i32)
        .execute(&self.pool)
        .await?;
        Ok(project)
    }

    pub async fn list(&self) -> Result<Vec<ProjectSummary>, Error> {
        let rows = sqlx::query_as::<_, ProjectSummary>(
            r#"
            SELECT id, name, description, created_at, updated_at, source_path, rights_confirmed
            FROM projects
            ORDER BY created_at DESC
            "#,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn get(&self, id: &str) -> Result<Option<Project>, Error> {
        let row = sqlx::query_as::<_, Project>(
            r#"
            SELECT id, name, description, created_at, updated_at, source_path, source_url,
                   source_duration, source_width, source_height, source_fps, source_codec,
                   rights_confirmed, settings
            FROM projects WHERE id = ?1
            "#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row)
    }

    pub async fn update(&self, project: &Project) -> Result<(), Error> {
        sqlx::query(
            r#"
            UPDATE projects
            SET name = ?2, description = ?3, updated_at = ?4, source_path = ?5,
                source_url = ?6, source_duration = ?7, source_width = ?8, source_height = ?9,
                source_fps = ?10, source_codec = ?11, rights_confirmed = ?12, settings = ?13
            WHERE id = ?1
            "#,
        )
        .bind(&project.id)
        .bind(&project.name)
        .bind(&project.description)
        .bind(&project.updated_at)
        .bind(&project.source_path)
        .bind(&project.source_url)
        .bind(project.source_duration)
        .bind(project.source_width)
        .bind(project.source_height)
        .bind(project.source_fps)
        .bind(&project.source_codec)
        .bind(project.rights_confirmed as i32)
        .bind(&project.settings)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn delete(&self, id: &str) -> Result<(), Error> {
        sqlx::query("DELETE FROM projects WHERE id = ?1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
}
