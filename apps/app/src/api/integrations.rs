//! External integrations used by the app: CurseForge catalog access, encrypted
//! local secret storage, and an OpenAI/Anthropic-compatible AI proxy.
//!
//! Network requests are made from the Rust side so API keys never reach the
//! webview and so user-configured AI endpoints are not limited by the webview
//! HTTP allow-list. Remote endpoints must use HTTPS; plain HTTP is only allowed
//! for loopback addresses.

use crate::api::{CommandError, Result};
use aes_gcm::aead::Aead;
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use anyhow::Context;
use rand::RngCore;
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha1_smol::Sha1;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tauri::Manager;
use tauri::Runtime;
use theseus::prelude::*;

const CURSEFORGE_API: &str = "https://api.curseforge.com/v1";
const CURSEFORGE_PUBLIC_API: &str = "https://api.curse.tools/v1";
// Built-in CurseForge API key so CurseForge catalog works out of the box.
// Users can still override it with their own key in Settings -> Integrations.
const CURSEFORGE_BUILTIN_API_KEY: &str =
    "$2a$10$IgM/OHGnhCgPfrToKFlExeMlhc1O81zuIDhcxUxMXMsevMyDwMM/S";
const MINECRAFT_GAME_ID: u64 = 432;
const CURSEFORGE_API_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_JSON_BYTES: usize = 16 * 1024 * 1024;
const MAX_DOWNLOAD_BYTES: usize = 4 * 1024 * 1024 * 1024;

macro_rules! bail {
    ($($arg:tt)*) => {
        return Err(CommandError::from(anyhow::anyhow!($($arg)*)))
    };
}

macro_rules! ensure {
    ($cond:expr, $($arg:tt)*) => {
        if !$cond {
            bail!($($arg)*);
        }
    };
}

pub fn init<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("integrations")
        .invoke_handler(tauri::generate_handler![
            ai_has_api_key,
            ai_set_api_key,
            ai_clear_api_key,
            ai_chat,
            curseforge_search,
            curseforge_get_mod,
            curseforge_get_mods,
            curseforge_get_changelog,
            curseforge_get_categories,
            curseforge_get_files,
            curseforge_get_file,
            curseforge_install_file,
            curseforge_update_file,
            curseforge_find_updates,
            curseforge_prepare_modpack,
        ])
        .build()
}

/// Shared so that requests reuse open connections instead of paying for a new
/// TLS handshake each time.
static HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

fn http_client() -> Result<reqwest::Client> {
    if let Some(client) = HTTP_CLIENT.get() {
        return Ok(client.clone());
    }
    let client = build_http_client()?;
    Ok(HTTP_CLIENT.get_or_init(|| client).clone())
}

/// Has no limit on the whole request, because large files take minutes on slow
/// connections. A connection that stops sending data is dropped instead.
fn build_http_client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent(theseus::launcher_user_agent())
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let url = attempt.url();
            let secure = url.scheme() == "https"
                || (url.scheme() == "http" && url.host_str().is_some_and(is_loopback_host));
            if secure {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()?)
}

fn is_loopback_host(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost")
        || host == "127.0.0.1"
        || host == "::1"
        || host.ends_with(".localhost")
}

fn validate_remote_url(raw: &str) -> Result<reqwest::Url> {
    let url = reqwest::Url::parse(raw).context("invalid URL")?;
    match url.scheme() {
        "https" => {}
        "http" if url.host_str().is_some_and(is_loopback_host) => {}
        scheme => bail!(
            "refusing to use insecure endpoint (scheme {scheme}); use HTTPS or a loopback address"
        ),
    }
    ensure!(url.host_str().is_some(), "URL must include a host");
    ensure!(
        url.username().is_empty() && url.password().is_none(),
        "credentials must not be embedded in URLs"
    );
    Ok(url)
}

fn secret_dir<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<PathBuf> {
    let dir = app
        .path()
        .app_data_dir()
        .context("unable to resolve app data directory")?
        .join("integrations");
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("unable to create {}", dir.display()))?;
    Ok(dir)
}

#[cfg(unix)]
fn restrict_permissions(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
        .with_context(|| format!("unable to restrict permissions on {}", path.display()))?;
    Ok(())
}

#[cfg(not(unix))]
fn restrict_permissions(_path: &Path) -> Result<()> {
    Ok(())
}

fn load_secret_key<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<[u8; 32]> {
    let path = secret_dir(app)?.join("secrets.key");
    if path.exists() {
        let bytes = std::fs::read(&path)
            .with_context(|| format!("unable to read {}", path.display()))?;
        ensure!(bytes.len() == 32, "invalid local secret key");
        let mut key = [0u8; 32];
        key.copy_from_slice(&bytes);
        return Ok(key);
    }

    let mut key = [0u8; 32];
    OsRng.fill_bytes(&mut key);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&path)
        .with_context(|| format!("unable to create {}", path.display()))?;
    file.write_all(&key)?;
    file.sync_all()?;
    restrict_permissions(&path)?;
    Ok(key)
}

fn read_secret_vault<R: Runtime>(app: &tauri::AppHandle<R>) -> Result<HashMap<String, String>> {
    let path = secret_dir(app)?.join("secrets.bin");
    if !path.exists() {
        return Ok(HashMap::new());
    }
    let bytes = std::fs::read(&path)
        .with_context(|| format!("unable to read {}", path.display()))?;
    ensure!(bytes.len() > 12, "local secret store is corrupted");
    let key = load_secret_key(app)?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| anyhow::anyhow!("invalid key"))?;
    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&bytes[..12]);
    let plaintext = cipher
        .decrypt(&Nonce::from(nonce), &bytes[12..])
        .map_err(|_| anyhow::anyhow!("unable to decrypt local secret store"))?;
    let values = serde_json::from_slice(&plaintext)
        .context("local secret store has an unsupported format")?;
    Ok(values)
}

fn write_secret_vault<R: Runtime>(
    app: &tauri::AppHandle<R>,
    values: &HashMap<String, String>,
) -> Result<()> {
    let dir = secret_dir(app)?;
    let path = dir.join("secrets.bin");
    let key = load_secret_key(app)?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| anyhow::anyhow!("invalid key"))?;
    let mut nonce = [0u8; 12];
    OsRng.fill_bytes(&mut nonce);
    let plaintext = serde_json::to_vec(values)?;
    let ciphertext = cipher
        .encrypt(&Nonce::from(nonce), plaintext.as_ref())
        .map_err(|_| anyhow::anyhow!("unable to encrypt local secret store"))?;
    let mut payload = Vec::with_capacity(12 + ciphertext.len());
    payload.extend_from_slice(&nonce);
    payload.extend_from_slice(&ciphertext);

    let temporary = dir.join("secrets.bin.tmp");
    {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temporary)?;
        file.write_all(&payload)?;
        file.sync_all()?;
    }
    restrict_permissions(&temporary)?;
    std::fs::rename(&temporary, &path)?;
    Ok(())
}

