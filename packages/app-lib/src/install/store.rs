use super::model::{
    InstallJobKind, InstallJobSnapshot, InstallJobState, InstallJobStatus,
};
use crate::ErrorKind;
use anyhow::{Context, bail};
use chrono::{DateTime, TimeZone, Utc};
use sqlx::SqlitePool;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, Weak};
use tokio::sync::Notify;
use uuid::Uuid;

static COMPLETION_NOTIFICATIONS: LazyLock<Mutex<HashMap<Uuid, Weak<Notify>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub(super) fn completion_notification(id: Uuid) -> Arc<Notify> {
    let mut notifications = COMPLETION_NOTIFICATIONS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    notifications.retain(|_, notification| notification.strong_count() > 0);
    if let Some(notification) = notifications.get(&id).and_then(Weak::upgrade) {
        return notification;
    }
    let notification = Arc::new(Notify::new());
    notifications.insert(id, Arc::downgrade(&notification));
    notification
}

fn notify_completion(id: Uuid) {
    let notifications = COMPLETION_NOTIFICATIONS
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if let Some(notification) = notifications.get(&id).and_then(Weak::upgrade) {
        notification.notify_waiters();
    }
}

#[derive(Clone, Debug)]
pub struct InstallJobRecord {
    pub id: Uuid,
    pub instance_id: Option<String>,
    pub kind: InstallJobKind,
    pub status: InstallJobStatus,
    pub state: InstallJobState,
    pub created: DateTime<Utc>,
    pub modified: DateTime<Utc>,
    pub finished: Option<DateTime<Utc>>,
    pub dismissed: bool,
}

#[derive(Debug)]
struct InstallJobRow {
    pub id: String,
    pub instance_id: Option<String>,
    pub kind: String,
    pub status: String,
    pub state: String,
    pub created: i64,
    pub modified: i64,
    pub finished: Option<i64>,
    pub dismissed: i64,
}

impl InstallJobRecord {
    pub(crate) fn needs_recovery(&self) -> bool {
        self.instance_id.is_some()
            && matches!(
                self.status,
                InstallJobStatus::Failed | InstallJobStatus::Interrupted
            )
            && self.state.rollback_error.is_some()
    }

    pub fn snapshot(&self) -> InstallJobSnapshot {
        let (paused, canceling, controllable) =
            super::control::snapshot(self.id);
        let active = matches!(
            self.status,
            InstallJobStatus::Queued | InstallJobStatus::Running
        );
        InstallJobSnapshot {
            content_count: match &self.state.request {
                super::model::InstallRequest::BulkUpdateContent {
                    updates,
                    ..
                } => Some(updates.len() as u32),
                _ => None,
            },
            job_id: self.id.to_string(),
            instance_id: self.instance_id.clone(),
            kind: self.kind,
            status: self.status,
            paused: active && paused,
            canceling: active && canceling,
            can_pause: active && controllable,
            can_cancel: active && controllable,
            target: self.state.target.clone(),
            phase: self.state.progress.phase,
            progress: self.state.progress.progress.clone(),
            details: self.state.progress.details.clone(),
            display: self.state.display.clone(),
            error: self.state.error.clone(),
            rollback_error: self.state.rollback_error.clone(),
            created: self.created.to_rfc3339(),
            modified: self.modified.to_rfc3339(),
            finished: self.finished.map(|finished| finished.to_rfc3339()),
        }
    }
}

pub async fn insert(
    id: Uuid,
    state: &InstallJobState,
    status: InstallJobStatus,
    pool: &SqlitePool,
) -> crate::Result<InstallJobRecord> {
    let now = Utc::now();
    let kind = state.request.kind();
    let json = serde_json::to_string(state)?;
    let status_value = status.as_str();
    let kind_value = kind.as_str();
    let instance_id = instance_id(state);
    let id_value = id.to_string();
    let created = now.timestamp();
    let modified = created;

    sqlx::query!(
        "
		INSERT INTO install_jobs (
			id, instance_id, kind, status, state, created, modified, finished, dismissed
		)
		VALUES (?, ?, ?, ?, ?, ?, ?, NULL, 0)
		",
        id_value,
        instance_id,
        kind_value,
        status_value,
        json,
        created,
        modified,
    )
    .execute(pool)
    .await?;

    get(id, pool)
        .await?
        .context(format!("install job {id} was not inserted"))
}

