//! Independent GTK4/libadwaita native setup UI helper for Rill-Wine.
//!
//! Consumes real `rill_runtime_store::SetupEvent` JSON lines from `--events-file <path>`
//! or `stdin`. Never simulates progress or reports fictional installation success.
//!
//! Zero coupling to Rill-Shell; honors system light/dark themes, high-DPI scaling,
//! keyboard navigation (`Escape` cancels), and accessibility labels automatically.

use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use gtk4::gdk::Key;
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use adw::prelude::*;
use rill_runtime_store::SetupEvent;

#[derive(Debug, Clone)]
struct UiUpdate {
    headline: String,
    detail: String,
    fraction: Option<f64>,
    is_error: bool,
    done: bool,
}

fn event_to_update(ev: &SetupEvent) -> UiUpdate {
    match ev {
        SetupEvent::BaseInitStarted { base_key } => UiUpdate {
            headline: "Preparing Windows runtime".to_owned(),
            detail: format!("Initializing base environment: {base_key}"),
            fraction: Some(0.15),
            is_error: false,
            done: false,
        },
        SetupEvent::BaseInitCompleted {
            base_key,
            duration_ms,
        } => UiUpdate {
            headline: "Base environment ready".to_owned(),
            detail: format!("{base_key} initialized in {duration_ms} ms"),
            fraction: Some(0.65),
            is_error: false,
            done: false,
        },
        SetupEvent::DependencyVerified {
            kind,
            version,
            sha256,
        } => UiUpdate {
            headline: format!("Verified {kind} {version}"),
            detail: format!("SHA-256: {}", &sha256[..sha256.len().min(16)]),
            fraction: None,
            is_error: false,
            done: false,
        },
        SetupEvent::DependencyFailed {
            kind,
            version,
            reason,
        } => UiUpdate {
            headline: format!("Dependency failed: {kind} {version}"),
            detail: reason.clone(),
            fraction: None,
            is_error: true,
            done: true,
        },
        SetupEvent::CloneStarted {
            base_key,
            target,
            strategy,
        } => UiUpdate {
            headline: "Creating isolated application environment".to_owned(),
            detail: format!("{base_key} -> {target} ({strategy:?})"),
            fraction: Some(0.75),
            is_error: false,
            done: false,
        },
        SetupEvent::CloneProgress {
            target: _,
            files_done,
            bytes_done,
        } => UiUpdate {
            headline: "Configuring application files".to_owned(),
            detail: format!(
                "{files_done} files processed ({:.1} MiB)",
                *bytes_done as f64 / (1024.0 * 1024.0)
            ),
            fraction: None,
            is_error: false,
            done: false,
        },
        SetupEvent::CloneCompleted {
            target,
            strategy,
            files_cloned,
            duration_ms,
            ..
        } => UiUpdate {
            headline: "Application environment ready".to_owned(),
            detail: format!("{target}: {files_cloned} files via {strategy:?} in {duration_ms} ms"),
            fraction: Some(1.0),
            is_error: false,
            done: true,
        },
        SetupEvent::CleanupCompleted {
            removed_bases,
            removed_staging,
        } => UiUpdate {
            headline: "Cleanup completed".to_owned(),
            detail: format!("Removed {removed_bases} base(s), {removed_staging} staging dir(s)"),
            fraction: Some(1.0),
            is_error: false,
            done: true,
        },
    }
}

fn parse_events_file_arg() -> Option<PathBuf> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--events-file" {
            return args.next().map(PathBuf::from);
        }
    }
    None
}

