use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SshProfile {
    pub id: String,
    pub name: String,
    pub hostname: String,
    pub port: u16,
    pub user: String,
    pub identity_file: String,
    pub source: String, // "ssh_config" | "custom"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SshKeyEntry {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SshDiscovery {
    pub profiles: Vec<SshProfile>,
    pub keys: Vec<SshKeyEntry>,
    pub ssh_dir: String,
}

pub fn expand_tilde(raw: &str) -> PathBuf {
    let trimmed = raw.trim().trim_matches('"').trim_matches('\'');
    if let Some(rest) = trimmed.strip_prefix("~/").or_else(|| trimmed.strip_prefix("~\\")) {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    } else if trimmed == "~" {
        if let Some(home) = dirs::home_dir() {
            return home;
        }
    }
    PathBuf::from(trimmed)
}

fn ssh_dir_path() -> Option<PathBuf> {
    dirs::home_dir().map(|h| h.join(".ssh"))
}

fn custom_profiles_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to resolve app data dir: {e}"))?;
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create app data dir: {e}"))?;
    Ok(dir.join("profiles.json"))
}

fn parse_ssh_config_file(config_path: &Path, default_key: &str) -> Vec<SshProfile> {
    let Ok(content) = fs::read_to_string(config_path) else {
        return Vec::new();
    };

    let mut profiles = Vec::new();
    let mut current_hosts: Vec<String> = Vec::new();
    let mut hostname: Option<String> = None;
    let mut user: Option<String> = None;
    let mut port: Option<u16> = None;
    let mut identity_file: Option<String> = None;

    let flush = |hosts: &Vec<String>,
                 hostname: &Option<String>,
                 user: &Option<String>,
                 port: &Option<u16>,
                 identity: &Option<String>,
                 out: &mut Vec<SshProfile>| {
        for h in hosts {
            if h.contains('*') || h.contains('?') || h.starts_with('!') {
                continue;
            }
            let resolved_host = hostname.clone().unwrap_or_else(|| h.clone());
            let resolved_user = user.clone().unwrap_or_else(|| {
                std::env::var("USERNAME")
                    .or_else(|_| std::env::var("USER"))
                    .unwrap_or_else(|_| "root".into())
            });
            let resolved_port = port.unwrap_or(22);
            let resolved_key = identity
                .as_ref()
                .map(|p| expand_tilde(p).to_string_lossy().to_string())
                .unwrap_or_else(|| default_key.to_string());

            out.push(SshProfile {
                id: format!("cfg:{h}"),
                name: h.clone(),
                hostname: resolved_host,
                port: resolved_port,
                user: resolved_user,
                identity_file: resolved_key,
                source: "ssh_config".to_string(),
            });
        }
    };

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // Strip inline comments not inside quotes (simple split)
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }

        let mut parts = line.splitn(2, |c: char| c.is_whitespace() || c == '=');
        let key = parts.next().unwrap_or("").trim().to_ascii_lowercase();
        let val = parts
            .next()
            .unwrap_or("")
            .trim()
            .trim_start_matches('=')
            .trim()
            .to_string();

        if val.is_empty() {
            continue;
        }

        match key.as_str() {
            "host" => {
                if !current_hosts.is_empty() {
                    flush(
                        &current_hosts,
                        &hostname,
                        &user,
                        &port,
                        &identity_file,
                        &mut profiles,
                    );
                }
                current_hosts = val.split_whitespace().map(|s| s.to_string()).collect();
                hostname = None;
                user = None;
                port = None;
                identity_file = None;
            }
            "hostname" => hostname = Some(val.trim_matches('"').to_string()),
            "user" => user = Some(val.trim_matches('"').to_string()),
            "port" => {
                if let Ok(p) = val.parse::<u16>() {
                    port = Some(p);
                }
            }
            "identityfile" => {
                if identity_file.is_none() {
                    identity_file = Some(val);
                }
            }
            _ => {}
        }
    }

    if !current_hosts.is_empty() {
        flush(
            &current_hosts,
            &hostname,
            &user,
            &port,
            &identity_file,
            &mut profiles,
        );
    }

    profiles
}

