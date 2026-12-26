use crate::DbPool;
use chrono::Utc;
use sqlx::Error;
use uuid::Uuid;

/// A speaker identity detected during diarisation.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Speaker {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub is_superseded: i32,
    pub merged_into: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// A word-to-speaker assignment.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct WordSpeakerAssignment {
    pub id: String,
    pub project_id: String,
    pub job_id: String,
    pub segment_index: i32,
    pub word_index: i32,
    pub original_speaker_id: String,
    pub corrected_speaker_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub version: i32,
}

/// Repository for speaker management and correction operations.
pub struct SpeakerRepository {
    pool: DbPool,
}

impl SpeakerRepository {
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }

    /// Create a new speaker detected during diarisation.
    pub async fn create(&self, project_id: &str, name: &str) -> Result<String, Error> {
        let id = Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            r#"
            INSERT INTO speakers (id, project_id, name, is_superseded, merged_into, created_at, updated_at)
            VALUES (?1, ?2, ?3, 0, NULL, ?4, ?5)
            "#,
        )
        .bind(&id)
        .bind(project_id)
        .bind(name)
        .bind(&now)
        .bind(&now)
        .execute(&self.pool)
        .await?;
        Ok(id)
    }

    /// Get a speaker by ID.
    pub async fn get(&self, id: &str) -> Result<Option<Speaker>, Error> {
        let row = sqlx::query_as::<_, Speaker>(
            r#"
            SELECT id, project_id, name, is_superseded, merged_into, created_at, updated_at
            FROM speakers WHERE id = ?1
            "#,
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row)
    }

    /// List non-superseded speakers for a project.
    pub async fn list_for_project(&self, project_id: &str) -> Result<Vec<Speaker>, Error> {
        let rows = sqlx::query_as::<_, Speaker>(
            r#"
            SELECT id, project_id, name, is_superseded, merged_into, created_at, updated_at
            FROM speakers
            WHERE project_id = ?1 AND is_superseded = 0
            ORDER BY name
            "#,
        )
        .bind(project_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    /// List all speakers (including superseded) for a project.
    pub async fn list_all_for_project(&self, project_id: &str) -> Result<Vec<Speaker>, Error> {
        let rows = sqlx::query_as::<_, Speaker>(
            r#"
            SELECT id, project_id, name, is_superseded, merged_into, created_at, updated_at
            FROM speakers
            WHERE project_id = ?1
            ORDER BY name
            "#,
        )
        .bind(project_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    /// Get the word-speaker assignment for a specific word in a job.
    pub async fn get_word_assignment(
        &self,
        job_id: &str,
        segment_index: i32,
        word_index: i32,
    ) -> Result<Option<WordSpeakerAssignment>, Error> {
        let row = sqlx::query_as::<_, WordSpeakerAssignment>(
            r#"
            SELECT id, project_id, job_id, segment_index, word_index,
                   original_speaker_id, corrected_speaker_id, created_at, updated_at, version
            FROM word_speaker_assignments
            WHERE job_id = ?1 AND segment_index = ?2 AND word_index = ?3
            "#,
        )
        .bind(job_id)
        .bind(segment_index)
        .bind(word_index)
        .fetch_optional(&self.pool)
        .await?;
        Ok(row)
    }

    /// Create or update a word-to-speaker assignment.
    pub async fn upsert_word_assignment(
        &self,
        project_id: &str,
        job_id: &str,
        segment_index: i32,
        word_index: i32,
        original_speaker_id: &str,
        corrected_speaker_id: Option<&str>,
    ) -> Result<(), Error> {
        let now = Utc::now().to_rfc3339();

        // Check if assignment already exists
        let existing = self
            .get_word_assignment(job_id, segment_index, word_index)
            .await?;

        match existing {
            Some(_) => {
                sqlx::query(
                    r#"
                    UPDATE word_speaker_assignments
                    SET corrected_speaker_id = ?1, updated_at = ?2, version = version + 1
                    WHERE job_id = ?3 AND segment_index = ?4 AND word_index = ?5
                    "#,
                )
                .bind(corrected_speaker_id)
                .bind(&now)
                .bind(job_id)
                .bind(segment_index)
                .bind(word_index)
                .execute(&self.pool)
                .await?;
            }
            None => {
                let id = Uuid::new_v4().to_string();
                sqlx::query(
                    r#"
                    INSERT INTO word_speaker_assignments
                        (id, project_id, job_id, segment_index, word_index,
                         original_speaker_id, corrected_speaker_id, created_at, updated_at, version)
                    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 1)
                    "#,
                )
                .bind(&id)
                .bind(project_id)
                .bind(job_id)
                .bind(segment_index)
                .bind(word_index)
                .bind(original_speaker_id)
                .bind(corrected_speaker_id)
                .bind(&now)
                .bind(&now)
                .execute(&self.pool)
                .await?;
            }
        }

        Ok(())
    }

    /// Rename a speaker in the database.
    pub async fn rename_sql(&self, id: &str, new_name: &str) -> Result<(), Error> {
        sqlx::query(
            r#"
            UPDATE speakers SET name = ?2, updated_at = ?3 WHERE id = ?1
            "#,
        )
        .bind(id)
        .bind(new_name)
        .bind(Utc::now().to_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Mark a speaker as superseded, pointing to the speaker it was merged into.
    pub async fn mark_superseded(&self, id: &str, merged_into: &str) -> Result<(), Error> {
        sqlx::query(
            r#"
            UPDATE speakers SET is_superseded = 1, merged_into = ?2, updated_at = ?3
            WHERE id = ?1
            "#,
        )
        .bind(id)
        .bind(merged_into)
        .bind(Utc::now().to_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Insert a correction history record.
    pub async fn insert_correction_history(
        &self,
        project_id: &str,
        job_id: Option<&str>,
        speaker_id: Option<&str>,
        segment_index: Option<i32>,
        word_index: Option<i32>,
        old_speaker_name: &str,
        new_speaker_name: &str,
        operation: &str,
    ) -> Result<(), Error> {
        sqlx::query(
            r#"
            INSERT INTO speaker_correction_history
                (id, project_id, job_id, segment_index, word_index,
                 speaker_id, old_speaker_name, new_speaker_name, operation, created_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            "#,
        )
        .bind(Uuid::new_v4().to_string())
        .bind(project_id)
        .bind(job_id)
        .bind(segment_index)
        .bind(word_index)
        .bind(speaker_id)
        .bind(old_speaker_name)
        .bind(new_speaker_name)
        .bind(operation)
        .bind(Utc::now().to_rfc3339())
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Get the project ID for a speaker.
    pub async fn get_speaker_project(&self, speaker_id: &str) -> Result<Option<String>, Error> {
        let row: Option<(String,)> =
            sqlx::query_as("SELECT project_id FROM speakers WHERE id = ?1")
                .bind(speaker_id)
                .fetch_optional(&self.pool)
                .await?;
        Ok(row.map(|r| r.0))
    }
}
