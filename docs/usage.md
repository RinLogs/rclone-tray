# Usage

## Tray Icon Indicators

The colored square on the tray icon shows the current state:

- **Green** — drives are mounted and idle.
- **Blue** — files are currently being transferred.
- **Yellow** — starting up or reconnecting.
- **Red** — stopped or an error occurred.

Hover over the tray icon to see the current status and speed in a tooltip.

## Tray Menu

Left-click or right-click the tray icon to open the menu:

- **START / STOP** — start or stop all enabled mounts.
- **SPEED / TRANSFER** — live transfer speed and active transfer status.
- **`< DRIVES`** — list of configured drives. Click any drive to mount or unmount it individually.
- **`< CONFIG`**:
  - *Open `tray_config.json`* — opens the JSON configuration file (see [Configuration Reference](config.md)).
  - *Open `rclone.conf`* — opens the `rclone` remotes configuration file.
  - *Restart `rclone`* — forces a restart of all active mounts.
- **`< AUTOSTART`**:
  - *Windows Autostart* — start `rclone-tray` automatically on Windows login.
  - *Auto-mount* — automatically mount enabled drives when `rclone-tray` starts.
  - *Auto-reconnect* — automatically reconnect if `rclone` exits or a drive is lost after sleep.
- **EXIT** — cleanly unmounts all drives and exits.