fn get_secret<R: Runtime>(app: &tauri::AppHandle<R>, name: &str) -> Result<Option<String>> {
    Ok(read_secret_vault(app)?.remove(name))
}

fn set_secret<R: Runtime>(app: &tauri::AppHandle<R>, name: &str, value: &str) -> Result<()> {
    ensure!(!value.trim().is_empty(), "secret must not be empty");
    let mut values = read_secret_vault(app)?;
    values.insert(name.to_string(), value.to_string());
    write_secret_vault(app, &values)
}

fn clear_secret<R: Runtime>(app: &tauri::AppHandle<R>, name: &str) -> Result<()> {
    let mut values = read_secret_vault(app)?;
    if values.remove(name).is_some() {
        write_secret_vault(app, &values)?;
    }
    Ok(())
}

fn normalize_api_key(value: &str) -> Result<String> {
    let trimmed = value.trim();
    ensure!(!trimmed.is_empty(), "API key must not be empty");
    ensure!(
        trimmed.len() <= 512 && !trimmed.chars().any(char::is_whitespace),
        "API key is not valid"
    );
    Ok(trimmed.to_string())
}

fn curseforge_key() -> Option<String> {
    (!CURSEFORGE_BUILTIN_API_KEY.is_empty())
        .then(|| CURSEFORGE_BUILTIN_API_KEY.to_string())
}

fn curseforge_endpoints(key: Option<String>) -> Vec<(&'static str, Option<String>)> {
    let mut endpoints = Vec::with_capacity(2);
    if let Some(key) = key {
        endpoints.push((CURSEFORGE_API, Some(key)));
    }
    endpoints.push((CURSEFORGE_PUBLIC_API, None));
    endpoints
}

fn curseforge_response_json(status: reqwest::StatusCode, body: &[u8]) -> Result<Value> {
    ensure!(body.len() <= MAX_JSON_BYTES, "CurseForge response is too large");
    if !status.is_success() {
        let detail = String::from_utf8_lossy(body);
        bail!(
            "CurseForge request failed (HTTP {status}): {}",
            detail.chars().take(400).collect::<String>()
        );
    }
    Ok(serde_json::from_slice(body).context("invalid CurseForge response")?)
}

async fn curseforge_get<R: Runtime>(
    _app: &tauri::AppHandle<R>,
    path: &str,
    params: &[(&str, String)],
) -> Result<Value> {
    let endpoints = curseforge_endpoints(curseforge_key());
    let client = http_client()?;
    let last_index = endpoints.len() - 1;
    for (index, (base, key)) in endpoints.iter().enumerate() {
        let mut request = client
            .get(format!("{base}{path}"))
            .timeout(CURSEFORGE_API_TIMEOUT)
            .header("Accept", "application/json");
        if let Some(key) = key {
            request = request.header("x-api-key", key);
        }
        if !params.is_empty() {
            request = request.query(params);
        }
        let response = match request.send().await {
            Ok(response) => response,
            Err(error) if index < last_index => {
                let _ = error;
                continue;
            }
            Err(error) => return Err(error).context("CurseForge request failed")?,
        };
        let status = response.status();
        let body = response.bytes().await?;
        let can_fallback = index < last_index
            && matches!(status.as_u16(), 401 | 403 | 404 | 429 | 500 | 502 | 503 | 504);
        if can_fallback {
            continue;
        }
        return curseforge_response_json(status, &body);
    }
    bail!("CurseForge request failed")
}

async fn curseforge_post<R: Runtime>(
    _app: &tauri::AppHandle<R>,
    path: &str,
    body: Value,
) -> Result<Value> {
    let endpoints = curseforge_endpoints(curseforge_key());
    let client = http_client()?;
    let last_index = endpoints.len() - 1;
    for (index, (base, key)) in endpoints.iter().enumerate() {
        let mut request = client
            .post(format!("{base}{path}"))
            .timeout(CURSEFORGE_API_TIMEOUT)
            .header("Accept", "application/json")
            .json(&body);
        if let Some(key) = key {
            request = request.header("x-api-key", key);
        }
        let response = match request.send().await {
            Ok(response) => response,
            Err(error) if index < last_index => {
                let _ = error;
                continue;
            }
            Err(error) => return Err(error).context("CurseForge request failed")?,
        };
        let status = response.status();
        let response_body = response.bytes().await?;
        let can_fallback = index < last_index
            && matches!(status.as_u16(), 401 | 403 | 404 | 429 | 500 | 502 | 503 | 504);
        if can_fallback {
            continue;
        }
        return curseforge_response_json(status, &response_body);
    }
    bail!("CurseForge request failed")
}

fn value_u64(value: &Value, key: &str) -> Option<u64> {
    value.get(key).and_then(Value::as_u64)
}

fn value_str<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

async fn curseforge_file_info<R: Runtime>(
    app: &tauri::AppHandle<R>,
    mod_id: u64,
    file_id: u64,
) -> Result<Value> {
    let response = curseforge_get(
        app,
        &format!("/mods/{mod_id}/files/{file_id}"),
        &[],
    )
    .await?;
    Ok(response
        .get("data")
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("CurseForge returned no file data"))?)
}

async fn resolve_download_url<R: Runtime>(
    app: &tauri::AppHandle<R>,
    mod_id: u64,
    file_id: u64,
    file: &Value,
) -> Result<Option<String>> {
    if let Some(url) = value_str(file, "downloadUrl") {
        return Ok(Some(url.to_string()));
    }
    let response = curseforge_get(
        app,
        &format!("/mods/{mod_id}/files/{file_id}/download-url"),
        &[],
    )
    .await?;
    Ok(response
        .get("data")
        .and_then(Value::as_str)
        .map(str::to_string))
}

async fn download_file(url: &str) -> Result<(Vec<u8>, PathBuf)> {
    let url = validate_remote_url(url)?;
    let response = http_client()?
        .get(url)
        .send()
        .await
        .context("unable to download file")?;
    let status = response.status();
    ensure!(
        status.is_success(),
        "file download failed with HTTP {status}"
    );
    let bytes = response.bytes().await.context("unable to read download")?;
    ensure!(
        bytes.len() <= MAX_DOWNLOAD_BYTES,
        "downloaded file is too large"
    );

    let dir = std::env::temp_dir().join("modrinth-app-integrations");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(format!(
        "download-{}-{}",
        std::process::id(),
        rand_suffix()
    ));
    std::fs::write(&path, &bytes)?;
    Ok((bytes.to_vec(), path))
}

