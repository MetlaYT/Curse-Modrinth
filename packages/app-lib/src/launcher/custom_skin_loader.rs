//! Shows Ely.by skins in the game for Microsoft accounts.
//!
//! The CustomSkinLoader mod loads skins from both Mojang and Ely.by. It is handed
//! to Fabric and Quilt as an extra mod at launch, so the instance's mods folder
//! is never changed.

use crate::State;
use crate::data::ModLoader;
use crate::util::fetch::{fetch, fetch_json, write};
use reqwest::Method;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use url::Url;

/// The CustomSkinLoader project on Modrinth.
const PROJECT_ID: &str = "idMHQ4n2";

/// Loads Mojang skins first and Ely.by skins for everyone else.
const DEFAULT_CONFIG: &str = r#"{
  "version": "1.0",
  "buildNumber": 0,
  "loadlist": [
    { "name": "Mojang", "type": "MojangAPI" },
    { "name": "ElyBy", "type": "ElyByAPI", "root": "http://skinsystem.ely.by/textures/" }
  ]
}
"#;

#[derive(Deserialize)]
struct ProjectVersion {
    files: Vec<VersionFile>,
}

#[derive(Deserialize)]
struct VersionFile {
    url: String,
    filename: String,
    primary: bool,
    hashes: FileHashes,
}

#[derive(Deserialize)]
struct FileHashes {
    sha1: String,
}

/// Returns the JVM arguments that load CustomSkinLoader for this launch.
///
/// Returns nothing for loaders that cannot take an extra mod this way, when the
/// instance already has its own copy, or when the mod cannot be prepared, so the
/// game always starts.
pub(super) async fn jvm_arguments(
    loader: ModLoader,
    game_version: &str,
    instance_path: &Path,
    state: &State,
) -> Vec<String> {
    let property = match loader {
        ModLoader::Fabric => "fabric.addMods",
        ModLoader::Quilt => "loader.addMods",
        ModLoader::Vanilla | ModLoader::Forge | ModLoader::NeoForge => {
            return Vec::new();
        }
    };
    if has_own_copy(instance_path).await {
        return Vec::new();
    }

    match prepare(loader, game_version, instance_path, state).await {
        Ok(jar) => vec![format!("-D{property}={}", jar.display())],
        Err(err) => {
            tracing::warn!("Launching without Ely.by skins in game: {err}");
            Vec::new()
        }
    }
}

async fn has_own_copy(instance_path: &Path) -> bool {
    let Ok(mut entries) = tokio::fs::read_dir(instance_path.join("mods")).await
    else {
        return false;
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        if entry
            .file_name()
            .to_string_lossy()
            .to_lowercase()
            .contains("customskinloader")
        {
            return true;
        }
    }
    false
}

async fn prepare(
    loader: ModLoader,
    game_version: &str,
    instance_path: &Path,
    state: &State,
) -> crate::Result<PathBuf> {
    let url = Url::parse_with_params(
        &format!("{}project/{PROJECT_ID}/version", env!("MODRINTH_API_URL")),
        &[
            ("loaders", format!("[\"{}\"]", loader.as_str())),
            ("game_versions", format!("[\"{game_version}\"]")),
        ],
    )?;
    let versions: Vec<ProjectVersion> = fetch_json(
        Method::GET,
        url.as_str(),
        None,
        None,
        None,
        &state.api_semaphore,
        &state.pool,
    )
    .await?;
    let file = versions
        .into_iter()
        .flat_map(|version| version.files)
        .max_by_key(|file| file.primary)
        .ok_or_else(|| {
            crate::ErrorKind::LauncherError(format!(
                "CustomSkinLoader is not available for {} {game_version}",
                loader.as_str()
            ))
        })?;
    let file_name = Path::new(&file.filename).file_name().ok_or_else(|| {
        crate::ErrorKind::LauncherError(format!(
            "invalid CustomSkinLoader file name {}",
            file.filename
        ))
    })?;

    let jar = state
        .directories
        .caches_dir()
        .join("custom-skin-loader")
        .join(file_name);
    if !tokio::fs::try_exists(&jar).await? {
        let bytes = fetch(
            &file.url,
            Some(&file.hashes.sha1),
            None,
            None,
            &state.fetch_semaphore,
            &state.pool,
        )
        .await?;
        write(&jar, &bytes, &state.io_semaphore).await?;
    }

    let config = instance_path
        .join("CustomSkinLoader")
        .join("CustomSkinLoader.json");
    if !tokio::fs::try_exists(&config).await? {
        write(&config, DEFAULT_CONFIG.as_bytes(), &state.io_semaphore).await?;
    }

    Ok(jar)
}