fn build_ui(app: &adw::Application) {
    let app_name = std::env::var("RILL_SETUP_APP_NAME").unwrap_or_else(|_| "Windows Application".to_owned());
    let events_file = parse_events_file_arg();
    let cancelled = Arc::new(AtomicBool::new(false));

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(format!("Setting up {app_name}"))
        .default_width(520)
        .default_height(280)
        .resizable(true)
        .build();

    let header = adw::HeaderBar::new();
    let content = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(12)
        .margin_top(20)
        .margin_bottom(20)
        .margin_start(24)
        .margin_end(24)
        .build();

    let headline = gtk4::Label::builder()
        .label("Waiting for runtime events...")
        .xalign(0.0)
        .css_classes(["title-2"])
        .build();
    let detail = gtk4::Label::builder()
        .label("No setup activity reported yet. Connect a real SetupEvent JSON stream.")
        .xalign(0.0)
        .wrap(true)
        .css_classes(["dim-label"])
        .build();
    let progress = gtk4::ProgressBar::builder()
        .show_text(true)
        .fraction(0.0)
        .build();

    let banner = adw::Banner::builder()
        .title("Setup encountered an error. Review details below.")
        .revealed(false)
        .build();

    let button_row = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(8)
        .halign(gtk4::Align::End)
        .margin_top(8)
        .build();

    let cancel_btn = gtk4::Button::builder()
        .label("Cancel")
        .tooltip_text("Cancel setup (Escape)")
        .build();
    let close_btn = gtk4::Button::builder()
        .label("Close")
        .sensitive(false)
        .css_classes(["suggested-action"])
        .build();

    button_row.append(&cancel_btn);
    button_row.append(&close_btn);

    content.append(&headline);
    content.append(&detail);
    content.append(&progress);
    content.append(&button_row);

    let root_box = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    root_box.append(&header);
    root_box.append(&banner);
    root_box.append(&content);
    window.set_content(Some(&root_box));

    // Keyboard navigation: Escape cancels setup.
    let key_ctrl = gtk4::EventControllerKey::new();
    let win_for_key = window.clone();
    let cancel_for_key = cancelled.clone();
    key_ctrl.connect_key_pressed(move |_, key, _, _| {
        if key == Key::Escape {
            cancel_for_key.store(true, Ordering::Relaxed);
            win_for_key.close();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(key_ctrl);

    let win_for_cancel = window.clone();
    let cancel_for_btn = cancelled.clone();
    cancel_btn.connect_clicked(move |_| {
        cancel_for_btn.store(true, Ordering::Relaxed);
        win_for_cancel.close();
    });
    let win_for_close = window.clone();
    close_btn.connect_clicked(move |_| {
        win_for_close.close();
    });

    // Background reader thread consumes real SetupEvent JSON lines only.
    let (tx, rx) = std::sync::mpsc::channel::<UiUpdate>();
    let cancel_for_reader = cancelled.clone();
    thread::spawn(move || {
        let reader: Box<dyn BufRead + Send> = match events_file {
            Some(ref path) => match File::open(path) {
                Ok(f) => Box::new(BufReader::new(f)),
                Err(e) => {
                    let _ = tx.send(UiUpdate {
                        headline: "Cannot open events file".to_owned(),
                        detail: format!("{}: {e}", path.display()),
                        fraction: None,
                        is_error: true,
                        done: true,
                    });
                    return;
                }
            },
            None => Box::new(BufReader::new(io::stdin())),
        };
        for line in reader.lines() {
            if cancel_for_reader.load(Ordering::Relaxed) {
                break;
            }
            let Ok(text) = line else { break };
            let trimmed = text.trim();
            if trimmed.is_empty() {
                continue;
            }
            match serde_json::from_str::<SetupEvent>(trimmed) {
                Ok(ev) => {
                    let _ = tx.send(event_to_update(&ev));
                }
                Err(e) => {
                    let _ = tx.send(UiUpdate {
                        headline: "Invalid setup event received".to_owned(),
                        detail: format!("{e}"),
                        fraction: None,
                        is_error: true,
                        done: false,
                    });
                }
            }
        }
    });

    let headline_c = headline.clone();
    let detail_c = detail.clone();
    let progress_c = progress.clone();
    let banner_c = banner.clone();
    let cancel_c = cancel_btn.clone();
    let close_c = close_btn.clone();
    glib::timeout_add_local(std::time::Duration::from_millis(50), move || {
        while let Ok(u) = rx.try_recv() {
            headline_c.set_label(&u.headline);
            detail_c.set_label(&u.detail);
            if let Some(f) = u.fraction {
                progress_c.set_fraction(f.clamp(0.0, 1.0));
            } else {
                progress_c.pulse();
            }
            if u.is_error {
                banner_c.set_revealed(true);
            }
            if u.done {
                cancel_c.set_sensitive(false);
                close_c.set_sensitive(true);
            }
        }
        glib::ControlFlow::Continue
    });

    window.present();
}

fn main() -> glib::ExitCode {
    if std::env::args().any(|a| a == "--check") {
        println!("rill-wine-setup OK (GTK4/libadwaita event-driven helper)");
        return glib::ExitCode::SUCCESS;
    }
    let app = adw::Application::builder()
        .application_id("org.rillos.WineSetup")
        .build();
    app.connect_activate(build_ui);
    // Pass only program name to GTK so our custom --events-file flag is not rejected.
    app.run_with_args(&["rill-wine-setup"])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_real_setup_events_accurately() {
        let ev = SetupEvent::CloneCompleted {
            target: "/tmp/app".to_owned(),
            strategy: rill_runtime_store::CloneStrategy::KernelOverlay,
            files_cloned: 120,
            reflinked_files: 0,
            copied_files: 120,
            duration_ms: 42,
        };
        let u = event_to_update(&ev);
        assert_eq!(u.fraction, Some(1.0));
        assert!(!u.is_error);
        assert!(u.done);

        let err = SetupEvent::DependencyFailed {
            kind: "dxvk".to_owned(),
            version: "v3.2.1".to_owned(),
            reason: "sha256 mismatch".to_owned(),
        };
        let ue = event_to_update(&err);
        assert!(ue.is_error);
        assert!(ue.done);
    }
}
