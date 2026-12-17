# JSON Configuration Reference (`tray_config.json`)

The configuration file is located at:

```text
%APPDATA%\rclone\tray_config.json
```

You can open it directly from the tray menu: **`< CONFIG`** → **`Open tray_config.json`**. Saving the file automatically reloads and applies the updated configuration within 1–2 seconds.

## Global Settings

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `rclone_path` | `string` | auto-detected | Path to `rclone.exe`. Falls back to `PATH` and `WinGet\Packages\Rclone.Rclone*` if not found. |
| `config_path` | `string` | `%APPDATA%\rclone\rclone.conf` | Path to your `rclone.conf` file. |
| `auto_mount` | `boolean` | `true` | Automatically mount enabled drives when `rclone-tray` starts. |
| `auto_reconnect` | `boolean` | `true` | Automatically restart `rclone` on process exit or drive loss after sleep. |
| `reconnect_delay_sec` | `number` | `5` | Delay in seconds before attempting reconnection (minimum `2`). |
| `mounts` | `array` | `[ ... ]` | List of drive mount configurations (see below). |

## Mount Entry Settings (`mounts[]`)

| Key | Type | Default | Description |
| --- | --- | --- | --- |
| `name` | `string` | `"AgyDrive"` | Display name in the `< DRIVES` submenu and log filename suffix (`mount_<name>.log`). |
| `enabled` | `boolean` | `true` | Whether this drive is included in `auto_mount` and global `START`. |
| `remote` | `string` | `"gdrive:AgyDrive"` | Remote name from `rclone.conf` and optional subpath (e.g., `"gdrive:"` for root). |
| `mount_point` | `string` | `"G:"` | Available Windows drive letter (`"G:"`, `"H:"`, `"Z:"`, etc.). |
| `volname` | `string` | `"Remote Drive"` | Volume label shown in Windows File Explorer. |
| `vfs_cache_mode` | `string` | `"full"` | VFS cache mode (`"off"`, `"minimal"`, `"writes"`, or `"full"`). `"full"` is recommended for compatibility. |
| `vfs_cache_max_size` | `string` | `"2G"` | Maximum local VFS cache size (e.g., `"512M"`, `"2G"`, `"10G"`). |
| `vfs_cache_max_age` | `string` | `"72h"` | Maximum age of cached objects (e.g., `"1h"`, `"24h"`, `"72h"`). |
| `drive_chunk_size` | `string` | `"128M"` | Upload chunk size for Google Drive (must be a multiple of `256K`). Larger values improve throughput over high-latency connections/VPNs. |
| `buffer_size` | `string` | `"64M"` | Read buffer size per open file. |
| `extra_args` | `string` | `"--links --dir-cache-time 30s --poll-interval 15s"` | Additional space-separated flags passed to `rclone mount`. |
| `rc_port` | `number` | `5572` | Local RC API port for live telemetry. Must be unique per mount; `0` auto-assigns a port. |

## Multi-Drive Example

```json
{
  "rclone_path": "rclone.exe",
  "config_path": "",
  "auto_mount": true,
  "auto_reconnect": true,
  "reconnect_delay_sec": 5,
  "mounts": [
    {
      "name": "Media",
      "enabled": true,
      "remote": "gdrive:Media",
      "mount_point": "G:",
      "volname": "Google Drive",
      "vfs_cache_mode": "full",
      "vfs_cache_max_size": "2G",
      "vfs_cache_max_age": "72h",
      "drive_chunk_size": "128M",
      "buffer_size": "64M",
      "extra_args": "--links --dir-cache-time 30s --poll-interval 15s",
      "rc_port": 5572
    },
    {
      "name": "Archive",
      "enabled": true,
      "remote": "gdrive:Archive",
      "mount_point": "H:",
      "volname": "Archive",
      "vfs_cache_mode": "writes",
      "vfs_cache_max_size": "1G",
      "vfs_cache_max_age": "24h",
      "drive_chunk_size": "128M",
      "buffer_size": "64M",
      "extra_args": "--links --dir-cache-time 30s --poll-interval 15s",
      "rc_port": 5573
    }
  ]
}
```
