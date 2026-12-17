use crate::config::{
    is_autostart_enabled, set_autostart, tray_config_path, RcloneTrayConfig,
};
use crate::manager::{ManagerCmd, MountState, RcloneManager, RcloneStatus};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke, Vec2, ViewportBuilder, ViewportId};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x08000000;

const BG_DARK: Color32 = Color32::from_rgb(10, 10, 10);
const BG_HOVER: Color32 = Color32::from_rgb(34, 34, 34);
const ACCENT_YELLOW: Color32 = Color32::from_rgb(255, 204, 0);
const DANGER_RED: Color32 = Color32::from_rgb(239, 68, 68);
const OK_GREEN: Color32 = Color32::from_rgb(34, 197, 94);
const TRANSFER_CYAN: Color32 = Color32::from_rgb(56, 189, 248);
const TEXT_MAIN: Color32 = Color32::from_rgb(243, 244, 246);
const TEXT_MUTED: Color32 = Color32::from_rgb(156, 163, 175);
const BORDER_DASH: Color32 = Color32::from_rgb(90, 90, 90);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubMenu {
    Disks,
    Config,
    Autostart,
}

pub struct TrayApp {
    pub manager: RcloneManager,
    pub cfg: RcloneTrayConfig,
    pub autostart: bool,
    pub popup_open: Arc<AtomicBool>,
    pub was_popup_open: bool,
    pub popup_ever_focused: bool,
    pub popup_anchor: Arc<Mutex<Option<(f32, f32)>>>,
    pub popup_opened_at: Instant,
    pub tray_icon: tray_icon::TrayIcon,
    pub last_tray_update: Instant,
    pub last_tray_tip: String,
    pub active_sub: Option<SubMenu>,
    pub sub_y_offset: f32,
    pub last_popup_pos: Option<(f32, f32)>,
    pub should_exit: Arc<AtomicBool>,
}

impl TrayApp {
    pub fn new(
        cfg: RcloneTrayConfig,
        manager: RcloneManager,
        tray_icon: tray_icon::TrayIcon,
        popup_open: Arc<AtomicBool>,
        popup_anchor: Arc<Mutex<Option<(f32, f32)>>>,
        should_exit: Arc<AtomicBool>,
    ) -> Self {
        let autostart = is_autostart_enabled();
        Self {
            manager,
            cfg,
            autostart,
            popup_open,
            was_popup_open: false,
            popup_ever_focused: false,
            popup_anchor,
            popup_opened_at: Instant::now(),
            tray_icon,
            last_tray_update: Instant::now() - Duration::from_secs(5),
            last_tray_tip: String::new(),
            active_sub: None,
            sub_y_offset: 110.0,
            last_popup_pos: None,
            should_exit,
        }
    }

    fn apply_config(&mut self, new_cfg: RcloneTrayConfig) {
        self.cfg = new_cfg.clone();
        self.manager.send(ManagerCmd::UpdateConfig(new_cfg));
    }
}

impl eframe::App for TrayApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.should_exit.load(Ordering::Relaxed) {
            self.manager.send(ManagerCmd::Shutdown);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        ctx.request_repaint_after(Duration::from_millis(250));

        let status = self.manager.status.lock().unwrap().clone();

        // Update tray tooltip & icon every 1s
        if self.last_tray_update.elapsed() >= Duration::from_secs(1) {
            self.last_tray_update = Instant::now();
            let (_, state_str) = status_badge(&status);
            let tip = format!("Rclone: {state_str} | {}", format_speed(status.speed_bps));
            if tip != self.last_tray_tip {
                let _ = self.tray_icon.set_tooltip(Some(&tip));
                let dot = if status.active_count > 0 {
                    [56, 189, 248, 255]
                } else {
                    match status.state {
                        MountState::Connected => [34, 197, 94, 255],
                        MountState::Starting | MountState::Reconnecting => [255, 204, 0, 255],
                        MountState::Stopped | MountState::Error(_) => [239, 68, 68, 255],
                    }
                };
                let _ = self.tray_icon.set_icon(Some(crate::make_tray_icon(dot)));
                self.last_tray_tip = tip;
            }
        }

        let is_open = self.popup_open.load(Ordering::Relaxed);
        if is_open && !self.was_popup_open {
            self.popup_opened_at = Instant::now();
            self.popup_ever_focused = false;
            self.cfg = RcloneTrayConfig::load();
        }
        self.was_popup_open = is_open;

        if is_open {
            self.render_tray_popup(ctx, &status);
        } else {
            self.active_sub = None;
        }
    }
}

