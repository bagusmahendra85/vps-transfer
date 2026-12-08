use crate::ssh_config::{expand_tilde, SshProfile};
use russh::client;
use russh::keys::{check_known_hosts, load_secret_key, PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use russh_sftp::client::SftpSession;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteListResult {
    pub current_path: String,
    pub entries: Vec<RemoteEntry>,
}

pub struct StrictClientHandler {
    pub host: String,
    pub port: u16,
}

impl client::Handler for StrictClientHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server_public_key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let key = match server_public_key {
            PublicKeyOrCertificate::PublicKey { key, .. } => key,
            PublicKeyOrCertificate::Certificate(_) => return Err(russh::Error::UnknownKey),
        };
        match check_known_hosts(&self.host, self.port, key) {
            Ok(true) => Ok(true),
            Ok(false) => Err(russh::Error::UnknownKey),
            Err(_) => Err(russh::Error::UnknownKey),
        }
    }
}

pub struct ConnectedSftp {
    pub _session: client::Handle<StrictClientHandler>,
    pub sftp: SftpSession,
}

pub async fn connect_sftp(
    profile: &SshProfile,
    passphrase: Option<&str>,
) -> Result<ConnectedSftp, String> {
    if profile.hostname.trim().is_empty() {
        return Err("Hostname is empty.".into());
    }
    if profile.user.trim().is_empty() {
        return Err("SSH user is empty.".into());
    }
    if profile.identity_file.trim().is_empty() {
        return Err("No SSH private key file selected.".into());
    }

    let key_path = expand_tilde(&profile.identity_file);
    if !key_path.exists() {
        return Err(format!(
            "SSH private key not found: {}",
            key_path.display()
        ));
    }

    let key_pair = load_secret_key(&key_path, passphrase).map_err(|e| {
        let msg = e.to_string();
        if msg.to_ascii_lowercase().contains("encrypted")
            || msg.to_ascii_lowercase().contains("passphrase")
            || msg.to_ascii_lowercase().contains("decrypt")
        {
            "KEY_PASSPHRASE_REQUIRED: Private key is encrypted or passphrase is incorrect.".to_string()
        } else {
            format!("Failed to load private key ({}): {msg}", key_path.display())
        }
    })?;

    let config = Arc::new(client::Config {
        inactivity_timeout: Some(Duration::from_secs(60)),
        ..Default::default()
    });

    let handler = StrictClientHandler {
        host: profile.hostname.clone(),
        port: profile.port,
    };

    let addr = (profile.hostname.as_str(), profile.port);
    let mut session = tokio::time::timeout(
        Duration::from_secs(20),
        client::connect(config, addr, handler),
    )
    .await
    .map_err(|_| {
        format!(
            "SSH connection to {}:{} timed out after 20s.",
            profile.hostname, profile.port
        )
    })?
    .map_err(|e| {
        let msg = e.to_string();
        if msg.contains("UnknownKey") || msg.contains("unknown key") {
            format!(
                "Host key verification failed for {}:{}. Verify the server host key fingerprint and add it to ~/.ssh/known_hosts.",
                profile.hostname, profile.port
            )
        } else {
            format!("SSH connection to {}:{} failed: {msg}", profile.hostname, profile.port)
        }
    })?;

    let hash_alg = session
        .best_supported_rsa_hash()
        .await
        .ok()
        .flatten()
        .flatten();

    let auth_res = session
        .authenticate_publickey(
            &profile.user,
            PrivateKeyWithHashAlg::new(Arc::new(key_pair), hash_alg),
        )
        .await
        .map_err(|e| format!("Public key authentication error: {e}"))?;

    if !auth_res.success() {
        return Err(format!(
            "Authentication rejected by {} for user '{}'. Check that the selected key is authorized.",
            profile.hostname, profile.user
        ));
    }

    let channel = session
        .channel_open_session()
        .await
        .map_err(|e| format!("Failed to open SSH session channel: {e}"))?;

    channel
        .request_subsystem(true, "sftp")
        .await
        .map_err(|e| format!("Failed to start SFTP subsystem: {e}"))?;

    let sftp = SftpSession::new(channel.into_stream())
        .await
        .map_err(|e| format!("Failed to initialize SFTP session: {e}"))?;

    Ok(ConnectedSftp {
        _session: session,
        sftp,
    })
}

#[tauri::command]
pub async fn test_ssh_connection(
    profile: SshProfile,
    passphrase: Option<String>,
) -> Result<String, String> {
    let conn = connect_sftp(&profile, passphrase.as_deref()).await?;
    let home = conn
        .sftp
        .canonicalize(".")
        .await
        .unwrap_or_else(|_| "/".to_string());
    let _ = conn.sftp.close().await;
    Ok(home)
}

#[tauri::command]
pub async fn list_remote_dir(
    profile: SshProfile,
    passphrase: Option<String>,
    path: String,
) -> Result<RemoteListResult, String> {
    let conn = connect_sftp(&profile, passphrase.as_deref()).await?;

    let target = if path.trim().is_empty() || path.trim() == "~" {
        conn.sftp
            .canonicalize(".")
            .await
            .map_err(|e| format!("Failed to resolve remote home directory: {e}"))?
    } else if let Some(rest) = path.trim().strip_prefix("~/") {
        let home = conn
            .sftp
            .canonicalize(".")
            .await
            .map_err(|e| format!("Failed to resolve remote home directory: {e}"))?;
        format!("{}/{}", home.trim_end_matches('/'), rest)
    } else {
        conn.sftp
            .canonicalize(path.trim())
            .await
            .unwrap_or_else(|_| path.trim().to_string())
    };

    let read_dir = conn
        .sftp
        .read_dir(&target)
        .await
        .map_err(|e| format!("Failed to list '{}': {e}", target))?;

    let mut entries = Vec::new();
    for entry in read_dir {
        let name = entry.file_name();
        if name == "." || name == ".." {
            continue;
        }
        if crate::transfer::validate_safe_entry_name(&name).is_err() {
            continue;
        }
        let meta = entry.metadata();
        let is_dir = meta.is_dir();
        let size = meta.size.unwrap_or(0);
        let modified = meta.mtime.map(|m| m as u64);
        let full_path = if target == "/" {
            format!("/{name}")
        } else {
            format!("{}/{}", target.trim_end_matches('/'), name)
        };

        entries.push(RemoteEntry {
            name,
            path: full_path,
            is_dir,
            size,
            modified,
        });
    }

    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    let _ = conn.sftp.close().await;

    Ok(RemoteListResult {
        current_path: target,
        entries,
    })
}
