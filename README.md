# Rclone Tray

[![Language](https://img.shields.io/badge/Language-Rust-orange)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Platform-Windows-0078D6)](https://github.com/RinLogs/rclone-tray/releases)
[![UI](https://img.shields.io/badge/UI-eframe%20%2F%20egui-65B741)](https://github.com/emilk/egui)
[![License](https://img.shields.io/badge/License-MIT-eab308)](LICENSE)

A lightweight Windows system tray client for mounting and monitoring `rclone` cloud drives as native drive letters (`G:`, `H:`, etc.). Built with Rust (`eframe` + `tray-icon`) with no WebView2 or heavy runtime dependencies.

<p align="center">
  <img src="assets/preview.png" width="320" alt="Rclone Tray Preview">
</p>

## Features

- **System tray only:** compact frameless popup menu without a persistent taskbar window.
- **Live telemetry:** displays connection state, uptime, real-time transfer speed, and active transfer count via `rclone rc`.
- **Multi-mount support:** manage multiple cloud drives simultaneously and toggle each drive individually from the tray.
- **Autostart & auto-reconnect:** optional Windows startup integration and automatic recovery if `rclone` exits or a drive disconnects after sleep.
- **Hot-reloadable JSON config:** edit `tray_config.json` in any text editor and changes are applied automatically.

## Quick Start

1. Install **rclone** and **WinFsp** (see [Setup](docs/setup.md)).
2. Configure your cloud remote using `rclone config`.
3. Run `rclone-tray.exe` — the icon will appear in the system tray and mount your configured drives automatically.

## Documentation

- [Setup & First Run](docs/setup.md)
- [Usage](docs/usage.md)
- [JSON Configuration Reference](docs/config.md)