impl TrayApp {
    fn render_tray_popup(&mut self, ctx: &egui::Context, status: &RcloneStatus) {
        let popup_w = 210.0;
        let popup_h = 232.0;

        let (ax, ay) = self
            .popup_anchor
            .lock()
            .unwrap()
            .unwrap_or((1400.0, 900.0));
        let ppp = ctx.pixels_per_point();
        let mut lx = (ax / ppp - popup_w + 16.0).max(8.0);
        let mut ly = (ay / ppp - popup_h - 10.0).max(8.0);
        if let Some((plx, ply)) = self.last_popup_pos {
            lx = plx;
            ly = ply;
        }

        let main_id = ViewportId::from_hash_of("rclone_tray_popup_main");
        let sub_id = ViewportId::from_hash_of("rclone_tray_popup_sub1");

        if !self.popup_ever_focused {
            ctx.send_viewport_cmd_to(main_id, egui::ViewportCommand::Focus);
        }

        let mut close_popup = false;
        let mut main_focused = false;
        let mut sub_focused = false;

        ctx.show_viewport_immediate(
            main_id,
            ViewportBuilder::default()
                .with_title("rclone_tray_popup")
                .with_inner_size([popup_w, popup_h])
                .with_position([lx, ly])
                .with_decorations(false)
                .with_always_on_top()
                .with_taskbar(false)
                .with_resizable(false),
            |ctx, _| {
                ctx.request_repaint_after(Duration::from_millis(250));
                if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    close_popup = true;
                }
                main_focused = ctx.input(|i| i.focused);

                // Recompute position using this viewport's actual DPI & monitor bounds
                let actual_ppp = ctx.pixels_per_point();
                let mut target_x = (ax / actual_ppp - popup_w + 16.0).max(8.0);
                let mut target_y = (ay / actual_ppp - popup_h - 10.0).max(8.0);
                if let Some(mon) = ctx.input(|i| i.viewport().monitor_size) {
                    target_x = target_x.min((mon.x - popup_w - 8.0).max(8.0));
                    target_y = target_y.min((mon.y - popup_h - 48.0).max(8.0));
                }
                if self.last_popup_pos != Some((target_x, target_y)) {
                    self.last_popup_pos = Some((target_x, target_y));
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(Pos2::new(
                        target_x, target_y,
                    )));
                }

                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(BG_DARK).inner_margin(9.0))
                    .show(ctx, |ui| {
                        draw_dashed_rect(ui.painter(), ui.max_rect().expand(5.0), BORDER_DASH);

                        // Top status + uptime
                        ui.horizontal(|ui| {
                            let (col, text) = status_badge(status);
                            let (r, _) =
                                ui.allocate_exact_size(Vec2::splat(7.0), egui::Sense::hover());
                            ui.painter().rect_filled(r, 0.0, col);
                            ui.label(
                                RichText::new(text)
                                    .color(TEXT_MAIN)
                                    .strong()
                                    .monospace()
                                    .size(11.0),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(format_uptime(status.started_at))
                                            .color(ACCENT_YELLOW)
                                            .monospace()
                                            .size(11.0),
                                    );
                                },
                            );
                        });

                        ui.add_space(4.0);

                        // START / STOP button
                        let is_running =
                            !matches!(status.state, MountState::Stopped | MountState::Error(_));
                        let (btn_label, btn_bg, btn_fg) = if is_running {
                            ("STOP", DANGER_RED, Color32::WHITE)
                        } else {
                            ("START", ACCENT_YELLOW, Color32::BLACK)
                        };
                        if ui
                            .add_sized(
                                [ui.available_width(), 25.0],
                                egui::Button::new(
                                    RichText::new(btn_label)
                                        .color(btn_fg)
                                        .strong()
                                        .monospace()
                                        .size(11.5),
                                )
                                .fill(btn_bg)
                                .corner_radius(0.0),
                            )
                            .clicked()
                        {
                            self.manager.send(if is_running {
                                ManagerCmd::StopAll
                            } else {
                                ManagerCmd::StartAll
                            });
                        }

                        ui.add_space(4.0);
                        draw_hazard_stripe(ui, ui.available_width(), 5.0);
                        ui.add_space(6.0);

                        // Speed & Transfer status
                        ui.label(
                            RichText::new(format!("SPEED:    {}", format_speed(status.speed_bps)))
                                .color(TEXT_MAIN)
                                .monospace()
                                .size(10.5),
                        );
                        let transfer_str = if status.active_count == 0 {
                            "TRANSFER: IDLE".to_string()
                        } else {
                            format!("TRANSFER: ACTIVE ({})", status.active_count)
                        };
                        ui.label(
                            RichText::new(transfer_str)
                                .color(if status.active_count == 0 {
                                    TEXT_MUTED
                                } else {
                                    TRANSFER_CYAN
                                })
                                .monospace()
                                .size(10.5),
                        );

