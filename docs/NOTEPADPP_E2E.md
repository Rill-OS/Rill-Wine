# End-to-End Validation: Official Notepad++ `v8.9.9.1`

## Official Installer Verification

- Source: `https://github.com/notepad-plus-plus/notepad-plus-plus/releases/download/v8.9.9.1/npp.8.9.9.1.Installer.x64.exe` (`6.8M`)
- Checksum file: `npp.8.9.9.1.checksums.sha256`
- Result: **`npp.8.9.9.1.Installer.x64.exe: OK`** (official SHA-256 matched)

## End-to-End Results

| Step | Observed Result |
| --- | --- |
| Prefix init (`rill-wine-11.23-stripped`) | `13,209 ms` |
| Silent install (`npp.8.9.9.1.Installer.x64.exe /S`) | **`INSTALL_RC=0`**, **`6,164 ms`**, `notepad++.exe` = `8,594,928` bytes |
| Import into `Rill-Bridge` | `Imported 'notepadpp' (x86_64)` |
| AppFS grant | `rill-bridge appfs grant notepadpp documents --rw` |
| Launch via `Rill-Bridge` sandbox (`bwrap` + `systemd-run --user --scope`) | **`Launched`**, Hyprland mapped `Z:\home\aloo\Documents\rill-npp-e2e.txt - Notepad++ [Administrator]` (`pid=368661`, `visible=1`, `acceptsInput=1`) |
| Native XDG `AppData/Roaming` persistence | Created `contextMenu.xml`, `langs.xml`, `shortcuts.xml`, `stylers.xml`, `plugins/`, `themes/`, and on clean stop wrote `session.xml` + `backup/` directly in `/home/aloo/.local/share/rill-apps/notepadpp/Roaming/Notepad++/` |
| Safe uninstall (`remove notepadpp --purge-data`) | Removed all 5 managed dirs (`runtimes/wine/notepadpp`, `apps/notepadpp`, `.cache/rill-apps/notepadpp`, `.local/share/rill-apps/notepadpp`, `.config/rill-apps/notepadpp`). **`~/Documents/rill-npp-e2e.txt` remained 100% intact.** |
| Native setup UI (`rill-wine-setup --events-file`) | Caught and fixed GTK `Unknown option --events-file` bug (`app.run_with_args(&["rill-wine-setup"])`). Live Wayland window `org.rillos.WineSetup` (`xwayland: 0`) mapped and displayed real install events. |

## Screenshots Captured

- [`screenshots/notepadpp-running.png`](screenshots/notepadpp-running.png) (`248 KiB`) — Running Notepad++ `v8.9.9.1` opened via `Rill-Bridge` sandbox.
- [`screenshots/rill-wine-setup-real.png`](screenshots/rill-wine-setup-real.png) (`284 KiB`) — Live native Wayland `rill-wine-setup` (`org.rillos.WineSetup`) window displaying real Notepad++ setup events.

## Honest Remaining Notes

- Interactive manual testing of every nested menu/context-menu click, tooltip hover, preference toggle, and separate light vs dark theme screenshots was not automated in this headless pass.
- Old stale session entries from earlier smoke tests (`rill-wine-x64-smoke`, etc.) remained listed in `rill-bridge sessions` as `Running` until daemon reconciliation runs.