pub async fn get(
    id: Uuid,
    pool: &SqlitePool,
) -> crate::Result<Option<InstallJobRecord>> {
    let id = id.to_string();
    let row = sqlx::query_as!(
        InstallJobRow,
        "
		SELECT
			id AS \"id!: String\",
			instance_id,
			kind AS \"kind!: String\",
			status AS \"status!: String\",
			json(state) AS \"state!: String\",
			created AS \"created!: i64\",
			modified AS \"modified!: i64\",
			finished,
			dismissed AS \"dismissed!: i64\"
		FROM install_jobs
		WHERE id = ?
		",
        id,
    )
    .fetch_optional(pool)
    .await?;

    restore_requests(row.into_iter().collect(), pool)
        .await?
        .pop()
        .map(row_to_record)
        .transpose()
}

pub async fn list(
    include_finished: bool,
    pool: &SqlitePool,
) -> crate::Result<Vec<InstallJobRecord>> {
    Ok(deserialize_rows(list_rows(pool).await?)
        .into_iter()
        .filter(|job| {
            job.needs_recovery()
                || !job.status.is_finished()
                || (!job.dismissed
                    && (include_finished
                        || matches!(
                            job.status,
                            InstallJobStatus::Failed
                                | InstallJobStatus::Interrupted
                        )))
        })
        .collect())
}

pub(crate) async fn list_all(
    pool: &SqlitePool,
) -> crate::Result<Vec<InstallJobRecord>> {
    list_rows(pool)
        .await?
        .into_iter()
        .map(row_to_record)
        .collect()
}

async fn list_rows(pool: &SqlitePool) -> crate::Result<Vec<InstallJobRow>> {
    let rows = sqlx::query_as!(
        InstallJobRow,
        "
		SELECT
			id AS \"id!: String\",
			instance_id,
			kind AS \"kind!: String\",
			status AS \"status!: String\",
			json(state) AS \"state!: String\",
			created AS \"created!: i64\",
			modified AS \"modified!: i64\",
			finished,
			dismissed AS \"dismissed!: i64\"
		FROM install_jobs
		ORDER BY created ASC
		"
    )
    .fetch_all(pool)
    .await?;

    restore_requests(rows, pool).await
}

/// Puts back the requests that the `install-job-requests` migration moved out of
/// the job state and into their own table.
///
/// The migration discards the requests of succeeded and canceled jobs, so those
/// jobs can no longer be loaded and are left out. They never need recovery.
async fn restore_requests(
    rows: Vec<InstallJobRow>,
    pool: &SqlitePool,
) -> crate::Result<Vec<InstallJobRow>> {
    let mut restored = Vec::with_capacity(rows.len());
    for mut row in rows {
        let Ok(serde_json::Value::Object(mut state)) =
            serde_json::from_str(&row.state)
        else {
            restored.push(row);
            continue;
        };
        if state.contains_key("request") {
            restored.push(row);
            continue;
        }

        let request = sqlx::query_scalar::<_, String>(
            "SELECT json(request) FROM install_job_requests WHERE job_id = ?",
        )
        .bind(&row.id)
        .fetch_optional(pool)
        .await?;
        if let Some(request) = request {
            state
                .insert("request".to_string(), serde_json::from_str(&request)?);
            row.state = serde_json::to_string(&state)?;
        } else if matches!(
            InstallJobStatus::from_stored_str(&row.status),
            InstallJobStatus::Succeeded | InstallJobStatus::Canceled
        ) {
            continue;
        }
        restored.push(row);
    }
    Ok(restored)
}

pub(crate) async fn ensure_no_pending_recovery(
    instance_id: &str,
    except_job: Option<Uuid>,
    pool: &SqlitePool,
) -> crate::Result<()> {
    if list_all(pool).await?.iter().any(|job| {
        job.instance_id.as_deref() == Some(instance_id)
            && Some(job.id) != except_job
            && job.needs_recovery()
    }) {
        bail!(ErrorKind::InputError(
            "retry the failed installation to recover this instance before changing its content"
                .to_string(),
        ));
    }
    Ok(())
}

