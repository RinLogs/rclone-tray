use serde::{Deserialize, Serialize};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x08000000;
const REG_RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const REG_VALUE_NAME: &str = "RcloneTrayCustom";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MountConfig {
    pub name: String,
    pub enabled: bool,
    pub remote: String,
    pub mount_point: String,
    pub volname: String,
    pub vfs_cache_mode: String,
    pub vfs_cache_max_size: String,
    pub vfs_cache_max_age: String,
    pub drive_chunk_size: String,
    pub buffer_size: String,
    pub extra_args: String,
    pub rc_port: u16,
}

impl Default for MountConfig {
    fn default() -> Self {
        Self {
            name: "AgyDrive".to_string(),
            enabled: true,
            remote: "gdrive:AgyDrive".to_string(),
            mount_point: "G:".to_string(),
            volname: "Remote Drive".to_string(),
            vfs_cache_mode: "full".to_string(),
            vfs_cache_max_size: "2G".to_string(),
            vfs_cache_max_age: "72h".to_string(),
            drive_chunk_size: "128M".to_string(),
            buffer_size: "64M".to_string(),
            extra_args: "--links --dir-cache-time 30s --poll-interval 15s".to_string(),
            rc_port: 5572,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RcloneTrayConfig {
    pub rclone_path: String,
    pub config_path: String,
    pub auto_mount: bool,
    pub auto_reconnect: bool,
    pub reconnect_delay_sec: u64,
    pub mounts: Vec<MountConfig>,
    // Legacy single-mount fields for seamless migration
    #[serde(skip_serializing)]
    pub remote: Option<String>,
    #[serde(skip_serializing)]
    pub mount_point: Option<String>,
    #[serde(skip_serializing)]
    pub volname: Option<String>,
    #[serde(skip_serializing)]
    pub vfs_cache_mode: Option<String>,
    #[serde(skip_serializing)]
    pub vfs_cache_max_size: Option<String>,
    #[serde(skip_serializing)]
    pub vfs_cache_max_age: Option<String>,
    #[serde(skip_serializing)]
    pub drive_chunk_size: Option<String>,
    #[serde(skip_serializing)]
    pub buffer_size: Option<String>,
    #[serde(skip_serializing)]
    pub extra_args: Option<String>,
    #[serde(skip_serializing)]
    pub rc_port: Option<u16>,
}

impl Default for RcloneTrayConfig {
    fn default() -> Self {
        Self {
            rclone_path: find_rclone_exe().unwrap_or_else(|| "rclone.exe".to_string()),
            config_path: default_rclone_conf_path().to_string_lossy().into_owned(),
            auto_mount: true,
            auto_reconnect: true,
            reconnect_delay_sec: 5,
            mounts: vec![MountConfig::default()],
            remote: None,
            mount_point: None,
            volname: None,
            vfs_cache_mode: None,
            vfs_cache_max_size: None,
            vfs_cache_max_age: None,
            drive_chunk_size: None,
            buffer_size: None,
            extra_args: None,
            rc_port: None,
        }
    }
}

pub fn app_data_rclone_dir() -> PathBuf {
    let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(appdata).join("rclone")
}

pub fn tray_config_path() -> PathBuf {
    app_data_rclone_dir().join("tray_config.json")
}

pub fn mount_log_path_for(name: &str) -> PathBuf {
    let safe: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    app_data_rclone_dir().join(format!("mount_{safe}.log"))
}

pub fn default_rclone_conf_path() -> PathBuf {
    app_data_rclone_dir().join("rclone.conf")
}

impl RcloneTrayConfig {
    pub fn load() -> Self {
        let path = tray_config_path();
        let mut cfg = if let Ok(text) = fs::read_to_string(&path) {
            serde_json::from_str::<Self>(&text).unwrap_or_default()
        } else {
            let d = Self::default();
            let _ = d.save();
            return d;
        };

        // Migrate legacy single-mount format if needed
        let mut migrated = false;
        if cfg.mounts.is_empty() {
            let mut m = MountConfig::default();
            if let Some(v) = cfg.remote.take() {
                m.remote = v;
                m.name = m.remote.split(':').last().unwrap_or("Drive").to_string();
                if m.name.is_empty() {
                    m.name = m.remote.trim_end_matches(':').to_string();
                }
            }
            if let Some(v) = cfg.mount_point.take() {
                m.mount_point = v;
            }
            if let Some(v) = cfg.volname.take() {
                m.volname = v;
            }
            if let Some(v) = cfg.vfs_cache_mode.take() {
                m.vfs_cache_mode = v;
            }
            if let Some(v) = cfg.vfs_cache_max_size.take() {
                m.vfs_cache_max_size = v;
            }
            if let Some(v) = cfg.vfs_cache_max_age.take() {
                m.vfs_cache_max_age = v;
            }
            if let Some(v) = cfg.drive_chunk_size.take() {
                m.drive_chunk_size = v;
            }
            if let Some(v) = cfg.buffer_size.take() {
                m.buffer_size = v;
            }
            if let Some(v) = cfg.extra_args.take() {
                m.extra_args = v;
            }
            if let Some(v) = cfg.rc_port.take() {
                m.rc_port = v;
            }
            cfg.mounts.push(m);
            migrated = true;
        }

        // Portable fallback if config was copied from another PC/user
        if cfg.rclone_path.is_empty() || !Path::new(&cfg.rclone_path).exists() {
            if let Some(found) = find_rclone_exe() {
                cfg.rclone_path = found;
            }
        }
        if cfg.config_path.is_empty() || !Path::new(&cfg.config_path).exists() {
            let def = default_rclone_conf_path();
            if def.exists() {
                cfg.config_path = def.to_string_lossy().into_owned();
            }
        }

        // Ensure unique rc_ports
        let mut used_ports = Vec::new();
        for (idx, m) in cfg.mounts.iter_mut().enumerate() {
            if m.rc_port == 0 || used_ports.contains(&m.rc_port) {
                m.rc_port = 5572 + idx as u16;
            }
            used_ports.push(m.rc_port);
        }

        if migrated {
            let _ = cfg.save();
        }
        cfg
    }

    pub fn save(&self) -> Result<(), String> {
        let path = tray_config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&path, json).map_err(|e| e.to_string())
    }
}

pub fn find_rclone_exe() -> Option<String> {
    if let Ok(out) = Command::new("where")
        .arg("rclone.exe")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        if out.status.success() {
            if let Some(line) = String::from_utf8_lossy(&out.stdout).lines().next() {
                let p = line.trim();
                if !p.is_empty() && Path::new(p).exists() {
                    return Some(p.to_string());
                }
            }
        }
    }

    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let pkgs = PathBuf::from(local).join("Microsoft\\WinGet\\Packages");
        if let Ok(entries) = fs::read_dir(&pkgs) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with("Rclone.Rclone") {
                    if let Ok(sub) = fs::read_dir(entry.path()) {
                        for s in sub.flatten() {
                            let candidate = s.path().join("rclone.exe");
                            if candidate.exists() {
                                return Some(candidate.to_string_lossy().into_owned());
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

pub fn is_autostart_enabled() -> bool {
    Command::new("reg")
        .args(["query", REG_RUN_KEY, "/v", REG_VALUE_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let val = format!("\"{}\"", exe.display());
        let out = Command::new("reg")
            .args([
                "add",
                REG_RUN_KEY,
                "/v",
                REG_VALUE_NAME,
                "/t",
                "REG_SZ",
                "/d",
                &val,
                "/f",
            ])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).into_owned());
        }
    } else {
        let _ = Command::new("reg")
            .args(["delete", REG_RUN_KEY, "/v", REG_VALUE_NAME, "/f"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
    Ok(())
}