                        ui.add_space(6.0);

                        for (title, sub) in [
                            ("DRIVES", SubMenu::Disks),
                            ("CONFIG", SubMenu::Config),
                            ("AUTOSTART", SubMenu::Autostart),
                        ] {
                            let resp = popup_menu_row(
                                ui,
                                &format!("<  {title}"),
                                TEXT_MAIN,
                                self.active_sub == Some(sub),
                            );
                            if resp.hovered() || resp.clicked() {
                                self.active_sub = Some(sub);
                                self.sub_y_offset = resp.rect.top();
                            }
                        }

                        ui.add_space(5.0);
                        let sep_y = ui.cursor().top();
                        let sep_rect = ui.max_rect();
                        ui.painter().add(egui::Shape::dashed_line(
                            &[
                                Pos2::new(sep_rect.left(), sep_y),
                                Pos2::new(sep_rect.right(), sep_y),
                            ],
                            Stroke::new(1.0_f32, BORDER_DASH),
                            4.0,
                            3.0,
                        ));
                        ui.add_space(5.0);

                        if popup_menu_row(ui, "EXIT", DANGER_RED, false).clicked() {
                            self.should_exit.store(true, Ordering::Relaxed);
                            close_popup = true;
                        }
                    });
            },
        );

        // Render sub1 flush to the left of main popup (0px gap so mouse never drops out)
        if let Some(sub) = self.active_sub {
            let sub_w = 216.0;
            let disks_h = (status.mounts.len().max(1) as f32) * 22.0 + 18.0;
            let sub_h = match sub {
                SubMenu::Disks => disks_h,
                SubMenu::Config => 88.0,
                SubMenu::Autostart => 88.0,
            };
            let sx = (lx - sub_w).max(8.0);
            let sy = (ly + self.sub_y_offset - 6.0).max(8.0);

            ctx.show_viewport_immediate(
                sub_id,
                ViewportBuilder::default()
                    .with_title("rclone_tray_sub1")
                    .with_inner_size([sub_w, sub_h])
                    .with_position([sx, sy])
                    .with_decorations(false)
                    .with_always_on_top()
                    .with_taskbar(false)
                    .with_resizable(false),
                |ctx, _| {
                    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                        close_popup = true;
                    }
                    sub_focused = ctx.input(|i| i.focused);

                    egui::CentralPanel::default()
                        .frame(egui::Frame::new().fill(BG_DARK).inner_margin(8.0))
                        .show(ctx, |ui| {
                            draw_dashed_rect(
                                ui.painter(),
                                ui.max_rect().expand(4.0),
                                BORDER_DASH,
                            );

                            match sub {
                                SubMenu::Disks => {
                                    for (idx, m) in status.mounts.iter().enumerate() {
                                        let (mark, col) = match &m.state {
                                            MountState::Connected => ("[●]", OK_GREEN),
                                            MountState::Starting | MountState::Reconnecting => {
                                                ("[~]", ACCENT_YELLOW)
                                            }
                                            MountState::Stopped | MountState::Error(_) => {
                                                ("[ ]", TEXT_MUTED)
                                            }
                                        };
                                        let label = if m.active_count > 0 {
                                            format!(
                                                "{mark} {} {} ({})",
                                                m.mount_point,
                                                m.name,
                                                format_speed(m.speed_bps)
                                            )
                                        } else {
                                            format!("{mark} {} {}", m.mount_point, m.name)
                                        };
                                        if popup_menu_row(ui, &label, col, false).clicked() {
                                            self.manager.send(ManagerCmd::ToggleMount(idx));
                                        }
                                    }
                                }
                                SubMenu::Config => {
                                    if popup_menu_row(
                                        ui,
                                        "Open tray_config.json",
                                        ACCENT_YELLOW,
                                        false,
                                    )
                                    .clicked()
                                    {
                                        open_path(&tray_config_path().to_string_lossy());
                                        close_popup = true;
                                    }
                                    if popup_menu_row(ui, "Open rclone.conf", TEXT_MAIN, false)
                                        .clicked()
                                    {
                                        open_path(&self.cfg.config_path);
                                        close_popup = true;
                                    }
                                    if popup_menu_row(ui, "Restart rclone", TEXT_MUTED, false)
                                        .clicked()
                                    {
                                        let new_cfg = RcloneTrayConfig::load();
                                        self.apply_config(new_cfg);
                                        self.manager.send(ManagerCmd::RestartAll);
                                    }
                                }
                                SubMenu::Autostart => {
                                    let a_mark = if self.autostart { "[✓]" } else { "[ ]" };
                                    if popup_menu_row(
                                        ui,
                                        &format!("{a_mark} Windows Autostart"),
                                        TEXT_MAIN,
                                        false,
                                    )
                                    .clicked()
                                    {
                                        self.autostart = !self.autostart;
                                        let _ = set_autostart(self.autostart);
                                    }
                                    let m_mark = if self.cfg.auto_mount { "[✓]" } else { "[ ]" };
                                    if popup_menu_row(
                                        ui,
                                        &format!("{m_mark} Auto-mount"),
                                        TEXT_MAIN,
                                        false,
                                    )
                                    .clicked()
                                    {
                                        let mut c = self.cfg.clone();
                                        c.auto_mount = !c.auto_mount;
                                        self.apply_config(c);
                                    }
                                    let r_mark =
                                        if self.cfg.auto_reconnect { "[✓]" } else { "[ ]" };
                                    if popup_menu_row(
                                        ui,
                                        &format!("{r_mark} Auto-reconnect"),
                                        TEXT_MAIN,
                                        false,
                                    )
                                    .clicked()
                                    {
                                        let mut c = self.cfg.clone();
                                        c.auto_reconnect = !c.auto_reconnect;
                                        self.apply_config(c);
                                    }
                                }
                            }
                        });
                },
            );
        }

        if main_focused || sub_focused {
            self.popup_ever_focused = true;
        }

        // Close only after popup actually had focus and then lost it on BOTH viewports
        if self.popup_ever_focused
            && self.popup_opened_at.elapsed() > Duration::from_millis(250)
            && !main_focused
            && !sub_focused
        {
            close_popup = true;
        }

        if close_popup {
            self.popup_open.store(false, Ordering::Relaxed);
            self.active_sub = None;
            self.last_popup_pos = None;
        }
    }
}