pub async fn list_interrupted_candidates(
    pool: &SqlitePool,
) -> crate::Result<Vec<InstallJobRecord>> {
    let rows = sqlx::query_as!(
        InstallJobRow,
        "
		SELECT
			id AS \"id!: String\",
			instance_id,
			kind AS \"kind!: String\",
			status AS \"status!: String\",
			json(state) AS \"state!: String\",
			created AS \"created!: i64\",
			modified AS \"modified!: i64\",
			finished,
			dismissed AS \"dismissed!: i64\"
		FROM install_jobs
		WHERE status IN ('queued', 'running')
		ORDER BY created ASC
		",
    )
    .fetch_all(pool)
    .await?;

    Ok(deserialize_rows(restore_requests(rows, pool).await?))
}

pub async fn list_active_for_instance(
    instance_id: &str,
    pool: &SqlitePool,
) -> crate::Result<Vec<InstallJobRecord>> {
    Ok(list_interrupted_candidates(pool)
        .await?
        .into_iter()
        .filter(|job| job.instance_id.as_deref() == Some(instance_id))
        .collect())
}

pub async fn update_state(
    id: Uuid,
    state: &InstallJobState,
    pool: &SqlitePool,
) -> crate::Result<InstallJobRecord> {
    let now = Utc::now();
    let json = serde_json::to_string(state)?;
    let instance_id = instance_id(state);
    let id_value = id.to_string();
    let modified = now.timestamp();

    let result = sqlx::query(
        "
		UPDATE install_jobs
		SET
			instance_id = (SELECT id FROM instances WHERE id = ?),
			state = ?,
			modified = ?
		WHERE id = ? AND status IN ('queued', 'running')
		",
    )
    .bind(instance_id)
    .bind(json)
    .bind(modified)
    .bind(id_value)
    .execute(pool)
    .await?;

    if result.rows_affected() == 0 {
        bail!(ErrorKind::InputError(format!(
            "install job {id} is no longer active"
        )));
    }

    get_required(id, pool).await
}

pub async fn update_status(
    id: Uuid,
    status: InstallJobStatus,
    state: &InstallJobState,
    pool: &SqlitePool,
) -> crate::Result<InstallJobRecord> {
    let now = Utc::now();
    let finished = status.is_finished().then_some(now.timestamp());
    let json = serde_json::to_string(state)?;
    let status_value = status.as_str();
    let instance_id = instance_id(state);
    let id_value = id.to_string();
    let modified = now.timestamp();

    sqlx::query!(
        "
		UPDATE install_jobs
		SET instance_id = ?, status = ?, state = ?, modified = ?, finished = ?
		WHERE id = ?
		",
        instance_id,
        status_value,
        json,
        modified,
        finished,
        id_value,
    )
    .execute(pool)
    .await?;

    if status.is_finished() {
        notify_completion(id);
    }

    get_required(id, pool).await
}

pub async fn update_status_if(
    id: Uuid,
    expected_status: InstallJobStatus,
    status: InstallJobStatus,
    state: &InstallJobState,
    pool: &SqlitePool,
) -> crate::Result<Option<InstallJobRecord>> {
    let now = Utc::now();
    let finished = status.is_finished().then_some(now.timestamp());
    let json = serde_json::to_string(state)?;
    let status_value = status.as_str();
    let expected_status_value = expected_status.as_str();
    let instance_id = instance_id(state);
    let id_value = id.to_string();
    let modified = now.timestamp();

    let result = sqlx::query(
        "
		UPDATE install_jobs
		SET instance_id = ?, status = ?, state = ?, modified = ?, finished = ?
		WHERE id = ? AND status = ?
		",
    )
    .bind(instance_id)
    .bind(status_value)
    .bind(json)
    .bind(modified)
    .bind(finished)
    .bind(id_value)
    .bind(expected_status_value)
    .execute(pool)
    .await?;

    if result.rows_affected() == 0 {
        return Ok(None);
    }

    if status.is_finished() {
        notify_completion(id);
    }

    get_required(id, pool).await.map(Some)
}

