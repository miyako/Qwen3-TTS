//! Model discovery, download, verification and removal.
//!
//! Implements the cache layout and installation manifest of `DESIGN.md`
//! sections 9.1-9.3. Downloads go straight to the Hugging Face HTTP API so the
//! component owns the on-disk layout, resumption and verification instead of
//! inheriting a cache format from a dependency.

use crate::config::Settings;
use crate::error::{AppError, Code, Result};
use crate::output::Reporter;
use crate::registry::{self, ModelSpec};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const TOKENIZER_REPOSITORY: &str = "Qwen/Qwen3-TTS-Tokenizer-12Hz";
pub const MANIFEST_NAME: &str = "manifest.json";
pub const MANIFEST_SCHEMA: u32 = 1;
pub const USER_AGENT: &str = "qwen3-tts";
const CHUNK: usize = 256 * 1024;

#[derive(Debug, Clone)]
pub struct RemoteFile {
    pub path: String,
    pub size: u64,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestFile {
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallManifest {
    pub schema_version: u32,
    pub model_id: String,
    pub repository: String,
    pub revision: String,
    pub variant: String,
    pub backend_revision: String,
    pub installed_at: String,
    pub files: Vec<ManifestFile>,
    pub verified: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModelStatus {
    pub id: String,
    pub repository: String,
    pub variant: String,
    pub parameter_size: String,
    pub installed: bool,
    pub complete: bool,
    pub verified: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub installed_at: Option<String>,
    pub missing: Vec<String>,
    pub capabilities: registry::Capabilities,
}

pub fn read_manifest(directory: &Path) -> Option<InstallManifest> {
    let text = std::fs::read_to_string(directory.join(MANIFEST_NAME)).ok()?;
    serde_json::from_str(&text).ok()
}

fn missing_files(directory: &Path) -> Vec<String> {
    registry::REQUIRED_FILES
        .iter()
        .filter(|name| !directory.join(name).is_file())
        .map(|name| (*name).to_string())
        .collect()
}

fn directory_size(directory: &Path) -> u64 {
    let mut total = 0;
    let Ok(entries) = std::fs::read_dir(directory) else {
        return 0;
    };
    for entry in entries.flatten() {
        let ok = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
        if entry.path().is_dir() {
            total += directory_size(&entry.path());
        } else {
            total += ok;
        }
    }
    total
}

pub fn status(settings: &Settings, spec: &ModelSpec) -> ModelStatus {
    let directory = settings.model_dir(spec.id);
    let installed = directory.is_dir();
    let missing = if installed {
        missing_files(&directory)
    } else {
        registry::REQUIRED_FILES.iter().map(|n| (*n).to_string()).collect()
    };
    let manifest = read_manifest(&directory);
    ModelStatus {
        id: spec.id.to_string(),
        repository: spec.repository.to_string(),
        variant: spec.variant.as_str().to_string(),
        parameter_size: spec.parameter_size.to_string(),
        installed,
        complete: installed && missing.is_empty(),
        verified: manifest.as_ref().map(|m| m.verified).unwrap_or(false),
        path: installed.then(|| directory.display().to_string()),
        size: installed.then(|| directory_size(&directory)),
        revision: manifest.as_ref().map(|m| m.revision.clone()),
        installed_at: manifest.as_ref().map(|m| m.installed_at.clone()),
        missing,
        capabilities: spec.capabilities(),
    }
}

pub fn all_status(settings: &Settings) -> Vec<ModelStatus> {
    registry::MODELS
        .iter()
        .map(|spec| status(settings, spec))
        .collect()
}

/// Resolve a model reference to an installed directory.
///
/// Accepts a component model ID (`1.7B-CustomVoice`) or an explicit directory
/// containing `config.json` and `model.safetensors`.
pub fn resolve_model_path(settings: &Settings, reference: &str) -> Result<(PathBuf, Option<&'static ModelSpec>)> {
    let trimmed = reference.trim();
    if trimmed.is_empty() {
        return Err(AppError::new(
            Code::InvalidArgument,
            "model must be a model ID such as 0.6B-CustomVoice or a model directory",
        ));
    }
    let as_path = Path::new(trimmed);
    if as_path.is_dir() {
        return Ok((as_path.to_path_buf(), registry::find_model(trimmed)));
    }
    let Some(spec) = registry::find_model(trimmed) else {
        return Err(AppError::new(
            Code::ModelNotFound,
            format!(
                "unknown model '{}'; known models: {}",
                trimmed,
                registry::model_ids().join(", ")
            ),
        )
        .detail("model", trimmed));
    };
    let directory = settings.model_dir(spec.id);
    if !directory.is_dir() {
        return Err(AppError::new(
            Code::ModelNotInstalled,
            format!(
                "model '{}' is not installed in {}; run: qwen3-tts models download {}",
                spec.id,
                settings.models_dir.display(),
                spec.id
            ),
        )
        .detail("model", spec.id)
        .detail("cache", settings.models_dir.display().to_string()));
    }
    let missing = missing_files(&directory);
    if !missing.is_empty() {
        return Err(AppError::new(
            Code::ModelIncomplete,
            format!(
                "model '{}' is missing required files: {}",
                spec.id,
                missing.join(", ")
            ),
        )
        .detail("model", spec.id)
        .detail("missing", serde_json::json!(missing)));
    }
    Ok((directory, Some(spec)))
}

fn api_url(repository: &str, revision: Option<&str>) -> String {
    match revision {
        Some(revision) if !revision.is_empty() && revision != "main" => {
            format!("https://huggingface.co/api/models/{repository}/revision/{revision}?blobs=true")
        }
        _ => format!("https://huggingface.co/api/models/{repository}?blobs=true"),
    }
}

fn http_get(url: &str, token: Option<&str>) -> Result<ureq::Response> {
    let mut request = ureq::get(url).set("User-Agent", USER_AGENT);
    if let Some(token) = token {
        request = request.set("Authorization", &format!("Bearer {token}"));
    }
    request.call().map_err(|error| {
        AppError::new(Code::DownloadFailed, format!("request failed: {error}")).detail("url", url)
    })
}

/// Query the Hugging Face API for the file list of a repository revision.
pub fn remote_files(
    repository: &str,
    revision: Option<&str>,
    token: Option<&str>,
) -> Result<(String, Vec<RemoteFile>)> {
    let response = http_get(&api_url(repository, revision), token)?;
    let body: serde_json::Value = response.into_json().map_err(|error| {
        AppError::new(
            Code::DownloadFailed,
            format!("cannot parse Hugging Face metadata for {repository}: {error}"),
        )
    })?;
    let resolved = body
        .get("sha")
        .and_then(|value| value.as_str())
        .unwrap_or("main")
        .to_string();
    let siblings = body
        .get("siblings")
        .and_then(|value| value.as_array())
        .ok_or_else(|| {
            AppError::new(
                Code::DownloadFailed,
                format!("Hugging Face metadata for {repository} has no file list"),
            )
        })?;
    let mut files = Vec::new();
    for sibling in siblings {
        let Some(path) = sibling.get("rfilename").and_then(|value| value.as_str()) else {
            continue;
        };
        if path.starts_with('.') || path.ends_with("README.md") || path.contains("..") {
            continue;
        }
        let size = sibling.get("size").and_then(|value| value.as_u64()).unwrap_or(0);
        let sha256 = sibling
            .get("lfs")
            .and_then(|lfs| lfs.get("sha256"))
            .and_then(|value| value.as_str())
            .map(str::to_string)
            .or_else(|| {
                // Non-LFS files publish a git blob etag; the SHA-256 of small
                // text files is not exposed, so verification falls back to size.
                None
            });
        files.push(RemoteFile {
            path: path.to_string(),
            size,
            sha256,
        });
    }
    if files.is_empty() {
        return Err(AppError::new(
            Code::DownloadFailed,
            format!("Hugging Face repository {repository} exposes no downloadable files"),
        ));
    }
    Ok((resolved, files))
}

fn resolve_url(repository: &str, revision: &str, path: &str) -> String {
    format!("https://huggingface.co/{repository}/resolve/{revision}/{path}")
}

fn hash_file(path: &Path) -> Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; CHUNK];
    loop {
        let read = file.read(&mut buffer).map_err(|error| {
            AppError::new(
                Code::FileAccessDenied,
                format!("cannot read {}: {error}", path.display()),
            )
        })?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

fn download_file(
    url: &str,
    destination: &Path,
    expected_size: u64,
    token: Option<&str>,
    reporter: &Reporter,
    label: &str,
    resume: bool,
) -> Result<()> {
    let part = destination.with_extension(format!(
        "{}.part",
        destination
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("bin")
    ));
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut offset = 0u64;
    if resume && part.is_file() {
        offset = std::fs::metadata(&part).map(|meta| meta.len()).unwrap_or(0);
        if expected_size > 0 && offset >= expected_size {
            std::fs::rename(&part, destination).map_err(|error| {
                AppError::new(
                    Code::FileWriteFailed,
                    format!("cannot finalize {}: {error}", destination.display()),
                )
            })?;
            return Ok(());
        }
    }
    // A total request timeout would abort a multi-gigabyte transfer that is
    // progressing normally, so only the connect and idle-read phases are
    // bounded: a stalled connection still fails instead of hanging forever.
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(30))
        .timeout_read(Duration::from_secs(60))
        .timeout_write(Duration::from_secs(60))
        .build();
    let mut request = agent
        .get(url)
        .set("User-Agent", USER_AGENT);
    if let Some(token) = token {
        request = request.set("Authorization", &format!("Bearer {token}"));
    }
    if offset > 0 {
        request = request.set("Range", &format!("bytes={offset}-"));
    }
    let response = request.call().map_err(|error| {
        AppError::new(Code::DownloadFailed, format!("download failed: {error}")).detail("url", url)
    })?;
    if offset > 0 && response.status() != 206 {
        // The server ignored the range request; restart from the beginning.
        offset = 0;
        let _ = std::fs::remove_file(&part);
    }
    let total = if expected_size > 0 {
        Some(expected_size)
    } else {
        response
            .header("Content-Length")
            .and_then(|value| value.parse::<u64>().ok())
            .map(|value| value + offset)
    };
    let mut reader = response.into_reader();
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(offset > 0)
        .write(true)
        .truncate(offset == 0)
        .open(&part)
        .map_err(|error| {
            AppError::new(
                Code::FileWriteFailed,
                format!("cannot write {}: {error}", part.display()),
            )
        })?;
    let mut written = offset;
    let mut buffer = vec![0u8; CHUNK];
    let mut last = Instant::now();
    loop {
        let read = reader.read(&mut buffer).map_err(|error| {
            AppError::new(Code::DownloadFailed, format!("download interrupted: {error}"))
                .detail("url", url)
        })?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read]).map_err(|error| {
            AppError::new(
                Code::FileWriteFailed,
                format!("cannot write {}: {error}", part.display()),
            )
        })?;
        written += read as u64;
        if last.elapsed() >= Duration::from_millis(150) {
            reporter.progress(label, written, total);
            last = Instant::now();
        }
    }
    reporter.progress_done();
    file.flush()?;
    drop(file);
    if let Some(total) = total {
        if expected_size > 0 && written != total {
            return Err(AppError::new(
                Code::DownloadFailed,
                format!(
                    "incomplete download for {label}: got {written} of {total} bytes; rerun to resume"
                ),
            ));
        }
    }
    std::fs::rename(&part, destination).map_err(|error| {
        AppError::new(
            Code::FileWriteFailed,
            format!("cannot finalize {}: {error}", destination.display()),
        )
    })?;
    Ok(())
}