fn popup_menu_row(
    ui: &mut egui::Ui,
    text: &str,
    color: Color32,
    active: bool,
) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 22.0), egui::Sense::click());
    if active || resp.hovered() {
        ui.painter().rect_filled(rect, 0.0, BG_HOVER);
    }
    ui.painter().text(
        Pos2::new(rect.left() + 5.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        text,
        egui::FontId::monospace(11.0),
        color,
    );
    resp
}

fn draw_dashed_rect(painter: &egui::Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(1.0_f32, color);
    let tl = rect.left_top();
    let tr = rect.right_top();
    let br = rect.right_bottom();
    let bl = rect.left_bottom();
    for seg in [[tl, tr], [tr, br], [br, bl], [bl, tl]] {
        painter.add(egui::Shape::dashed_line(&seg, stroke, 4.0, 3.0));
    }
}

fn draw_hazard_stripe(ui: &mut egui::Ui, width: f32, height: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let step = 10.0;
    let mut x = rect.left() - height;
    while x < rect.right() + height {
        let pts = vec![
            Pos2::new(x, rect.bottom()),
            Pos2::new(x + 5.0, rect.bottom()),
            Pos2::new(x + 5.0 + height, rect.top()),
            Pos2::new(x + height, rect.top()),
        ];
        painter.add(egui::Shape::convex_polygon(pts, ACCENT_YELLOW, Stroke::NONE));
        x += step;
    }
}

fn status_badge(status: &RcloneStatus) -> (Color32, &'static str) {
    if status.active_count > 0 {
        return (TRANSFER_CYAN, "TRANSFERRING");
    }
    match &status.state {
        MountState::Stopped => (DANGER_RED, "STOPPED"),
        MountState::Starting => (ACCENT_YELLOW, "STARTING..."),
        MountState::Connected => (OK_GREEN, "CONNECTED"),
        MountState::Reconnecting => (ACCENT_YELLOW, "RECONNECTING"),
        MountState::Error(_) => (DANGER_RED, "ERROR"),
    }
}

fn format_uptime(started: Option<Instant>) -> String {
    let secs = started.map(|s| s.elapsed().as_secs()).unwrap_or(0);
    format!("{:02}:{:02}:{:02}", secs / 3600, (secs % 3600) / 60, secs % 60)
}

pub fn format_speed(bps: f64) -> String {
    if bps <= 1.0 {
        "0.0 MB/s".to_string()
    } else if bps >= 1_048_576.0 {
        format!("{:.1} MB/s", bps / 1_048_576.0)
    } else {
        format!("{:.0} KB/s", bps / 1024.0)
    }
}

fn open_path(path: &str) {
    let _ = Command::new("cmd")
        .args(["/C", "start", "", path])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}
