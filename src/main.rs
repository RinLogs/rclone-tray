#![windows_subsystem = "windows"]

mod config;
mod gui;
mod manager;

use config::RcloneTrayConfig;
use eframe::egui;
use gui::TrayApp;
use manager::RcloneManager;
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

pub fn make_tray_icon(rgba_dot: [u8; 4]) -> Icon {
    let size = 32u32;
    let mut buf = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let idx = ((y * size + x) * 4) as usize;
            let border = x < 2 || x >= size - 2 || y < 2 || y >= size - 2;
            let is_dot = x >= 20 && x <= 27 && y >= 20 && y <= 27;
            let is_r = (x >= 8 && x <= 10 && y >= 7 && y <= 24)
                || (x >= 10 && x <= 19 && (y >= 7 && y <= 9 || y >= 14 && y <= 16))
                || (x >= 18 && x <= 20 && y >= 9 && y <= 14)
                || (x >= 14 && x <= 17 && y >= 17 && y <= 24 && (x as i32 - y as i32).abs() <= 2);

            let col = if is_dot {
                rgba_dot
            } else if border {
                [255, 204, 0, 255]
            } else if is_r {
                [243, 244, 246, 255]
            } else {
                [14, 14, 14, 255]
            };
            buf[idx..idx + 4].copy_from_slice(&col);
        }
    }
    Icon::from_rgba(buf, size, size).expect("valid tray icon")
}

fn main() -> eframe::Result<()> {
    // Single-instance guard: exit immediately if another instance is already running
    let Ok(_instance_lock) = TcpListener::bind("127.0.0.1:55799") else {
        return Ok(());
    };

    let cfg = RcloneTrayConfig::load();
    let manager = RcloneManager::spawn(cfg.clone());

    let popup_open = Arc::new(AtomicBool::new(false));
    let popup_anchor: Arc<Mutex<Option<(f32, f32)>>> = Arc::new(Mutex::new(None));
    let should_exit = Arc::new(AtomicBool::new(false));
    let egui_ctx_ref: Arc<Mutex<Option<egui::Context>>> = Arc::new(Mutex::new(None));

    let tray_icon = TrayIconBuilder::new()
        .with_tooltip("Rclone Tray")
        .with_icon(make_tray_icon([255, 204, 0, 255]))
        .build()
        .expect("Failed to create tray icon");

    let popup_open_ev = Arc::clone(&popup_open);
    let popup_anchor_ev = Arc::clone(&popup_anchor);
    let ctx_ev = Arc::clone(&egui_ctx_ref);

    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::Click {
            position,
            button: MouseButton::Left | MouseButton::Right,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            *popup_anchor_ev.lock().unwrap() = Some((position.x as f32, position.y as f32));
            let cur = popup_open_ev.load(Ordering::Relaxed);
            popup_open_ev.store(!cur, Ordering::Relaxed);
            if let Some(ctx) = ctx_ev.lock().unwrap().as_ref() {
                ctx.request_repaint();
            }
        }
    }));

    // Hidden host viewport (no taskbar icon, off-screen, 1x1)
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("rclone_tray_host")
            .with_inner_size([1.0, 1.0])
            .with_position([-10000.0, -10000.0])
            .with_decorations(false)
            .with_taskbar(false)
            .with_visible(false),
        ..Default::default()
    };

    let ctx_init = Arc::clone(&egui_ctx_ref);
    eframe::run_native(
        "RcloneTrayCustom",
        options,
        Box::new(move |cc| {
            let mut visuals = egui::Visuals::dark();
            visuals.panel_fill = egui::Color32::from_rgb(10, 10, 10);
            cc.egui_ctx.set_visuals(visuals);
            *ctx_init.lock().unwrap() = Some(cc.egui_ctx.clone());
            Ok(Box::new(TrayApp::new(
                cfg,
                manager,
                tray_icon,
                popup_open,
                popup_anchor,
                should_exit,
            )))
        }),
    )
}
