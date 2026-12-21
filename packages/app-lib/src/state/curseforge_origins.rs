//! Remembers which content files were installed from CurseForge, so they keep
//! their origin after a restart and are only ever updated through CurseForge.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};

/// The CurseForge project and file a content file was installed from.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CurseForgeOrigin {
    pub project_id: u64,
    pub file_id: u64,
    pub project_type: String,
    pub project_name: String,
    pub project_slug: Option<String>,
    pub icon_url: Option<String>,
    pub file_name: String,
    pub display_name: String,
    /// CurseForge release type: 1 release, 2 beta, 3 alpha.
    pub release_type: u8,
    pub date_published: Option<String>,
}

impl CurseForgeOrigin {
    /// Records the origin of the file with the given SHA-1 hash, replacing
    /// an earlier record for the same file.
    pub async fn record(
        &self,
        sha1: &str,
        pool: &SqlitePool,
    ) -> crate::Result<()> {
        sqlx::query(
            "INSERT INTO curseforge_content_origins (
                sha1, project_id, file_id, project_type, project_name,
                project_slug, icon_url, file_name, display_name, release_type,
                date_published, recorded_at
            )
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT (sha1) DO UPDATE SET
                project_id = excluded.project_id,
                file_id = excluded.file_id,
                project_type = excluded.project_type,
                project_name = excluded.project_name,
                project_slug = excluded.project_slug,
                icon_url = excluded.icon_url,
                file_name = excluded.file_name,
                display_name = excluded.display_name,
                release_type = excluded.release_type,
                date_published = excluded.date_published,
                recorded_at = excluded.recorded_at",
        )
        .bind(sha1.to_lowercase())
        .bind(self.project_id as i64)
        .bind(self.file_id as i64)
        .bind(&self.project_type)
        .bind(&self.project_name)
        .bind(&self.project_slug)
        .bind(&self.icon_url)
        .bind(&self.file_name)
        .bind(&self.display_name)
        .bind(i64::from(self.release_type))
        .bind(&self.date_published)
        .bind(chrono::Utc::now().timestamp())
        .execute(pool)
        .await?;
        Ok(())
    }

    /// Returns the recorded origins of the given files, keyed by SHA-1.
    pub async fn get_many(
        hashes: &[&str],
        pool: &SqlitePool,
    ) -> crate::Result<HashMap<String, CurseForgeOrigin>> {
        let mut origins = HashMap::new();
        for batch in hashes.chunks(500) {
            let placeholders = vec!["?"; batch.len()].join(", ");
            let query = format!(
                "SELECT sha1, project_id, file_id, project_type, project_name,
                    project_slug, icon_url, file_name, display_name,
                    release_type, date_published
                FROM curseforge_content_origins
                WHERE sha1 IN ({placeholders})"
            );
            let mut query = sqlx::query(&query);
            for hash in batch {
                query = query.bind(hash.to_lowercase());
            }
            for row in query.fetch_all(pool).await? {
                let sha1: String = row.try_get("sha1")?;
                origins.insert(
                    sha1,
                    CurseForgeOrigin {
                        project_id: row.try_get::<i64, _>("project_id")? as u64,
                        file_id: row.try_get::<i64, _>("file_id")? as u64,
                        project_type: row.try_get("project_type")?,
                        project_name: row.try_get("project_name")?,
                        project_slug: row.try_get("project_slug")?,
                        icon_url: row.try_get("icon_url")?,
                        file_name: row.try_get("file_name")?,
                        display_name: row.try_get("display_name")?,
                        release_type: u8::try_from(
                            row.try_get::<i64, _>("release_type")?,
                        )
                        .unwrap_or(1),
                        date_published: row.try_get("date_published")?,
                    },
                );
            }
        }
        Ok(origins)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn keeps_origin_by_hash() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!().run(&pool).await.unwrap();

        let origin = CurseForgeOrigin {
            project_id: 238222,
            file_id: 5000000,
            project_type: "mod".to_string(),
            project_name: "Just Enough Items".to_string(),
            project_slug: Some("jei".to_string()),
            icon_url: None,
            file_name: "jei.jar".to_string(),
            display_name: "JEI".to_string(),
            release_type: 1,
            date_published: None,
        };
        origin.record("ABCDEF", &pool).await.unwrap();
        let updated = CurseForgeOrigin {
            file_id: 5000001,
            ..origin.clone()
        };
        updated.record("abcdef", &pool).await.unwrap();

        let origins = CurseForgeOrigin::get_many(&["abcdef", "other"], &pool)
            .await
            .unwrap();
        assert_eq!(origins.len(), 1);
        assert_eq!(origins.get("abcdef"), Some(&updated));
    }
}