#[derive(Debug, Clone, Default)]
pub struct DownloadOptions {
    pub revision: Option<String>,
    pub force: bool,
    pub resume: bool,
    pub verify: bool,
    pub offline: bool,
}

/// Download and install a model, returning its manifest.
pub fn download(
    settings: &Settings,
    spec: &ModelSpec,
    options: &DownloadOptions,
    reporter: &Reporter,
) -> Result<InstallManifest> {
    if options.offline {
        return Err(AppError::new(
            Code::DownloadFailed,
            "offline mode forbids network access",
        ));
    }
    settings.ensure_dirs()?;
    let target = settings.model_dir(spec.id);
    if target.is_dir() && !options.force {
        let missing = missing_files(&target);
        if missing.is_empty() {
            reporter.info(format!("{} is already installed", spec.id));
            return read_manifest(&target).ok_or_else(|| {
                AppError::new(
                    Code::ModelIncomplete,
                    format!(
                        "{} exists but has no manifest; rerun with --force to reinstall",
                        target.display()
                    ),
                )
            });
        }
        reporter.warn(format!(
            "{} is installed but incomplete ({}); repairing",
            spec.id,
            missing.join(", ")
        ));
    }
    let token = crate::config::huggingface_token();
    let (revision, files) = remote_files(
        spec.repository,
        options.revision.as_deref(),
        token.as_deref(),
    )?;
    reporter.info(format!(
        "resolved {} at revision {} ({} files)",
        spec.repository,
        &revision[..revision.len().min(12)],
        files.len()
    ));
    let staging = settings
        .temporary_dir
        .join(format!("{}-{}", spec.id, uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&staging)?;
    let result = (|| -> Result<InstallManifest> {
        let mut manifest_files = Vec::new();
        for file in &files {
            let destination = staging.join(&file.path);
            let url = resolve_url(spec.repository, &revision, &file.path);
            reporter.info(format!(
                "downloading {} ({:.1} MiB)",
                file.path,
                file.size as f64 / 1_048_576.0
            ));
            download_file(
                &url,
                &destination,
                file.size,
                token.as_deref(),
                reporter,
                &file.path,
                options.resume,
            )?;
            let digest = hash_file(&destination)?;
            if options.verify {
                if let Some(expected) = &file.sha256 {
                    if !expected.eq_ignore_ascii_case(&digest) {
                        return Err(AppError::new(
                            Code::ChecksumMismatch,
                            format!(
                                "checksum mismatch for {}: expected {}, got {}",
                                file.path, expected, digest
                            ),
                        )
                        .detail("file", file.path.clone()));
                    }
                }
            }
            manifest_files.push(ManifestFile {
                path: file.path.clone(),
                size: file.size,
                sha256: digest,
            });
        }
        let missing = missing_files(&staging);
        if !missing.is_empty() {
            return Err(AppError::new(
                Code::ModelIncomplete,
                format!(
                    "{} is missing files the backend requires: {}",
                    spec.id,
                    missing.join(", ")
                ),
            ));
        }
        let manifest = InstallManifest {
            schema_version: MANIFEST_SCHEMA,
            model_id: spec.id.to_string(),
            repository: spec.repository.to_string(),
            revision,
            variant: spec.variant.as_str().to_string(),
            backend_revision: crate::backend::BACKEND_REVISION.to_string(),
            installed_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            files: manifest_files,
            verified: options.verify,
        };
        std::fs::write(
            staging.join(MANIFEST_NAME),
            serde_json::to_string_pretty(&manifest)?,
        )?;
        Ok(manifest)
    })();
    match result {
        Ok(manifest) => {
            install_atomically(&staging, &target)?;
            Ok(manifest)
        }
        Err(error) => {
            let _ = std::fs::remove_dir_all(&staging);
            Err(error)
        }
    }
}

fn install_atomically(staging: &Path, target: &Path) -> Result<()> {
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let backup = target.with_extension("old");
    if backup.exists() {
        std::fs::remove_dir_all(&backup).ok();
    }
    if target.exists() {
        std::fs::rename(target, &backup).map_err(|error| {
            AppError::new(
                Code::FileWriteFailed,
                format!("cannot replace {}: {error}", target.display()),
            )
        })?;
    }
    std::fs::rename(staging, target).map_err(|error| {
        if backup.exists() {
            let _ = std::fs::rename(&backup, target);
        }
        AppError::new(
            Code::FileWriteFailed,
            format!("cannot install model into {}: {error}", target.display()),
        )
    })?;
    if backup.exists() {
        std::fs::remove_dir_all(&backup).ok();
    }
    Ok(())
}

pub fn remove(settings: &Settings, spec: &ModelSpec, force: bool, dry_run: bool) -> Result<serde_json::Value> {
    let target = settings.model_dir(spec.id);
    if !target.is_dir() {
        return Err(AppError::new(
            Code::ModelNotInstalled,
            format!("model '{}' is not installed", spec.id),
        ));
    }
    if dry_run {
        return Ok(serde_json::json!({
            "model": spec.id,
            "path": target.display().to_string(),
            "dryRun": true,
            "removed": false,
        }));
    }
    std::fs::remove_dir_all(&target).map_err(|error| {
        if force {
            AppError::new(
                Code::FileWriteFailed,
                format!("cannot remove {}: {error}", target.display()),
            )
        } else {
            AppError::new(
                Code::FileAccessDenied,
                format!("cannot remove {}: {error}; close any running worker or use --force", target.display()),
            )
        }
    })?;
    Ok(serde_json::json!({
        "model": spec.id,
        "path": target.display().to_string(),
        "dryRun": false,
        "removed": true,
    }))
}

/// Inspect a model directory without loading weights.
pub fn inspect(settings: &Settings, reference: &str, verify: bool) -> Result<serde_json::Value> {
    let (directory, spec) = resolve_model_path(settings, reference)?;
    let config_path = directory.join("config.json");
    let config: serde_json::Value = std::fs::read_to_string(&config_path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .ok_or_else(|| {
            AppError::new(
                Code::ModelCorrupt,
                format!("missing or unreadable {}", config_path.display()),
            )
        })?;
    let missing = missing_files(&directory);
    let manifest = read_manifest(&directory);
    let mut verification = serde_json::json!({"performed": false});
    if verify {
        let mut mismatched = Vec::new();
        if let Some(manifest) = &manifest {
            for file in &manifest.files {
                let path = directory.join(&file.path);
                if !path.is_file() {
                    mismatched.push(file.path.clone());
                    continue;
                }
                let digest = hash_file(&path)?;
                if !digest.eq_ignore_ascii_case(&file.sha256) {
                    mismatched.push(file.path.clone());
                }
            }
        }
        verification = serde_json::json!({
            "performed": true,
            "ok": mismatched.is_empty(),
            "mismatched": mismatched,
        });
    }
    let variant = spec
        .map(|spec| spec.variant.as_str().to_string())
        .or_else(|| {
            config
                .get("tts_model_type")
                .or_else(|| config.get("model_type"))
                .and_then(|value| value.as_str())
                .map(str::to_string)
        });
    Ok(serde_json::json!({
        "id": spec.map(|spec| spec.id.to_string()),
        "path": directory.display().to_string(),
        "repository": spec.map(|spec| spec.repository.to_string()),
        "variant": variant,
        "parameterSize": spec.map(|spec| spec.parameter_size.to_string()),
        "complete": missing.is_empty(),
        "missing": missing,
        "size": directory_size(&directory),
        "revision": manifest.as_ref().map(|m| m.revision.clone()),
        "backendRevision": crate::backend::BACKEND_REVISION,
        "architecture": config.get("architectures").cloned(),
        "sampleRate": 24000,
        "capabilities": spec.map(|spec| serde_json::to_value(spec.capabilities()).unwrap_or_default()),
        "verification": verification,
    }))
}
