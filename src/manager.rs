use crate::config::{mount_log_path_for, tray_config_path, MountConfig, RcloneTrayConfig};
use serde::Deserialize;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MountState {
    Stopped,
    Starting,
    Connected,
    Reconnecting,
    Error(String),
}

#[derive(Debug, Clone)]
pub struct MountSlotStatus {
    pub name: String,
    pub mount_point: String,
    pub state: MountState,
    pub speed_bps: f64,
    pub active_count: usize,
}

#[derive(Debug, Clone)]
pub struct RcloneStatus {
    pub state: MountState,
    pub started_at: Option<Instant>,
    pub speed_bps: f64,
    pub active_count: usize,
    pub mounts: Vec<MountSlotStatus>,
}

impl Default for RcloneStatus {
    fn default() -> Self {
        Self {
            state: MountState::Stopped,
            started_at: None,
            speed_bps: 0.0,
            active_count: 0,
            mounts: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum ManagerCmd {
    StartAll,
    StopAll,
    RestartAll,
    ToggleMount(usize),
    UpdateConfig(RcloneTrayConfig),
    Shutdown,
}

#[derive(Deserialize)]
struct RcCoreStats {
    #[serde(default)]
    speed: f64,
    #[serde(default)]
    transferring: Option<Vec<RcTransfer>>,
}

#[derive(Deserialize)]
struct RcTransfer {
    #[serde(default)]
    speed: f64,
}

struct MountRuntime {
    cfg: MountConfig,
    want_running: bool,
    child: Option<Child>,
    state: MountState,
    started_at: Option<Instant>,
    last_attempt: Instant,
    last_mount_check: Instant,
    speed_bps: f64,
    active_count: usize,
}

impl MountRuntime {
    fn new(cfg: MountConfig, auto_mount: bool) -> Self {
        let want = auto_mount && cfg.enabled;
        Self {
            cfg,
            want_running: want,
            child: None,
            state: MountState::Stopped,
            started_at: None,
            last_attempt: Instant::now() - Duration::from_secs(60),
            last_mount_check: Instant::now(),
            speed_bps: 0.0,
            active_count: 0,
        }
    }
}

pub struct RcloneManager {
    pub status: Arc<Mutex<RcloneStatus>>,
    tx: std::sync::mpsc::Sender<ManagerCmd>,
}

impl RcloneManager {
    pub fn spawn(initial_cfg: RcloneTrayConfig) -> Self {
        let status = Arc::new(Mutex::new(RcloneStatus::default()));
        let status_bg = Arc::clone(&status);
        let (tx, rx) = std::sync::mpsc::channel::<ManagerCmd>();

        thread::spawn(move || {
            let mut cfg = initial_cfg;
            let mut slots: Vec<MountRuntime> = cfg
                .mounts
                .iter()
                .cloned()
                .map(|m| MountRuntime::new(m, cfg.auto_mount))
                .collect();
            let mut last_cfg_mtime: Option<SystemTime> = config_mtime();
            let mut last_cfg_check = Instant::now();

            loop {
                while let Ok(cmd) = rx.try_recv() {
                    match cmd {
                        ManagerCmd::StartAll => {
                            for s in &mut slots {
                                if s.cfg.enabled {
                                    s.want_running = true;
                                    s.last_attempt = Instant::now() - Duration::from_secs(60);
                                }
                            }
                        }
                        ManagerCmd::StopAll => {
                            for s in &mut slots {
                                s.want_running = false;
                                stop_child(&mut s.child, s.cfg.rc_port);
                                s.state = MountState::Stopped;
                                s.started_at = None;
                                s.speed_bps = 0.0;
                                s.active_count = 0;
                            }
                        }
                        ManagerCmd::RestartAll => {
                            for s in &mut slots {
                                stop_child(&mut s.child, s.cfg.rc_port);
                                s.want_running = s.cfg.enabled;
                                s.started_at = None;
                                s.last_attempt = Instant::now() - Duration::from_secs(60);
                            }
                        }
                        ManagerCmd::ToggleMount(idx) => {
                            if let Some(s) = slots.get_mut(idx) {
                                if s.want_running {
                                    s.want_running = false;
                                    stop_child(&mut s.child, s.cfg.rc_port);
                                    s.state = MountState::Stopped;
                                    s.started_at = None;
                                    s.speed_bps = 0.0;
                                    s.active_count = 0;
                                } else {
                                    s.want_running = true;
                                    s.last_attempt = Instant::now() - Duration::from_secs(60);
                                }
                            }
                        }
                        ManagerCmd::UpdateConfig(new_cfg) => {
                            let prev_want: Vec<(String, bool)> = slots
                                .iter()
                                .map(|s| (s.cfg.mount_point.clone(), s.want_running))
                                .collect();
                            for s in &mut slots {
                                stop_child(&mut s.child, s.cfg.rc_port);
                            }
                            cfg = new_cfg;
                            let _ = cfg.save();
                            last_cfg_mtime = config_mtime();
                            slots = cfg
                                .mounts
                                .iter()
                                .cloned()
                                .map(|m| {
                                    let was = prev_want
                                        .iter()
                                        .find(|(mp, _)| *mp == m.mount_point)
                                        .map(|(_, w)| *w)
                                        .unwrap_or(cfg.auto_mount);
                                    MountRuntime::new(m, was)
                                })
                                .collect();
                        }
                        ManagerCmd::Shutdown => {
                            for s in &mut slots {
                                stop_child(&mut s.child, s.cfg.rc_port);
                            }
                            return;
                        }
                    }
                }

                // Auto-reload tray_config.json if modified externally
                if last_cfg_check.elapsed() >= Duration::from_secs(2) {
                    last_cfg_check = Instant::now();
                    let cur_mtime = config_mtime();
                    if cur_mtime.is_some() && cur_mtime != last_cfg_mtime {
                        last_cfg_mtime = cur_mtime;
                        let new_cfg = RcloneTrayConfig::load();
                        for s in &mut slots {
                            stop_child(&mut s.child, s.cfg.rc_port);
                        }
                        cfg = new_cfg;
                        slots = cfg
                            .mounts
                            .iter()
                            .cloned()
                            .map(|m| MountRuntime::new(m, cfg.auto_mount))
                            .collect();
                    }
                }

                // Poll each mount slot
                for s in &mut slots {
                    if let Some(ref mut ch) = s.child {
                        match ch.try_wait() {
                            Ok(Some(exit)) => {
                                s.child = None;
                                s.started_at = None;
                                s.speed_bps = 0.0;
                                s.active_count = 0;
                                if s.want_running && cfg.auto_reconnect {
                                    s.state = MountState::Reconnecting;
                                } else {
                                    s.state = MountState::Error(format!("exited ({exit})"));
                                    s.want_running = false;
                                }
                            }
                            Ok(None) => {
                                if let Some(stats) = poll_rc_stats(s.cfg.rc_port) {
                                    s.state = MountState::Connected;
                                    if s.started_at.is_none() {
                                        s.started_at = Some(Instant::now());
                                    }
                                    let transfers = stats.transferring.unwrap_or_default();
                                    s.active_count = transfers.len();
                                    let instant_speed: f64 = transfers.iter().map(|t| t.speed).sum();
                                    s.speed_bps = if instant_speed > 0.0 {
                                        instant_speed
                                    } else if s.active_count > 0 {
                                        stats.speed
                                    } else {
                                        0.0
                                    };
                                }

                                if cfg.auto_reconnect
                                    && s.last_mount_check.elapsed() >= Duration::from_secs(12)
                                {
                                    s.last_mount_check = Instant::now();
                                    let up_long_enough = s
                                        .started_at
                                        .map(|t| t.elapsed() >= Duration::from_secs(15))
                                        .unwrap_or(false);
                                    if up_long_enough && !mount_point_exists(&s.cfg.mount_point) {
                                        stop_child(&mut s.child, s.cfg.rc_port);
                                        s.state = MountState::Reconnecting;
                                        s.started_at = None;
                                    }
                                }
                            }
                            Err(e) => {
                                s.child = None;
                                s.state = MountState::Error(e.to_string());
                            }
                        }
                    } else if s.want_running {
                        let delay = Duration::from_secs(cfg.reconnect_delay_sec.max(2));
                        if s.last_attempt.elapsed() >= delay {
                            s.last_attempt = Instant::now();
                            s.state = MountState::Starting;
                            match spawn_mount(&cfg, &s.cfg) {
                                Ok(ch) => {
                                    s.child = Some(ch);
                                    s.started_at = Some(Instant::now());
                                }
                                Err(e) => {
                                    if cfg.auto_reconnect {
                                        s.state = MountState::Reconnecting;
                                    } else {
                                        s.state = MountState::Error(e);
                                        s.want_running = false;
                                    }
                                }
                            }
                        }
                    }
                }

                // Aggregate status
                let mut total_speed = 0.0;
                let mut total_active = 0usize;
                let mut earliest_start: Option<Instant> = None;
                let mut any_connected = false;
                let mut any_starting = false;
                let mut any_reconnecting = false;
                let mut first_err: Option<String> = None;

                let slot_statuses: Vec<MountSlotStatus> = slots
                    .iter()
                    .map(|s| {
                        total_speed += s.speed_bps;
                        total_active += s.active_count;
                        if let Some(st) = s.started_at {
                            earliest_start = Some(match earliest_start {
                                Some(prev) if prev < st => prev,
                                _ => st,
                            });
                        }
                        match &s.state {
                            MountState::Connected => any_connected = true,
                            MountState::Starting => any_starting = true,
                            MountState::Reconnecting => any_reconnecting = true,
                            MountState::Error(e) if first_err.is_none() => {
                                first_err = Some(e.clone())
                            }
                            _ => {}
                        }
                        MountSlotStatus {
                            name: s.cfg.name.clone(),
                            mount_point: s.cfg.mount_point.clone(),
                            state: s.state.clone(),
                            speed_bps: s.speed_bps,
                            active_count: s.active_count,
                        }
                    })
                    .collect();

                let agg_state = if any_connected {
                    MountState::Connected
                } else if any_reconnecting {
                    MountState::Reconnecting
                } else if any_starting {
                    MountState::Starting
                } else if let Some(e) = first_err {
                    MountState::Error(e)
                } else {
                    MountState::Stopped
                };

                {
                    let mut st = status_bg.lock().unwrap();
                    st.state = agg_state;
                    st.started_at = earliest_start;
                    st.speed_bps = total_speed;
                    st.active_count = total_active;
                    st.mounts = slot_statuses;
                }

                thread::sleep(Duration::from_millis(800));
            }
        });

        Self { status, tx }
    }

    pub fn send(&self, cmd: ManagerCmd) {
        let _ = self.tx.send(cmd);
    }
}

fn spawn_mount(global: &RcloneTrayConfig, m: &MountConfig) -> Result<Child, String> {
    let log_path = mount_log_path_for(&m.name);
    if let Some(parent) = log_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let mut cmd = Command::new(&global.rclone_path);
    cmd.arg("mount")
        .arg(&m.remote)
        .arg(&m.mount_point)
        .arg("--config")
        .arg(&global.config_path)
        .arg("--no-console")
        .arg("--rc")
        .arg("--rc-no-auth")
        .arg("--rc-addr")
        .arg(format!("127.0.0.1:{}", m.rc_port))
        .arg("--vfs-cache-mode")
        .arg(&m.vfs_cache_mode)
        .arg("--vfs-cache-max-size")
        .arg(&m.vfs_cache_max_size)
        .arg("--vfs-cache-max-age")
        .arg(&m.vfs_cache_max_age)
        .arg("--drive-chunk-size")
        .arg(&m.drive_chunk_size)
        .arg("--buffer-size")
        .arg(&m.buffer_size)
        .arg("--retries")
        .arg("999")
        .arg("--low-level-retries")
        .arg("20")
        .arg("--timeout")
        .arg("5m")
        .arg("--contimeout")
        .arg("30s")
        .arg("--volname")
        .arg(&m.volname)
        .arg("--log-file")
        .arg(&log_path)
        .arg("--log-level")
        .arg("NOTICE");

    for extra in m.extra_args.split_whitespace() {
        cmd.arg(extra);
    }

    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);

    cmd.spawn().map_err(|e| format!("Failed to start rclone: {e}"))
}

fn stop_child(child: &mut Option<Child>, rc_port: u16) {
    if let Some(mut ch) = child.take() {
        let _ = send_rc_post(rc_port, "/core/quit");
        for _ in 0..10 {
            if let Ok(Some(_)) = ch.try_wait() {
                return;
            }
            thread::sleep(Duration::from_millis(150));
        }
        let _ = ch.kill();
        let _ = ch.wait();
    }
}

fn poll_rc_stats(rc_port: u16) -> Option<RcCoreStats> {
    let body = send_rc_post(rc_port, "/core/stats")?;
    serde_json::from_str::<RcCoreStats>(&body).ok()
}

fn send_rc_post(rc_port: u16, path: &str) -> Option<String> {
    let addr: SocketAddr = format!("127.0.0.1:{rc_port}").parse().ok()?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(350)).ok()?;
    let _ = stream.set_read_timeout(Some(Duration::from_millis(400)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(400)));
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{rc_port}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).ok()?;
    let mut resp = String::new();
    let _ = stream.read_to_string(&mut resp);
    resp.split("\r\n\r\n").nth(1).map(|s| s.to_string())
}

fn config_mtime() -> Option<SystemTime> {
    std::fs::metadata(tray_config_path())
        .ok()
        .and_then(|m| m.modified().ok())
}

fn mount_point_exists(mp: &str) -> bool {
    let trimmed = mp.trim_end_matches('\\');
    Path::new(&format!("{trimmed}\\")).exists()
}