fn scan_ssh_keys(ssh_dir: &Path) -> Vec<SshKeyEntry> {
    let Ok(entries) = fs::read_dir(ssh_dir) else {
        return Vec::new();
    };

    let mut keys = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > 64 * 1024 {
            continue;
        }
        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let lower = file_name.to_ascii_lowercase();
        if lower.ends_with(".pub")
            || lower.starts_with("known_hosts")
            || lower == "config"
            || lower.starts_with("authorized_keys")
            || lower.ends_with(".log")
            || lower.ends_with(".bak")
        {
            continue;
        }

        // Verify it looks like a private key header
        if let Ok(content) = fs::read_to_string(&path) {
            if content.contains("PRIVATE KEY-----") {
                keys.push(SshKeyEntry {
                    name: file_name.to_string(),
                    path: path.to_string_lossy().to_string(),
                });
            }
        }
    }

    keys.sort_by(|a, b| a.name.cmp(&b.name));
    keys
}

fn read_custom_profiles(app: &AppHandle) -> Vec<SshProfile> {
    let Ok(path) = custom_profiles_path(app) else {
        return Vec::new();
    };
    let Ok(content) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<SshProfile>>(&content).unwrap_or_default()
}

fn write_custom_profiles(app: &AppHandle, profiles: &[SshProfile]) -> Result<(), String> {
    let path = custom_profiles_path(app)?;
    let json = serde_json::to_string_pretty(profiles)
        .map_err(|e| format!("Failed to serialize profiles: {e}"))?;
    fs::write(path, json).map_err(|e| format!("Failed to write profiles: {e}"))
}

#[tauri::command]
pub fn load_ssh_discovery(app: AppHandle) -> Result<SshDiscovery, String> {
    let ssh_dir = ssh_dir_path();
    let keys = ssh_dir
        .as_ref()
        .map(|d| scan_ssh_keys(d))
        .unwrap_or_default();

    let default_key = keys
        .first()
        .map(|k| k.path.clone())
        .unwrap_or_default();

    let mut profiles = ssh_dir
        .as_ref()
        .map(|d| parse_ssh_config_file(&d.join("config"), &default_key))
        .unwrap_or_default();

    let custom = read_custom_profiles(&app);
    profiles.extend(custom);

    Ok(SshDiscovery {
        profiles,
        keys,
        ssh_dir: ssh_dir
            .map(|d| d.to_string_lossy().to_string())
            .unwrap_or_default(),
    })
}

#[tauri::command]
pub fn save_custom_profile(app: AppHandle, mut profile: SshProfile) -> Result<Vec<SshProfile>, String> {
    profile.name = profile.name.trim().to_string();
    profile.hostname = profile.hostname.trim().to_string();
    profile.user = profile.user.trim().to_string();
    profile.identity_file = profile.identity_file.trim().to_string();

    if profile.name.is_empty() || profile.name.chars().any(|c| c.is_control()) {
        return Err("Profile name is empty or contains invalid control characters.".into());
    }
    if profile.hostname.is_empty() || profile.hostname.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("Hostname is empty or contains invalid characters.".into());
    }
    if profile.user.is_empty() || profile.user.chars().any(|c| c.is_control()) {
        return Err("SSH user is empty or contains invalid control characters.".into());
    }
    if profile.port == 0 {
        return Err("SSH port must be between 1 and 65535.".into());
    }

    profile.source = "custom".to_string();
    if profile.id.trim().is_empty() {
        profile.id = format!(
            "custom:{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        );
    }

    let mut custom = read_custom_profiles(&app);
    if let Some(existing) = custom.iter_mut().find(|p| p.id == profile.id) {
        *existing = profile;
    } else {
        custom.push(profile);
    }

    write_custom_profiles(&app, &custom)?;
    Ok(load_ssh_discovery(app)?.profiles)
}

#[tauri::command]
pub fn delete_custom_profile(app: AppHandle, id: String) -> Result<Vec<SshProfile>, String> {
    let mut custom = read_custom_profiles(&app);
    custom.retain(|p| p.id != id);
    write_custom_profiles(&app, &custom)?;
    Ok(load_ssh_discovery(app)?.profiles)
}