fn rand_suffix() -> String {
    let mut bytes = [0u8; 8];
    OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn safe_download_name(raw: &str, fallback: &str) -> String {
    let name = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
    let cleaned: String = name
        .chars()
        .filter(|character| !character.is_control())
        .collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        fallback.to_string()
    } else {
        cleaned
    }
}

fn sha1_hex(bytes: &[u8]) -> String {
    Sha1::from(bytes).hexdigest()
}

#[tauri::command]
pub async fn curseforge_search<R: Runtime>(
    app: tauri::AppHandle<R>,
    request: Value,
) -> Result<Value> {
    let mut params: Vec<(&str, String)> = vec![("gameId", MINECRAFT_GAME_ID.to_string())];
    let string_fields = [
        ("searchFilter", "searchFilter"),
        ("gameVersion", "gameVersion"),
        ("sortOrder", "sortOrder"),
        ("slug", "slug"),
    ];
    for (source, target) in string_fields {
        if let Some(value) = request.get(source).and_then(Value::as_str) {
            if !value.trim().is_empty() {
                params.push((target, value.to_string()));
            }
        }
    }
    for source in [
        "classId",
        "categoryId",
        "modLoaderType",
        "index",
        "pageSize",
        "sortField",
    ] {
        if let Some(value) = request.get(source).and_then(Value::as_u64) {
            params.push((source, value.to_string()));
        }
    }
    curseforge_get(&app, "/mods/search", &params).await
}

#[tauri::command]
pub async fn curseforge_get_mod<R: Runtime>(
    app: tauri::AppHandle<R>,
    mod_id: u64,
) -> Result<Value> {
    curseforge_get(&app, &format!("/mods/{mod_id}"), &[]).await
}

/// Loads several projects with one request per 100 projects.
#[tauri::command]
pub async fn curseforge_get_mods<R: Runtime>(
    app: tauri::AppHandle<R>,
    mod_ids: Vec<u64>,
) -> Result<Vec<Value>> {
    let mut mods = Vec::with_capacity(mod_ids.len());
    for chunk in mod_ids.chunks(100) {
        let mut response =
            curseforge_post(&app, "/mods", json!({ "modIds": chunk })).await?;
        if let Some(Value::Array(data)) = response.get_mut("data").map(Value::take) {
            mods.extend(data);
        }
    }
    Ok(mods)
}

/// Returns the changelog of a file as HTML.
#[tauri::command]
pub async fn curseforge_get_changelog<R: Runtime>(
    app: tauri::AppHandle<R>,
    mod_id: u64,
    file_id: u64,
) -> Result<String> {
    let response = curseforge_get(
        &app,
        &format!("/mods/{mod_id}/files/{file_id}/changelog"),
        &[],
    )
    .await?;
    Ok(value_str(&response, "data").unwrap_or_default().to_string())
}

#[tauri::command]
pub async fn curseforge_get_categories<R: Runtime>(
    app: tauri::AppHandle<R>,
    class_id: Option<u64>,
) -> Result<Value> {
    let mut params = vec![("gameId", MINECRAFT_GAME_ID.to_string())];
    if let Some(class_id) = class_id {
        params.push(("classId", class_id.to_string()));
    }
    curseforge_get(&app, "/categories", &params).await
}

#[tauri::command]
pub async fn curseforge_get_files<R: Runtime>(
    app: tauri::AppHandle<R>,
    mod_id: u64,
    game_version: Option<String>,
    mod_loader_type: Option<u64>,
    index: Option<u64>,
    page_size: Option<u64>,
) -> Result<Value> {
    let mut params = Vec::new();
    if let Some(game_version) = game_version.filter(|value| !value.trim().is_empty()) {
        params.push(("gameVersion", game_version));
    }
    if let Some(mod_loader_type) = mod_loader_type.filter(|value| *value > 0) {
        params.push(("modLoaderType", mod_loader_type.to_string()));
    }
    if let Some(index) = index {
        params.push(("index", index.to_string()));
    }
    if let Some(page_size) = page_size {
        params.push(("pageSize", page_size.to_string()));
    }
    curseforge_get(&app, &format!("/mods/{mod_id}/files"), &params).await
}

#[tauri::command]
pub async fn curseforge_get_file<R: Runtime>(
    app: tauri::AppHandle<R>,
    mod_id: u64,
    file_id: u64,
) -> Result<Value> {
    curseforge_file_info(&app, mod_id, file_id).await
}

fn parse_curseforge_project_type(project_type: &str) -> Result<ProjectType> {
    Ok(match project_type {
        "mod" => ProjectType::Mod,
        "datapack" => ProjectType::DataPack,
        "resourcepack" => ProjectType::ResourcePack,
        "shader" | "shaderpack" => ProjectType::ShaderPack,
        other => bail!("unsupported CurseForge project type: {other}"),
    })
}

