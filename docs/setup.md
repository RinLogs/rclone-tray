# Setup & First Run

## 1. Prerequisites

To mount cloud storage as Windows drive letters, install **rclone** and the **WinFsp** driver.

The fastest way via PowerShell:

```powershell
winget install Rclone.Rclone WinFsp.WinFsp
```

## 2. Configure a Remote

If you haven't configured a cloud account in `rclone` yet, run:

```powershell
rclone config
```

Follow the prompts to add a remote (e.g., `gdrive` for Google Drive) and complete authorization in your browser.

## 3. Launch Rclone Tray

1. Run `rclone-tray.exe`.
2. Look for the **R** icon in the Windows system tray (near the clock).
3. On first launch, the application creates its configuration file at:
   ```text
   %APPDATA%\rclone\tray_config.json
   ```
4. To enable Windows startup:
   - Click the tray icon → hover over **`< AUTOSTART`** → click **`Windows Autostart`**.
