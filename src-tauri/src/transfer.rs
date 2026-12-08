use crate::sftp_client::connect_sftp;
use crate::ssh_config::SshProfile;
use russh_sftp::client::SftpSession;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::Mutex;

const CHUNK_SIZE: usize = 64 * 1024;
const PROGRESS_INTERVAL: Duration = Duration::from_millis(75);
const MAX_DIR_DEPTH: usize = 64;
const MAX_TRANSFER_FILES: usize = 100_000;

/// Reject unsafe entry names that could escape the destination directory or target Windows devices.
pub(crate) fn validate_safe_entry_name(name: &str) -> Result<&str, String> {
    if name.is_empty() || name == "." || name == ".." {
        return Err(format!("Unsafe entry name rejected: '{name}'"));
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Err(format!("Unsafe trailing character in entry name: '{name}'"));
    }
    if name
        .chars()
        .any(|c| c == '/' || c == '\\' || c == ':' || c.is_control())
    {
        return Err(format!("Unsafe path character in entry name: '{name}'"));
    }
    let stem = name.split('.').next().unwrap_or(name).to_ascii_uppercase();
    let is_reserved = matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );
    if is_reserved {
        return Err(format!("Reserved Windows device name rejected: '{name}'"));
    }
    Ok(name)
}

#[derive(Default)]
pub struct TransferState {
    pub cancellations: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransferDirection {
    Upload,
    Download,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ConflictPolicy {
    Overwrite,
    Skip,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferRequest {
    pub transfer_id: String,
    pub profile: SshProfile,
    pub passphrase: Option<String>,
    pub local_path: String,
    pub remote_path: String,
    pub direction: TransferDirection,
    pub conflict_policy: ConflictPolicy,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferLogEntry {
    pub file: String,
    pub action: String, // "uploaded" | "downloaded" | "skipped" | "error" | "info"
    pub bytes: u64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferProgressEvent {
    pub transfer_id: String,
    pub status: String, // "connecting" | "scanning" | "running" | "completed" | "cancelled" | "error"
    pub current_file: String,
    pub current_file_bytes: u64,
    pub current_file_total: u64,
    pub transferred_bytes: u64,
    pub total_bytes: u64,
    pub files_done: usize,
    pub files_total: usize,
    pub speed_bps: f64,
    pub eta_seconds: Option<f64>,
    pub log_entry: Option<TransferLogEntry>,
    pub error: Option<String>,
}

struct FileTransferItem {
    local: PathBuf,
    remote: String,
    size: u64,
}

fn emit_progress(app: &AppHandle, event: TransferProgressEvent) {
    let _ = app.emit("transfer-progress", event);
}

fn calc_speed_and_eta(
    start: Instant,
    transferred_bytes: u64,
    total_bytes: u64,
) -> (f64, Option<f64>) {
    let elapsed = start.elapsed().as_secs_f64();
    if elapsed < 0.05 {
        return (0.0, None);
    }
    let speed = transferred_bytes as f64 / elapsed;
    let eta = if speed > 1.0 && total_bytes >= transferred_bytes {
        Some((total_bytes - transferred_bytes) as f64 / speed)
    } else {
        None
    };
    (speed, eta)
}

async fn ensure_remote_dir(sftp: &SftpSession, dir: &str) -> Result<(), String> {
    let trimmed = dir.trim_end_matches('/');
    if trimmed.is_empty() || trimmed == "/" {
        return Ok(());
    }
    if sftp.try_exists(trimmed).await.unwrap_or(false) {
        return Ok(());
    }

    let mut current = if trimmed.starts_with('/') {
        String::from("/")
    } else {
        String::new()
    };

    for part in trimmed.split('/').filter(|p| !p.is_empty()) {
        if current == "/" || current.is_empty() {
            current.push_str(part);
        } else {
            current.push('/');
            current.push_str(part);
        }
        if !sftp.try_exists(&current).await.unwrap_or(false) {
            if let Err(e) = sftp.create_dir(&current).await {
                // Ignore if created concurrently
                if !sftp.try_exists(&current).await.unwrap_or(false) {
                    return Err(format!("Failed to create remote directory '{}': {e}", current));
                }
            }
        }
    }
    Ok(())
}

fn join_remote(base: &str, child: &str) -> String {
    if base == "/" {
        format!("/{child}")
    } else {
        format!("{}/{}", base.trim_end_matches('/'), child)
    }
}

fn collect_local_files(
    local_root: &Path,
    remote_base: &str,
    items: &mut Vec<FileTransferItem>,
    remote_dirs: &mut Vec<String>,
) -> Result<(), String> {
    let meta = std::fs::metadata(local_root)
        .map_err(|e| format!("Cannot access local path '{}': {e}", local_root.display()))?;

    if meta.is_file() {
        let file_name = local_root
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| "Invalid local file name".to_string())?;
        // If remote_base ends with '/', treat as destination directory
        let remote_dest = if remote_base.ends_with('/') {
            join_remote(remote_base, file_name)
        } else {
            remote_base.to_string()
        };
        items.push(FileTransferItem {
            local: local_root.to_path_buf(),
            remote: remote_dest,
            size: meta.len(),
        });
        return Ok(());
    }

    if meta.is_dir() {
        let dir_name = local_root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("upload");
        let root_remote = join_remote(remote_base, dir_name);
        remote_dirs.push(root_remote.clone());

        let mut stack = vec![(local_root.to_path_buf(), root_remote, 0usize)];
        while let Some((cur_local, cur_remote, depth)) = stack.pop() {
            if depth >= MAX_DIR_DEPTH {
                return Err(format!(
                    "Directory nesting exceeds maximum depth ({MAX_DIR_DEPTH}) at '{}'",
                    cur_local.display()
                ));
            }
            let entries = std::fs::read_dir(&cur_local)
                .map_err(|e| format!("Failed to read local dir '{}': {e}", cur_local.display()))?;
            for entry in entries.flatten() {
                let p = entry.path();
                let Ok(ft) = entry.file_type() else { continue };
                if ft.is_symlink() {
                    continue;
                }
                let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let target_remote = join_remote(&cur_remote, name);
                if ft.is_dir() {
                    remote_dirs.push(target_remote.clone());
                    stack.push((p, target_remote, depth + 1));
                } else if ft.is_file() {
                    if items.len() >= MAX_TRANSFER_FILES {
                        return Err(format!(
                            "Transfer exceeds maximum file count ({MAX_TRANSFER_FILES})."
                        ));
                    }
                    let Ok(m) = entry.metadata() else { continue };
                    items.push(FileTransferItem {
                        local: p,
                        remote: target_remote,
                        size: m.len(),
                    });
                }
            }
        }
    }
    Ok(())
}

async fn collect_remote_files(
    sftp: &SftpSession,
    remote_root: &str,
    local_base: &Path,
    items: &mut Vec<FileTransferItem>,
    local_dirs: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let meta = sftp
        .metadata(remote_root)
        .await
        .map_err(|e| format!("Cannot access remote path '{}': {e}", remote_root))?;

    if !meta.is_dir() {
        let file_name = remote_root
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .ok_or_else(|| "Invalid remote file name".to_string())?;
        validate_safe_entry_name(file_name)?;
        let local_dest = if local_base.is_dir() {
            local_base.join(file_name)
        } else {
            local_base.to_path_buf()
        };
        items.push(FileTransferItem {
            local: local_dest,
            remote: remote_root.to_string(),
            size: meta.size.unwrap_or(0),
        });
        return Ok(());
    }

    let raw_dir_name = remote_root
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("");
    let dir_name = validate_safe_entry_name(raw_dir_name).unwrap_or("download");
    let root_local = local_base.join(dir_name);
    local_dirs.push(root_local.clone());

    let mut stack = vec![(remote_root.to_string(), root_local, 0usize)];
    while let Some((cur_remote, cur_local, depth)) = stack.pop() {
        if depth >= MAX_DIR_DEPTH {
            return Err(format!(
                "Remote directory nesting exceeds maximum depth ({MAX_DIR_DEPTH}) at '{cur_remote}'"
            ));
        }
        let entries = sftp
            .read_dir(&cur_remote)
            .await
            .map_err(|e| format!("Failed to read remote dir '{}': {e}", cur_remote))?;

        for entry in entries {
            let name = entry.file_name();
            if name == "." || name == ".." {
                continue;
            }
            let m = entry.metadata();
            if m.is_symlink() {
                continue;
            }
            validate_safe_entry_name(&name)?;
            let next_remote = join_remote(&cur_remote, &name);
            let next_local = cur_local.join(&name);
            if m.is_dir() {
                local_dirs.push(next_local.clone());
                stack.push((next_remote, next_local, depth + 1));
            } else {
                if items.len() >= MAX_TRANSFER_FILES {
                    return Err(format!(
                        "Transfer exceeds maximum file count ({MAX_TRANSFER_FILES})."
                    ));
                }
                items.push(FileTransferItem {
                    local: next_local,
                    remote: next_remote,
                    size: m.size.unwrap_or(0),
                });
            }
        }
    }

    Ok(())
}

#[tauri::command]
pub async fn cancel_transfer(
    state: State<'_, TransferState>,
    transfer_id: String,
) -> Result<(), String> {
    let map = state.cancellations.lock().await;
    if let Some(flag) = map.get(&transfer_id) {
        flag.store(true, Ordering::Relaxed);
    }
    Ok(())
}

#[tauri::command]
pub async fn start_transfer(
    app: AppHandle,
    state: State<'_, TransferState>,
    req: TransferRequest,
) -> Result<(), String> {
    let transfer_id = req.transfer_id.clone();
    let cancel_flag = Arc::new(AtomicBool::new(false));
    {
        let mut map = state.cancellations.lock().await;
        if map.contains_key(&transfer_id) {
            return Err("A transfer with this ID is already active.".into());
        }
        map.insert(transfer_id.clone(), cancel_flag.clone());
    }

    let res = run_transfer_inner(&app, &req, &cancel_flag).await;

    {
        let mut map = state.cancellations.lock().await;
        map.remove(&transfer_id);
    }

    if let Err(ref err_msg) = res {
        emit_progress(
            &app,
            TransferProgressEvent {
                transfer_id,
                status: "error".to_string(),
                current_file: String::new(),
                current_file_bytes: 0,
                current_file_total: 0,
                transferred_bytes: 0,
                total_bytes: 0,
                files_done: 0,
                files_total: 0,
                speed_bps: 0.0,
                eta_seconds: None,
                log_entry: Some(TransferLogEntry {
                    file: String::new(),
                    action: "error".to_string(),
                    bytes: 0,
                    message: err_msg.clone(),
                }),
                error: Some(err_msg.clone()),
            },
        );
    }

    res
}

async fn run_transfer_inner(
    app: &AppHandle,
    req: &TransferRequest,
    cancel_flag: &AtomicBool,
) -> Result<(), String> {
    let tid = &req.transfer_id;

    emit_progress(
        app,
        TransferProgressEvent {
            transfer_id: tid.clone(),
            status: "connecting".to_string(),
            current_file: String::new(),
            current_file_bytes: 0,
            current_file_total: 0,
            transferred_bytes: 0,
            total_bytes: 0,
            files_done: 0,
            files_total: 0,
            speed_bps: 0.0,
            eta_seconds: None,
            log_entry: Some(TransferLogEntry {
                file: req.profile.hostname.clone(),
                action: "info".to_string(),
                bytes: 0,
                message: format!(
                    "Connecting to {}@{}:{}...",
                    req.profile.user, req.profile.hostname, req.profile.port
                ),
            }),
            error: None,
        },
    );

    let conn = connect_sftp(&req.profile, req.passphrase.as_deref()).await?;

    emit_progress(
        app,
        TransferProgressEvent {
            transfer_id: tid.clone(),
            status: "scanning".to_string(),
            current_file: String::new(),
            current_file_bytes: 0,
            current_file_total: 0,
            transferred_bytes: 0,
            total_bytes: 0,
            files_done: 0,
            files_total: 0,
            speed_bps: 0.0,
            eta_seconds: None,
            log_entry: Some(TransferLogEntry {
                file: String::new(),
                action: "info".to_string(),
                bytes: 0,
                message: "Scanning files...".to_string(),
            }),
            error: None,
        },
    );

    let mut items = Vec::new();
    let mut remote_dirs = Vec::new();
    let mut local_dirs = Vec::new();

    let resolved_remote = if req.remote_path.trim().is_empty() || req.remote_path.trim() == "~" {
        conn.sftp
            .canonicalize(".")
            .await
            .unwrap_or_else(|_| "/".to_string())
    } else if let Some(rest) = req.remote_path.trim().strip_prefix("~/") {
        let home = conn
            .sftp
            .canonicalize(".")
            .await
            .unwrap_or_else(|_| "/".to_string());
        format!("{}/{}", home.trim_end_matches('/'), rest)
    } else {
        req.remote_path.trim().to_string()
    };

    match req.direction {
        TransferDirection::Upload => {
            collect_local_files(
                Path::new(req.local_path.trim()),
                &resolved_remote,
                &mut items,
                &mut remote_dirs,
            )?;
            for dir in &remote_dirs {
                ensure_remote_dir(&conn.sftp, dir).await?;
            }
        }
        TransferDirection::Download => {
            collect_remote_files(
                &conn.sftp,
                &resolved_remote,
                Path::new(req.local_path.trim()),
                &mut items,
                &mut local_dirs,
            )
            .await?;
            for dir in &local_dirs {
                std::fs::create_dir_all(dir).map_err(|e| {
                    format!("Failed to create local directory '{}': {e}", dir.display())
                })?;
            }
        }
    }

    let files_total = items.len();
    let total_bytes: u64 = items.iter().map(|i| i.size).sum();

    if files_total == 0 {
        let _ = conn.sftp.close().await;
        emit_progress(
            app,
            TransferProgressEvent {
                transfer_id: tid.clone(),
                status: "completed".to_string(),
                current_file: String::new(),
                current_file_bytes: 0,
                current_file_total: 0,
                transferred_bytes: 0,
                total_bytes: 0,
                files_done: 0,
                files_total: 0,
                speed_bps: 0.0,
                eta_seconds: Some(0.0),
                log_entry: Some(TransferLogEntry {
                    file: String::new(),
                    action: "info".to_string(),
                    bytes: 0,
                    message: "No files found to transfer.".to_string(),
                }),
                error: None,
            },
        );
        return Ok(());
    }

    let start = Instant::now();
    let mut transferred_bytes: u64 = 0;
    let mut files_done: usize = 0;
    let mut buf = vec![0u8; CHUNK_SIZE];

    for item in items {
        if cancel_flag.load(Ordering::Relaxed) {
            let _ = conn.sftp.close().await;
            emit_progress(
                app,
                TransferProgressEvent {
                    transfer_id: tid.clone(),
                    status: "cancelled".to_string(),
                    current_file: item.remote,
                    current_file_bytes: 0,
                    current_file_total: item.size,
                    transferred_bytes,
                    total_bytes,
                    files_done,
                    files_total,
                    speed_bps: 0.0,
                    eta_seconds: None,
                    log_entry: Some(TransferLogEntry {
                        file: String::new(),
                        action: "info".to_string(),
                        bytes: 0,
                        message: "Transfer cancelled by user.".to_string(),
                    }),
                    error: None,
                },
            );
            return Ok(());
        }

        let display_name = match req.direction {
            TransferDirection::Upload => item.local.to_string_lossy().to_string(),
            TransferDirection::Download => item.remote.clone(),
        };

        // Conflict check
        let should_skip = match (&req.direction, &req.conflict_policy) {
            (TransferDirection::Upload, ConflictPolicy::Skip) => {
                conn.sftp.try_exists(&item.remote).await.unwrap_or(false)
            }
            (TransferDirection::Download, ConflictPolicy::Skip) => item.local.exists(),
            _ => false,
        };

        if should_skip {
            files_done += 1;
            transferred_bytes += item.size;
            let (speed_bps, eta_seconds) = calc_speed_and_eta(start, transferred_bytes, total_bytes);
            emit_progress(
                app,
                TransferProgressEvent {
                    transfer_id: tid.clone(),
                    status: "running".to_string(),
                    current_file: display_name.clone(),
                    current_file_bytes: item.size,
                    current_file_total: item.size,
                    transferred_bytes,
                    total_bytes,
                    files_done,
                    files_total,
                    speed_bps,
                    eta_seconds,
                    log_entry: Some(TransferLogEntry {
                        file: display_name,
                        action: "skipped".to_string(),
                        bytes: item.size,
                        message: "Skipped (already exists)".to_string(),
                    }),
                    error: None,
                },
            );
            continue;
        }

        let mut file_bytes: u64 = 0;
        let mut last_emit = Instant::now() - PROGRESS_INTERVAL;

        match req.direction {
            TransferDirection::Upload => {
                if let Some(parent) = item.remote.rsplit_once('/').map(|(p, _)| p) {
                    ensure_remote_dir(&conn.sftp, parent).await?;
                }
                let mut local_file = tokio::fs::File::open(&item.local).await.map_err(|e| {
                    format!("Failed to open local file '{}': {e}", item.local.display())
                })?;
                let mut remote_file = conn.sftp.create(&item.remote).await.map_err(|e| {
                    format!("Failed to create remote file '{}': {e}", item.remote)
                })?;

                loop {
                    if cancel_flag.load(Ordering::Relaxed) {
                        let _ = remote_file.shutdown().await;
                        let _ = conn.sftp.close().await;
                        emit_progress(
                            app,
                            TransferProgressEvent {
                                transfer_id: tid.clone(),
                                status: "cancelled".to_string(),
                                current_file: display_name,
                                current_file_bytes: file_bytes,
                                current_file_total: item.size,
                                transferred_bytes,
                                total_bytes,
                                files_done,
                                files_total,
                                speed_bps: 0.0,
                                eta_seconds: None,
                                log_entry: Some(TransferLogEntry {
                                    file: String::new(),
                                    action: "info".to_string(),
                                    bytes: 0,
                                    message: "Transfer cancelled by user.".to_string(),
                                }),
                                error: None,
                            },
                        );
                        return Ok(());
                    }

                    let n = local_file.read(&mut buf).await.map_err(|e| {
                        format!("Read error on '{}': {e}", item.local.display())
                    })?;
                    if n == 0 {
                        break;
                    }
                    remote_file.write_all(&buf[..n]).await.map_err(|e| {
                        format!("Write error on '{}': {e}", item.remote)
                    })?;
                    file_bytes += n as u64;
                    transferred_bytes += n as u64;

                    if last_emit.elapsed() >= PROGRESS_INTERVAL {
                        last_emit = Instant::now();
                        let (speed_bps, eta_seconds) =
                            calc_speed_and_eta(start, transferred_bytes, total_bytes);
                        emit_progress(
                            app,
                            TransferProgressEvent {
                                transfer_id: tid.clone(),
                                status: "running".to_string(),
                                current_file: display_name.clone(),
                                current_file_bytes: file_bytes,
                                current_file_total: item.size,
                                transferred_bytes,
                                total_bytes,
                                files_done,
                                files_total,
                                speed_bps,
                                eta_seconds,
                                log_entry: None,
                                error: None,
                            },
                        );
                    }
                }
                remote_file.shutdown().await.map_err(|e| {
                    format!("Failed to finalize remote file '{}': {e}", item.remote)
                })?;
            }
            TransferDirection::Download => {
                if let Some(parent) = item.local.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| {
                        format!("Failed to create local dir '{}': {e}", parent.display())
                    })?;
                }
                let mut remote_file = conn.sftp.open(&item.remote).await.map_err(|e| {
                    format!("Failed to open remote file '{}': {e}", item.remote)
                })?;
                let mut local_file = tokio::fs::File::create(&item.local).await.map_err(|e| {
                    format!("Failed to create local file '{}': {e}", item.local.display())
                })?;

                loop {
                    if cancel_flag.load(Ordering::Relaxed) {
                        let _ = local_file.flush().await;
                        let _ = conn.sftp.close().await;
                        emit_progress(
                            app,
                            TransferProgressEvent {
                                transfer_id: tid.clone(),
                                status: "cancelled".to_string(),
                                current_file: display_name,
                                current_file_bytes: file_bytes,
                                current_file_total: item.size,
                                transferred_bytes,
                                total_bytes,
                                files_done,
                                files_total,
                                speed_bps: 0.0,
                                eta_seconds: None,
                                log_entry: Some(TransferLogEntry {
                                    file: String::new(),
                                    action: "info".to_string(),
                                    bytes: 0,
                                    message: "Transfer cancelled by user.".to_string(),
                                }),
                                error: None,
                            },
                        );
                        return Ok(());
                    }

                    let n = remote_file.read(&mut buf).await.map_err(|e| {
                        format!("Read error on '{}': {e}", item.remote)
                    })?;
                    if n == 0 {
                        break;
                    }
                    local_file.write_all(&buf[..n]).await.map_err(|e| {
                        format!("Write error on '{}': {e}", item.local.display())
                    })?;
                    file_bytes += n as u64;
                    transferred_bytes += n as u64;

                    if last_emit.elapsed() >= PROGRESS_INTERVAL {
                        last_emit = Instant::now();
                        let (speed_bps, eta_seconds) =
                            calc_speed_and_eta(start, transferred_bytes, total_bytes);
                        emit_progress(
                            app,
                            TransferProgressEvent {
                                transfer_id: tid.clone(),
                                status: "running".to_string(),
                                current_file: display_name.clone(),
                                current_file_bytes: file_bytes,
                                current_file_total: item.size,
                                transferred_bytes,
                                total_bytes,
                                files_done,
                                files_total,
                                speed_bps,
                                eta_seconds,
                                log_entry: None,
                                error: None,
                            },
                        );
                    }
                }
                local_file.flush().await.map_err(|e| {
                    format!("Failed to flush local file '{}': {e}", item.local.display())
                })?;
            }
        }

        files_done += 1;
        let (speed_bps, eta_seconds) = calc_speed_and_eta(start, transferred_bytes, total_bytes);
        let action_str = match req.direction {
            TransferDirection::Upload => "uploaded",
            TransferDirection::Download => "downloaded",
        };
        emit_progress(
            app,
            TransferProgressEvent {
                transfer_id: tid.clone(),
                status: "running".to_string(),
                current_file: display_name.clone(),
                current_file_bytes: file_bytes,
                current_file_total: item.size,
                transferred_bytes,
                total_bytes,
                files_done,
                files_total,
                speed_bps,
                eta_seconds,
                log_entry: Some(TransferLogEntry {
                    file: display_name,
                    action: action_str.to_string(),
                    bytes: file_bytes,
                    message: format!("Completed ({} bytes)", file_bytes),
                }),
                error: None,
            },
        );
    }

    let _ = conn.sftp.close().await;
    let (speed_bps, _) = calc_speed_and_eta(start, transferred_bytes, total_bytes);

    emit_progress(
        app,
        TransferProgressEvent {
            transfer_id: tid.clone(),
            status: "completed".to_string(),
            current_file: String::new(),
            current_file_bytes: 0,
            current_file_total: 0,
            transferred_bytes,
            total_bytes,
            files_done,
            files_total,
            speed_bps,
            eta_seconds: Some(0.0),
            log_entry: Some(TransferLogEntry {
                file: String::new(),
                action: "info".to_string(),
                bytes: transferred_bytes,
                message: format!("All {} file(s) transferred.", files_done),
            }),
            error: None,
        },
    );

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate_safe_entry_name;

    #[test]
    fn rejects_traversal_and_unsafe_names() {
        for bad in [
            "",
            ".",
            "..",
            "../evil",
            "a/b",
            "a\\b",
            "C:\\evil",
            "\\\\srv\\share",
            "CON",
            "nul.txt",
            "com1",
            "LPT9.log",
            "bad.",
            "bad ",
            "a\0b",
            "bad\nname",
        ] {
            assert!(
                validate_safe_entry_name(bad).is_err(),
                "expected '{bad}' to be rejected"
            );
        }
    }

    #[test]
    fn accepts_valid_entry_names() {
        for ok in ["index.html", ".env", "backup 2026.tar.gz", "my-file_v1.json"] {
            assert_eq!(validate_safe_entry_name(ok), Ok(ok));
        }
    }
}