/// Downloads a CurseForge file, checks it, adds it to the instance through the
/// regular content system and records its CurseForge origin.
async fn install_curseforge_file<R: Runtime>(
    app: &tauri::AppHandle<R>,
    instance_id: &str,
    mod_id: u64,
    file_id: u64,
    project_type: &str,
) -> Result<String> {
    let content_type = parse_curseforge_project_type(project_type)?;

    let started = Instant::now();
    let mod_path = format!("/mods/{mod_id}");
    let (mod_response, file) = tokio::try_join!(
        curseforge_get(app, &mod_path, &[]),
        curseforge_file_info(app, mod_id, file_id),
    )?;
    let mod_data = mod_response
        .get("data")
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("CurseForge project not found"))?;
    if mod_data.get("allowModDistribution") == Some(&Value::Bool(false)) {
        let website = mod_data
            .pointer("/links/websiteUrl")
            .and_then(Value::as_str)
            .unwrap_or("the CurseForge website");
        bail!(
            "The author has disabled third-party downloads for this project. Download it manually from {website}."
        );
    }

    ensure!(
        value_u64(&file, "modId") == Some(mod_id),
        "the selected file does not belong to this project"
    );
    if file.get("isAvailable") == Some(&Value::Bool(false)) {
        bail!("This CurseForge file is not available for download");
    }
    let download_url = resolve_download_url(app, mod_id, file_id, &file)
        .await?
        .ok_or_else(|| {
            anyhow::anyhow!(
                "CurseForge did not provide a download URL. The author may have disabled third-party downloads."
            )
        })?;

    let info_loaded = started.elapsed();
    let (bytes, temporary) = download_file(&download_url).await?;
    let downloaded = started.elapsed();
    let sha1 = sha1_hex(&bytes);
    let checked = (|| -> Result<()> {
        if let Some(expected) = file.pointer("/hashes/sha1").and_then(Value::as_str) {
            ensure!(
                sha1.eq_ignore_ascii_case(expected),
                "downloaded file failed its SHA-1 integrity check"
            );
        }
        if let Some(expected_size) = value_u64(&file, "fileLength") {
            ensure!(
                bytes.len() as u64 == expected_size,
                "downloaded file has an unexpected size"
            );
        }
        Ok(())
    })();
    if let Err(error) = checked {
        let _ = std::fs::remove_file(&temporary);
        return Err(error);
    }

    let file_name = safe_download_name(
        value_str(&file, "fileName").unwrap_or("curseforge-download"),
        "curseforge-download",
    );
    let directory = temporary.with_file_name(format!(
        "curseforge-{mod_id}-{file_id}-{}",
        rand_suffix()
    ));
    std::fs::create_dir_all(&directory)?;
    let named = directory.join(&file_name);
    std::fs::rename(&temporary, &named)?;

    let installed = theseus::instance::add_project_from_path(
        instance_id,
        &named,
        Some(content_type),
    )
    .await;
    let _ = std::fs::remove_dir_all(&directory);
    let installed = installed?;
    tracing::info!(
        "Installed {file_name} from CurseForge ({} bytes): info {} ms, download {} ms, adding {} ms",
        bytes.len(),
        info_loaded.as_millis(),
        (downloaded - info_loaded).as_millis(),
        (started.elapsed() - downloaded).as_millis()
    );

    let origin = CurseForgeOrigin {
        project_id: mod_id,
        file_id,
        project_type: project_type.to_string(),
        project_name: value_str(&mod_data, "name").unwrap_or(&file_name).to_string(),
        project_slug: value_str(&mod_data, "slug").map(str::to_string),
        icon_url: mod_data
            .pointer("/logo/thumbnailUrl")
            .or_else(|| mod_data.pointer("/logo/url"))
            .and_then(Value::as_str)
            .map(str::to_string),
        file_name: file_name.clone(),
        display_name: value_str(&file, "displayName").unwrap_or(&file_name).to_string(),
        release_type: value_u64(&file, "releaseType")
            .and_then(|value| u8::try_from(value).ok())
            .unwrap_or(1),
        date_published: value_str(&file, "fileDate").map(str::to_string),
    };
    if let Err(error) = theseus::instance::record_curseforge_origin(&sha1, &origin).await {
        tracing::warn!("Failed to record CurseForge origin of {file_name}: {error}");
    }

    Ok(installed)
}

#[tauri::command]
pub async fn curseforge_install_file<R: Runtime>(
    app: tauri::AppHandle<R>,
    instance_id: String,
    mod_id: u64,
    file_id: u64,
    project_type: String,
) -> Result<String> {
    install_curseforge_file(&app, &instance_id, mod_id, file_id, &project_type).await
}

/// Replaces an installed CurseForge file with another file of the same
/// CurseForge project, keeping it disabled if it was disabled.
#[tauri::command]
pub async fn curseforge_update_file<R: Runtime>(
    app: tauri::AppHandle<R>,
    instance_id: String,
    project_path: String,
    mod_id: u64,
    file_id: u64,
    project_type: String,
) -> Result<String> {
    let installed =
        install_curseforge_file(&app, &instance_id, mod_id, file_id, &project_type).await?;
    if installed == project_path {
        return Ok(installed);
    }
    theseus::instance::remove_project(&instance_id, &project_path).await?;
    if project_path.ends_with(".disabled") {
        return Ok(theseus::instance::toggle_disable_project(
            &instance_id,
            &installed,
            Some(false),
        )
        .await?);
    }
    Ok(installed)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeInstalledFile {
    hash: String,
    project_id: u64,
    file_id: u64,
    project_type: String,
    release_type: Option<u8>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeAvailableUpdate {
    hash: String,
    project_id: u64,
    file_id: u64,
    display_name: String,
    file_name: String,
    release_type: u8,
    file_date: Option<String>,
}

const CURSEFORGE_LOADER_NAMES: &[(&str, u64)] =
    &[("forge", 1), ("fabric", 4), ("quilt", 5), ("neoforge", 6)];

/// Loaders whose files an instance with `loader` can run. Quilt runs Fabric
/// mods as well.
fn compatible_curseforge_loaders(loader: &str) -> &'static [&'static str] {
    match loader {
        "forge" => &["forge"],
        "neoforge" => &["neoforge"],
        "fabric" => &["fabric"],
        "quilt" => &["quilt", "fabric"],
        _ => &[],
    }
}

/// Picks the newest file of the project that fits the instance and is not
/// less stable than the installed file.
fn pick_curseforge_update(
    installed: &CurseForgeInstalledFile,
    files: &[Value],
    game_version: &str,
    loader: &str,
) -> Option<CurseForgeAvailableUpdate> {
    let max_release_type = installed.release_type.unwrap_or(1).max(1);
    files
        .iter()
        .filter(|file| value_u64(file, "modId") == Some(installed.project_id))
        .filter(|file| file.get("isAvailable") != Some(&Value::Bool(false)))
        .filter(|file| file.get("isServerPack") != Some(&Value::Bool(true)))
        .filter(|file| {
            value_u64(file, "releaseType")
                .is_some_and(|release_type| release_type <= u64::from(max_release_type))
        })
        .filter(|file| {
            let versions: Vec<String> = file
                .get("gameVersions")
                .and_then(Value::as_array)
                .map(|values| {
                    values
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_lowercase)
                        .collect()
                })
                .unwrap_or_default();
            if !versions.iter().any(|version| version == &game_version.to_lowercase()) {
                return false;
            }
            if installed.project_type != "mod" {
                return true;
            }
            let file_loaders: Vec<&str> = CURSEFORGE_LOADER_NAMES
                .iter()
                .map(|(name, _)| *name)
                .filter(|name| versions.iter().any(|version| version == name))
                .collect();
            file_loaders.is_empty()
                || file_loaders
                    .iter()
                    .any(|name| compatible_curseforge_loaders(loader).contains(name))
        })
        .filter_map(|file| Some((value_u64(file, "id")?, file)))
        .filter(|(id, _)| *id > installed.file_id)
        .max_by_key(|(id, _)| *id)
        .map(|(id, file)| CurseForgeAvailableUpdate {
            hash: installed.hash.clone(),
            project_id: installed.project_id,
            file_id: id,
            display_name: value_str(file, "displayName")
                .or_else(|| value_str(file, "fileName"))
                .unwrap_or_default()
                .to_string(),
            file_name: value_str(file, "fileName").unwrap_or_default().to_string(),
            release_type: value_u64(file, "releaseType")
                .and_then(|value| u8::try_from(value).ok())
                .unwrap_or(1),
            file_date: value_str(file, "fileDate").map(str::to_string),
        })
}