pub async fn finish_active(
    id: Uuid,
    status: InstallJobStatus,
    state: &InstallJobState,
    pool: &SqlitePool,
) -> crate::Result<Option<InstallJobRecord>> {
    let now = Utc::now();
    let finished = now.timestamp();
    let json = serde_json::to_string(state)?;
    let status_value = status.as_str();
    let instance_id = instance_id(state);
    let id_value = id.to_string();
    let modified = finished;

    let result = sqlx::query(
        "
		UPDATE install_jobs
		SET
			instance_id = (SELECT id FROM instances WHERE id = ?),
			status = ?,
			state = ?,
			modified = ?,
			finished = ?
		WHERE id = ? AND status IN ('queued', 'running')
		",
    )
    .bind(instance_id)
    .bind(status_value)
    .bind(json)
    .bind(modified)
    .bind(finished)
    .bind(id_value)
    .execute(pool)
    .await?;

    if result.rows_affected() == 0 {
        return Ok(None);
    }

    if status.is_finished() {
        notify_completion(id);
    }

    get_required(id, pool).await.map(Some)
}

pub async fn complete_success(
    id: Uuid,
    state: &InstallJobState,
    pool: &SqlitePool,
) -> crate::Result<Option<InstallJobRecord>> {
    let Some(instance_id) = instance_id(state) else {
        bail!(ErrorKind::InputError(
            "install job is missing its instance id".to_string(),
        ));
    };
    let now = Utc::now().timestamp();
    let json = serde_json::to_string(state)?;
    let id_value = id.to_string();
    let mut transaction = pool.begin_with("BEGIN IMMEDIATE").await?;

    let job_result = sqlx::query(
        "
		UPDATE install_jobs
		SET
			instance_id = (SELECT id FROM instances WHERE id = ?),
			status = 'succeeded',
			state = ?,
			modified = ?,
			finished = ?
		WHERE id = ? AND status = 'running'
		",
    )
    .bind(&instance_id)
    .bind(json)
    .bind(now)
    .bind(now)
    .bind(id_value)
    .execute(&mut *transaction)
    .await?;

    if job_result.rows_affected() == 0 {
        transaction.rollback().await?;
        return Ok(None);
    }

    let instance_result = sqlx::query(
        "
		UPDATE instances
		SET install_stage = 'installed', modified = ?
		WHERE id = ?
		",
    )
    .bind(now)
    .bind(&instance_id)
    .execute(&mut *transaction)
    .await?;

    if instance_result.rows_affected() == 0 {
        transaction.rollback().await?;
        bail!(ErrorKind::InputError(format!(
            "unknown instance {instance_id}"
        )));
    }

    transaction.commit().await?;
    notify_completion(id);
    crate::api::instance::queue_game_locale_index();
    get_required(id, pool).await.map(Some)
}

pub async fn dismiss(id: Uuid, pool: &SqlitePool) -> crate::Result<()> {
    let job = get_required(id, pool).await?;
    if job.instance_id.is_some() && job.needs_recovery() {
        bail!(ErrorKind::InputError(
            "recover or delete this instance before dismissing its failed installation"
                .to_string(),
        ));
    }
    let id = id.to_string();
    let modified = Utc::now().timestamp();
    sqlx::query!(
        "
		UPDATE install_jobs
		SET dismissed = 1, modified = ?
		WHERE id = ?
		",
        modified,
        id,
    )
    .execute(pool)
    .await?;

    Ok(())
}

pub async fn get_required(
    id: Uuid,
    pool: &SqlitePool,
) -> crate::Result<InstallJobRecord> {
    get(id, pool).await?.ok_or(
        ErrorKind::InputError(format!("unknown install job {id}")).into(),
    )
}

fn row_to_record(row: InstallJobRow) -> crate::Result<InstallJobRecord> {
    Ok(InstallJobRecord {
        id: Uuid::parse_str(&row.id).context(ErrorKind::InputError(
            format!("invalid install job id {}", row.id),
        ))?,
        instance_id: row.instance_id,
        kind: InstallJobKind::from_stored_str(&row.kind),
        status: InstallJobStatus::from_stored_str(&row.status),
        state: serde_json::from_str(&row.state)?,
        created: timestamp(row.created),
        modified: timestamp(row.modified),
        finished: row.finished.and_then(optional_timestamp),
        dismissed: row.dismissed != 0,
    })
}

fn deserialize_rows(rows: Vec<InstallJobRow>) -> Vec<InstallJobRecord> {
    rows.into_iter()
        .filter_map(|row| {
            let id = row.id.clone();
            match row_to_record(row) {
                Ok(record) => Some(record),
                Err(error) => {
                    tracing::error!(
                        "Failed to deserialize install job {id}: {error}"
                    );
                    None
                }
            }
        })
        .collect()
}

fn instance_id(state: &InstallJobState) -> Option<String> {
    match &state.target {
        super::model::InstallTarget::NewInstance { instance_id } => {
            instance_id.clone()
        }
        super::model::InstallTarget::ExistingInstance { instance_id } => {
            Some(instance_id.clone())
        }
    }
}

fn timestamp(value: i64) -> DateTime<Utc> {
    Utc.timestamp_opt(value, 0)
        .single()
        .unwrap_or_else(Utc::now)
}

fn optional_timestamp(value: i64) -> Option<DateTime<Utc>> {
    Utc.timestamp_opt(value, 0).single()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::pack::import::ImportLauncherType;
    use crate::install::model::InstallRequest;
    use sqlx::sqlite::SqlitePoolOptions;

    async fn insert_job(status: InstallJobStatus, pool: &SqlitePool) -> Uuid {
        let id = Uuid::new_v4();
        let state = InstallJobState::new(InstallRequest::ImportInstance {
            launcher_type: ImportLauncherType::PrismLauncher,
            base_path: "launcher".into(),
            instance_folder: "instance".to_string(),
        });
        insert(id, &state, status, pool).await.unwrap();
        id
    }

    async fn strip_request(id: Uuid, keep_request: bool, pool: &SqlitePool) {
        if keep_request {
            sqlx::query(
                "INSERT INTO install_job_requests (job_id, request)
                SELECT id, json_extract(state, '$.request')
                FROM install_jobs WHERE id = ?",
            )
            .bind(id.to_string())
            .execute(pool)
            .await
            .unwrap();
        }
        sqlx::query(
            "UPDATE install_jobs
            SET state = json_remove(state, '$.request') WHERE id = ?",
        )
        .bind(id.to_string())
        .execute(pool)
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn loads_jobs_whose_request_was_moved_by_migration() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!().run(&pool).await.unwrap();

        let current = insert_job(InstallJobStatus::Succeeded, &pool).await;
        let interrupted =
            insert_job(InstallJobStatus::Interrupted, &pool).await;
        let running = insert_job(InstallJobStatus::Running, &pool).await;
        let succeeded = insert_job(InstallJobStatus::Succeeded, &pool).await;
        let canceled = insert_job(InstallJobStatus::Canceled, &pool).await;
        strip_request(interrupted, true, &pool).await;
        strip_request(running, true, &pool).await;
        strip_request(succeeded, false, &pool).await;
        strip_request(canceled, false, &pool).await;

        let jobs = list_all(&pool).await.unwrap();
        let ids = jobs.iter().map(|job| job.id).collect::<Vec<_>>();
        assert_eq!(ids.len(), 3);
        for id in [current, interrupted, running] {
            assert!(ids.contains(&id));
        }
        assert!(jobs.iter().all(|job| matches!(
            job.state.request,
            InstallRequest::ImportInstance { .. }
        )));

        ensure_no_pending_recovery("instance", None, &pool)
            .await
            .unwrap();
        assert!(get(succeeded, &pool).await.unwrap().is_none());
        assert!(get(interrupted, &pool).await.unwrap().is_some());
        let active = list_interrupted_candidates(&pool).await.unwrap();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].id, running);

        let lost = insert_job(InstallJobStatus::Failed, &pool).await;
        strip_request(lost, false, &pool).await;
        assert!(list_all(&pool).await.is_err());
    }
}