/// Looks for newer files of CurseForge projects on CurseForge itself, for the
/// game version and loader of the instance.
#[tauri::command]
pub async fn curseforge_find_updates<R: Runtime>(
    app: tauri::AppHandle<R>,
    game_version: String,
    loader: String,
    files: Vec<CurseForgeInstalledFile>,
) -> Result<Vec<CurseForgeAvailableUpdate>> {
    let mut updates = Vec::new();
    let mut failures = 0;
    let total = files.len();
    let mut files = files.into_iter();
    loop {
        let batch: Vec<_> = files.by_ref().take(8).collect();
        if batch.is_empty() {
            break;
        }
        let mut tasks = tokio::task::JoinSet::new();
        for installed in batch {
            let app = app.clone();
            let game_version = game_version.clone();
            let loader = loader.clone();
            tasks.spawn(async move {
                let mut params = vec![
                    ("gameVersion", game_version.clone()),
                    ("pageSize", "50".to_string()),
                ];
                if installed.project_type == "mod"
                    && let Some((_, loader_type)) = CURSEFORGE_LOADER_NAMES
                        .iter()
                        .find(|(name, _)| *name == loader)
                    && loader != "quilt"
                {
                    params.push(("modLoaderType", loader_type.to_string()));
                }
                let response = curseforge_get(
                    &app,
                    &format!("/mods/{}/files", installed.project_id),
                    &params,
                )
                .await?;
                let files = response
                    .get("data")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                Ok::<_, CommandError>(pick_curseforge_update(
                    &installed,
                    &files,
                    &game_version,
                    &loader,
                ))
            });
        }
        while let Some(result) = tasks.join_next().await {
            match result {
                Ok(Ok(update)) => updates.extend(update),
                Ok(Err(error)) => {
                    failures += 1;
                    tracing::warn!("Failed to check CurseForge updates: {error:?}");
                }
                Err(error) => {
                    failures += 1;
                    tracing::warn!("CurseForge update check task failed: {error}");
                }
            }
        }
    }
    if total > 0 && failures == total {
        bail!("Could not reach CurseForge to check for updates");
    }
    Ok(updates)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfLoader {
    id: String,
    #[serde(default)]
    primary: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfMinecraft {
    version: String,
    #[serde(default)]
    mod_loaders: Vec<CfLoader>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfManifestFile {
    #[serde(rename = "projectID")]
    project_id: u64,
    #[serde(rename = "fileID")]
    file_id: u64,
    #[serde(default = "default_required")]
    required: bool,
}

fn default_required() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfManifest {
    name: Option<String>,
    version: Option<String>,
    minecraft: CfMinecraft,
    #[serde(default)]
    files: Vec<CfManifestFile>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeRestrictedFile {
    name: String,
    url: Option<String>,
    project_id: u64,
    file_id: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgePreparedPack {
    mrpack_path: String,
    name: String,
    version: String,
    game_version: String,
    loader: String,
    loader_version: Option<String>,
    file_count: usize,
    skipped_files: Vec<CurseForgeRestrictedFile>,
}

fn parse_loader(manifest: &CfManifest) -> (String, Option<String>) {
    let loader = manifest
        .minecraft
        .mod_loaders
        .iter()
        .find(|loader| loader.primary)
        .or_else(|| manifest.minecraft.mod_loaders.first());
    let Some(loader) = loader else {
        return ("vanilla".to_string(), None);
    };
    let id = loader.id.trim();
    let Some((name, version)) = id.split_once('-') else {
        return ("vanilla".to_string(), None);
    };
    let name = match name.to_ascii_lowercase().as_str() {
        "forge" => "forge",
        "neoforge" => "neoforge",
        "fabric" => "fabric",
        "quilt" => "quilt",
        _ => return ("vanilla".to_string(), None),
    };
    let version = version
        .strip_prefix(&format!("{}-", manifest.minecraft.version))
        .unwrap_or(version);
    (
        name.to_string(),
        (!version.is_empty()).then(|| version.to_string()),
    )
}

fn loader_dependency_key(loader: &str) -> Option<&'static str> {
    match loader {
        "forge" => Some("forge"),
        "neoforge" => Some("neoforge"),
        "fabric" => Some("fabric-loader"),
        "quilt" => Some("quilt-loader"),
        _ => None,
    }
}

fn class_id_folder(class_id: Option<u64>) -> &'static str {
    match class_id {
        Some(12) => "resourcepacks",
        Some(6552) => "shaderpacks",
        Some(6945) => "datapacks",
        _ => "mods",
    }
}

fn is_safe_relative_zip_path(path: &str) -> bool {
    !path.starts_with('/')
        && !path.contains('\\')
        && !path.split('/').any(|component| {
            component.is_empty()
                || component == "."
                || component == ".."
                || component.contains(':')
        })
}

fn read_zip_file<R: Read + std::io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    name: &str,
    limit: usize,
) -> Result<Vec<u8>> {
    let mut entry = archive
        .by_name(name)
        .with_context(|| format!("{name} is missing from the modpack archive"))?;
    ensure!(entry.size() <= limit as u64, "{name} is too large");
    let mut bytes = Vec::with_capacity(entry.size() as usize);
    entry.read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn zip_file_options() -> zip::write::SimpleFileOptions {
    zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)
}

#[tauri::command]
pub async fn curseforge_prepare_modpack<R: Runtime>(
    app: tauri::AppHandle<R>,
    mod_id: u64,
    file_id: u64,
) -> Result<CurseForgePreparedPack> {
    let mod_data = curseforge_get(&app, &format!("/mods/{mod_id}"), &[])
        .await?
        .get("data")
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("CurseForge project not found"))?;
    if mod_data.get("allowModDistribution") == Some(&Value::Bool(false)) {
        let website = mod_data
            .pointer("/links/websiteUrl")
            .and_then(Value::as_str)
            .unwrap_or("the CurseForge website");
        bail!(
            "The author has disabled third-party downloads for this modpack. Download it manually from {website}."
        );
    }
    let file = curseforge_file_info(&app, mod_id, file_id).await?;
    ensure!(
        value_u64(&file, "modId") == Some(mod_id),
        "the selected modpack file does not belong to this project"
    );
    if file.get("isAvailable") == Some(&Value::Bool(false)) {
        bail!("This modpack file is not available for download");
    }
    let download_url = resolve_download_url(&app, mod_id, file_id, &file)
        .await?
        .ok_or_else(|| anyhow::anyhow!("CurseForge did not provide a download URL for this modpack"))?;

    let (bytes, temporary) = download_file(&download_url).await?;
    if let Some(expected) = file.pointer("/hashes/sha1").and_then(Value::as_str) {
        ensure!(
            sha1_hex(&bytes).eq_ignore_ascii_case(expected),
            "downloaded modpack failed its SHA-1 integrity check"
        );
    }
    let _ = std::fs::remove_file(&temporary);

    let reader = std::io::Cursor::new(&bytes);
    let mut source = zip::ZipArchive::new(reader).context("modpack is not a valid zip archive")?;
    ensure!(
        source.file_names().any(|name| name == "manifest.json"),
        "the archive does not contain a CurseForge manifest.json"
    );
    let manifest_bytes = read_zip_file(&mut source, "manifest.json", 8 * 1024 * 1024)?;
    let manifest: CfManifest =
        serde_json::from_slice(&manifest_bytes).context("invalid CurseForge manifest")?;
    let (loader, loader_version) = parse_loader(&manifest);

    let file_ids = manifest
        .files
        .iter()
        .map(|file| file.file_id)
        .collect::<Vec<_>>();
    let project_ids = manifest
        .files
        .iter()
        .map(|file| file.project_id)
        .collect::<Vec<_>>();

    let mut file_data = HashMap::<u64, Value>::new();
    let mut mod_data_by_id = HashMap::<u64, Value>::new();
    for chunk in file_ids.chunks(100) {
        let response = curseforge_post(
            &app,
            "/mods/files",
            json!({ "fileIds": chunk }),
        )
        .await?;
        if let Some(data) = response.get("data").and_then(Value::as_array) {
            for item in data {
                if let Some(id) = value_u64(item, "id") {
                    file_data.insert(id, item.clone());
                }
            }
        }
    }
    let distinct_projects = {
        let mut ids = project_ids.clone();
        ids.sort_unstable();
        ids.dedup();
        ids
    };
    for chunk in distinct_projects.chunks(100) {
        let response = curseforge_post(
            &app,
            "/mods",
            json!({ "modIds": chunk }),
        )
        .await?;
        if let Some(data) = response.get("data").and_then(Value::as_array) {
            for item in data {
                if let Some(id) = value_u64(item, "id") {
                    mod_data_by_id.insert(id, item.clone());
                }
            }
        }
    }

    let mut pack_files = Vec::new();
    let mut skipped_files = Vec::new();
    let mut used_paths = std::collections::HashSet::new();
    for manifest_file in &manifest.files {
        let Some(file_info) = file_data.get(&manifest_file.file_id) else {
            skipped_files.push(CurseForgeRestrictedFile {
                name: format!(
                    "file {} from project {}",
                    manifest_file.file_id, manifest_file.project_id
                ),
                url: None,
                project_id: manifest_file.project_id,
                file_id: manifest_file.file_id,
            });
            continue;
        };
        let project = mod_data_by_id.get(&manifest_file.project_id);
        let distribution_allowed = project
            .and_then(|project| project.get("allowModDistribution"))
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let download_url = file_info
            .get("downloadUrl")
            .and_then(Value::as_str)
            .map(str::to_string);
        let available = file_info
            .get("isAvailable")
            .and_then(Value::as_bool)
            .unwrap_or(true);

        if !distribution_allowed || !available || download_url.is_none() {
            let website = project
                .and_then(|project| project.pointer("/links/websiteUrl"))
                .and_then(Value::as_str)
                .map(str::to_string);
            skipped_files.push(CurseForgeRestrictedFile {
                name: project
                    .and_then(|project| value_str(project, "name"))
                    .unwrap_or("CurseForge project")
                    .to_string(),
                url: website,
                project_id: manifest_file.project_id,
                file_id: manifest_file.file_id,
            });
            continue;
        }

        let class_id = project.and_then(|project| value_u64(project, "classId"));
        let folder = class_id_folder(class_id);
        let file_name = safe_download_name(
            value_str(file_info, "fileName").unwrap_or("download"),
            &format!("file-{}", manifest_file.file_id),
        );
        let mut path = format!("{folder}/{file_name}");
        let mut suffix = 1u32;
        while !used_paths.insert(path.clone()) {
            path = format!("{folder}/{suffix}-{file_name}");
            suffix += 1;
        }

        let mut hashes = serde_json::Map::new();
        for algorithm in ["sha1", "sha512"] {
            if let Some(hash) = file_info
                .pointer(&format!("/hashes/{algorithm}"))
                .and_then(Value::as_str)
            {
                hashes.insert(algorithm.to_string(), Value::String(hash.to_string()));
            }
        }
        let file_size = value_u64(file_info, "fileLength").unwrap_or(0).min(u32::MAX as u64);
        pack_files.push(json!({
            "path": path,
            "hashes": hashes,
            "downloads": [download_url],
            "fileSize": file_size,
            "env": {
                "client": if manifest_file.required { "required" } else { "optional" },
                "server": if manifest_file.required { "required" } else { "optional" }
            }
        }));

        let content_type = match class_id {
            Some(6) => Some("mod"),
            Some(12) => Some("resourcepack"),
            Some(6552) => Some("shader"),
            Some(6945) => Some("datapack"),
            _ => None,
        };
        if let (Some(content_type), Some(sha1)) = (
            content_type,
            file_info.pointer("/hashes/sha1").and_then(Value::as_str),
        ) {
            let origin = CurseForgeOrigin {
                project_id: manifest_file.project_id,
                file_id: manifest_file.file_id,
                project_type: content_type.to_string(),
                project_name: project
                    .and_then(|project| value_str(project, "name"))
                    .unwrap_or(&file_name)
                    .to_string(),
                project_slug: project
                    .and_then(|project| value_str(project, "slug"))
                    .map(str::to_string),
                icon_url: project
                    .and_then(|project| {
                        project
                            .pointer("/logo/thumbnailUrl")
                            .or_else(|| project.pointer("/logo/url"))
                    })
                    .and_then(Value::as_str)
                    .map(str::to_string),
                file_name: file_name.clone(),
                display_name: value_str(file_info, "displayName")
                    .unwrap_or(&file_name)
                    .to_string(),
                release_type: value_u64(file_info, "releaseType")
                    .and_then(|value| u8::try_from(value).ok())
                    .unwrap_or(1),
                date_published: value_str(file_info, "fileDate").map(str::to_string),
            };
            if let Err(error) = theseus::instance::record_curseforge_origin(sha1, &origin).await {
                tracing::warn!("Failed to record CurseForge origin of {file_name}: {error}");
            }
        }
    }

    let mut dependencies = serde_json::Map::new();
    dependencies.insert(
        "minecraft".to_string(),
        Value::String(manifest.minecraft.version.clone()),
    );
    if let Some(key) = loader_dependency_key(&loader) {
        if let Some(version) = &loader_version {
            dependencies.insert(key.to_string(), Value::String(version.clone()));
        }
    }

    let pack_name = manifest
        .name
        .clone()
        .or_else(|| mod_data.get("name").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_else(|| "CurseForge modpack".to_string());
    let pack_version = manifest
        .version
        .clone()
        .or_else(|| value_str(&file, "displayName").map(str::to_string))
        .unwrap_or_else(|| "1.0.0".to_string());

    let pack_json = json!({
        "formatVersion": 1,
        "game": "minecraft",
        "versionId": pack_version,
        "name": pack_name,
        "files": pack_files,
        "dependencies": dependencies
    });

    let dir = std::env::temp_dir().join("modrinth-app-curseforge");
    std::fs::create_dir_all(&dir)?;
    let mrpack_path = dir.join(format!("cf-{mod_id}-{file_id}.mrpack"));
    let output = std::fs::File::create(&mrpack_path)?;
    let mut writer = zip::ZipWriter::new(output);

    writer.start_file("modrinth.index.json", zip_file_options())?;
    writer.write_all(&serde_json::to_vec_pretty(&pack_json)?)?;

    let mut override_paths = Vec::new();
    for name in source.file_names() {
        if let Some(relative) = name
            .strip_prefix("overrides/")
            .or_else(|| name.strip_prefix("client-overrides/"))
        {
            if relative.is_empty() || name.ends_with('/') {
                continue;
            }
            if !is_safe_relative_zip_path(relative) {
                bail!("modpack contains an unsafe override path: {name}");
            }
            override_paths.push((name.to_string(), relative.to_string()));
        }
    }
    for (archive_name, relative) in override_paths {
        let mut entry = source.by_name(&archive_name)?;
        ensure!(
            entry.size() <= MAX_DOWNLOAD_BYTES as u64,
            "modpack override is too large: {archive_name}"
        );
        let mut buffer = Vec::with_capacity(entry.size() as usize);
        entry.read_to_end(&mut buffer)?;
        writer.start_file(format!("overrides/{relative}"), zip_file_options())?;
        writer.write_all(&buffer)?;
    }

    writer.start_file("overrides/.curseforge/manifest.json", zip_file_options())?;
    writer.write_all(&manifest_bytes)?;
    writer.finish()?;

    Ok(CurseForgePreparedPack {
        mrpack_path: mrpack_path.to_string_lossy().into_owned(),
        name: pack_name.clone(),
        version: pack_version,
        game_version: manifest.minecraft.version.clone(),
        loader: loader.clone(),
        loader_version,
        file_count: pack_files.len(),
        skipped_files,
    })
}

#[tauri::command]
pub async fn ai_has_api_key<R: Runtime>(app: tauri::AppHandle<R>) -> Result<bool> {
    Ok(get_secret(&app, "ai_api_key")?.is_some())
}

#[tauri::command]
pub async fn ai_set_api_key<R: Runtime>(
    app: tauri::AppHandle<R>,
    api_key: String,
) -> Result<()> {
    let api_key = normalize_api_key(&api_key)?;
    set_secret(&app, "ai_api_key", &api_key)
}

#[tauri::command]
pub async fn ai_clear_api_key<R: Runtime>(
    app: tauri::AppHandle<R>,
) -> Result<()> {
    clear_secret(&app, "ai_api_key")
}

#[derive(Deserialize, Serialize, Clone)]
pub struct AiMessage {
    pub role: String,
    pub content: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiChatRequest {
    pub provider: String,
    pub base_url: String,
    pub model: String,
    pub messages: Vec<AiMessage>,
    pub system: Option<String>,
    pub temperature: Option<f32>,
    pub max_tokens: Option<u32>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiChatResponse {
    pub content: String,
    pub model: Option<String>,
}

fn openai_endpoint(base_url: &str) -> String {
    let base = base_url.trim_end_matches('/');
    if base.ends_with("/chat/completions") {
        base.to_string()
    } else {
        format!("{base}/chat/completions")
    }
}

fn anthropic_endpoint(base_url: &str) -> String {
    let base = base_url.trim_end_matches('/');
    if base.ends_with("/messages") {
        base.to_string()
    } else if base.ends_with("/v1") {
        format!("{base}/messages")
    } else {
        format!("{base}/v1/messages")
    }
}

fn validate_messages(messages: &[AiMessage]) -> Result<()> {
    ensure!(!messages.is_empty(), "no messages were provided");
    ensure!(messages.len() <= 100, "too many messages");
    for message in messages {
        ensure!(
            matches!(message.role.as_str(), "system" | "user" | "assistant"),
            "invalid message role"
        );
        ensure!(
            message.content.len() <= 200_000,
            "message is too long"
        );
    }
    Ok(())
}

async fn ai_request<R: Runtime>(
    app: &tauri::AppHandle<R>,
    request: AiChatRequest,
) -> Result<AiChatResponse> {
    validate_messages(&request.messages)?;
    ensure!(!request.model.trim().is_empty(), "no AI model is configured");
    let endpoint = match request.provider.as_str() {
        "openai" | "openai-compatible" | "custom" => openai_endpoint(&request.base_url),
        "anthropic" => anthropic_endpoint(&request.base_url),
        other => bail!("unsupported AI provider: {other}"),
    };
    let endpoint = validate_remote_url(&endpoint)?;
    let api_key = get_secret(app, "ai_api_key")?;

    let client = http_client()?;
    let response = if request.provider == "anthropic" {
        let mut messages = request.messages.clone();
        let system = request
            .system
            .clone()
            .or_else(|| {
                messages
                    .first()
                    .filter(|message| message.role == "system")
                    .map(|message| message.content.clone())
            });
        messages.retain(|message| message.role != "system");
        let mut body = json!({
            "model": request.model,
            "max_tokens": request.max_tokens.unwrap_or(1024),
            "temperature": request.temperature.unwrap_or(0.2),
            "messages": messages,
        });
        if let Some(system) = system.filter(|value| !value.trim().is_empty()) {
            body["system"] = Value::String(system);
        }
        let mut builder = client
            .post(endpoint)
            .header("anthropic-version", "2023-06-01")
            .header("Content-Type", "application/json")
            .json(&body);
        if let Some(key) = &api_key {
            builder = builder.header("x-api-key", key);
        }
        builder.send().await.context("AI request failed")?
    } else {
        let mut messages = request.messages.clone();
        if let Some(system) = &request.system {
            if !messages.iter().any(|message| message.role == "system") {
                messages.insert(
                    0,
                    AiMessage {
                        role: "system".to_string(),
                        content: system.clone(),
                    },
                );
            }
        }
        let body = json!({
            "model": request.model,
            "messages": messages,
            "temperature": request.temperature.unwrap_or(0.2),
            "max_tokens": request.max_tokens.unwrap_or(1024),
        });
        let mut builder = client
            .post(endpoint)
            .header("Content-Type", "application/json")
            .json(&body);
        if let Some(key) = &api_key {
            builder = builder.bearer_auth(key);
        }
        builder.send().await.context("AI request failed")?
    };

    let status = response.status();
    let body = response.bytes().await?;
    ensure!(body.len() <= MAX_JSON_BYTES, "AI response is too large");
    if !status.is_success() {
        let detail = String::from_utf8_lossy(&body);
        bail!(
            "AI request failed (HTTP {status}): {}",
            detail.chars().take(500).collect::<String>()
        );
    }
    let value: Value = serde_json::from_slice(&body).context("invalid AI response")?;

    let content = if request.provider == "anthropic" {
        value
            .get("content")
            .and_then(Value::as_array)
            .map(|blocks| {
                blocks
                    .iter()
                    .filter_map(|block| block.get("text").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default()
    } else {
        value
            .pointer("/choices/0/message/content")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };

    ensure!(!content.trim().is_empty(), "the AI provider returned an empty response");
    Ok(AiChatResponse {
        content,
        model: value
            .get("model")
            .and_then(Value::as_str)
            .map(str::to_string),
    })
}

#[tauri::command]
pub async fn ai_chat<R: Runtime>(
    app: tauri::AppHandle<R>,
    request: AiChatRequest,
) -> Result<AiChatResponse> {
    ai_request(&app, request).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_urls_require_https_except_loopback() {
        assert!(validate_remote_url("https://api.curseforge.com/v1").is_ok());
        assert!(validate_remote_url("http://localhost:8080/v1").is_ok());
        assert!(validate_remote_url("http://127.0.0.1:8080/v1").is_ok());
        assert!(validate_remote_url("http://[::1]:8080/v1").is_ok());
        assert!(validate_remote_url("http://example.com/v1").is_err());
        assert!(validate_remote_url("ftp://example.com/file").is_err());
        assert!(validate_remote_url("https://user:pass@example.com/").is_err());
    }

    #[test]
    fn only_safe_relative_zip_paths_are_accepted() {
        assert!(is_safe_relative_zip_path("mods/example.jar"));
        assert!(is_safe_relative_zip_path("config/example.toml"));
        assert!(!is_safe_relative_zip_path("../outside.txt"));
        assert!(!is_safe_relative_zip_path("mods/../../outside.txt"));
        assert!(!is_safe_relative_zip_path("/absolute.txt"));
        assert!(!is_safe_relative_zip_path("mods\\example.jar"));
        assert!(!is_safe_relative_zip_path("C:/example.jar"));
        assert!(!is_safe_relative_zip_path("mods//example.jar"));
    }

    #[test]
    fn download_names_drop_directory_components() {
        assert_eq!(safe_download_name("../../mods/example.jar", "fallback.jar"), "example.jar");
        assert_eq!(safe_download_name("C:\\mods\\example.jar", "fallback.jar"), "example.jar");
        assert_eq!(safe_download_name("", "fallback.jar"), "fallback.jar");
        assert_eq!(safe_download_name("..", "fallback.jar"), "fallback.jar");
    }

    #[test]
    fn curseforge_loader_ids_are_parsed() {
        let manifest: CfManifest = serde_json::from_value(serde_json::json!({
            "name": "Test pack",
            "version": "1.0.0",
            "minecraft": {
                "version": "1.20.1",
                "modLoaders": [{ "id": "forge-1.20.1-47.2.0", "primary": true }]
            },
            "files": []
        }))
        .expect("manifest");
        assert_eq!(
            parse_loader(&manifest),
            ("forge".to_string(), Some("47.2.0".to_string()))
        );

        let manifest: CfManifest = serde_json::from_value(serde_json::json!({
            "minecraft": {
                "version": "1.21.1",
                "modLoaders": [{ "id": "neoforge-21.1.72", "primary": false }]
            }
        }))
        .expect("manifest");
        assert_eq!(
            parse_loader(&manifest),
            ("neoforge".to_string(), Some("21.1.72".to_string()))
        );
    }

    #[test]
    fn curseforge_class_ids_map_to_folders() {
        assert_eq!(class_id_folder(Some(6)), "mods");
        assert_eq!(class_id_folder(Some(12)), "resourcepacks");
        assert_eq!(class_id_folder(Some(6552)), "shaderpacks");
        assert_eq!(class_id_folder(Some(6945)), "datapacks");
        assert_eq!(class_id_folder(None), "mods");
    }

    #[test]
    fn ai_endpoints_are_built_without_duplicate_suffixes() {
        assert_eq!(
            openai_endpoint("https://api.openai.com/v1/"),
            "https://api.openai.com/v1/chat/completions"
        );
        assert_eq!(
            openai_endpoint("https://example.com/v1/chat/completions"),
            "https://example.com/v1/chat/completions"
        );
        assert_eq!(
            anthropic_endpoint("https://api.anthropic.com"),
            "https://api.anthropic.com/v1/messages"
        );
        assert_eq!(
            anthropic_endpoint("https://api.anthropic.com/v1"),
            "https://api.anthropic.com/v1/messages"
        );
        assert_eq!(
            anthropic_endpoint("https://example.com/v1/messages"),
            "https://example.com/v1/messages"
        );
    }
}
