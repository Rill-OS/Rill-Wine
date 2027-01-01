//! Independent GTK4/libadwaita native setup dialog for Rill-Wine.
//!
//! Compact, non-resizable dialog driven strictly by real `rill_runtime_store::SetupEvent`
//! JSON lines from `--events-file <path>` or `stdin`. Never simulates progress.

use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use adw::prelude::*;
use gtk4::gdk::Key;
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use rill_runtime_store::SetupEvent;

#[derive(Debug, Clone)]
struct UiUpdate {
    headline: String,
    summary: String,
    log_line: String,
    fraction: Option<f64>,
    is_error: bool,
    done: bool,
}

fn event_to_update(ev: &SetupEvent) -> UiUpdate {
    match ev {
        SetupEvent::BaseInitStarted { base_key } => UiUpdate {
            headline: "Preparing Windows environment…".to_owned(),
            summary: "Initializing runtime components.".to_owned(),
            log_line: format!("[init] base_init_started: {base_key}"),
            fraction: None,
            is_error: false,
            done: false,
        },
        SetupEvent::BaseInitCompleted {
            base_key,
            duration_ms,
        } => UiUpdate {
            headline: "Runtime ready".to_owned(),
            summary: format!("Prepared in {duration_ms} ms."),
            log_line: format!("[init] base_init_completed: {base_key} ({duration_ms} ms)"),
            fraction: Some(0.4),
            is_error: false,
            done: false,
        },
        SetupEvent::DependencyVerified {
            kind,
            version,
            sha256,
        } => UiUpdate {
            headline: format!("Verified {kind}"),
            summary: format!("Version {version}"),
            log_line: format!(
                "[deps] verified {kind} {version} sha256={}",
                &sha256[..sha256.len().min(16)]
            ),
            fraction: None,
            is_error: false,
            done: false,
        },
        SetupEvent::DependencyFailed {
            kind,
            version,
            reason,
        } => UiUpdate {
            headline: "Installation failed".to_owned(),
            summary: format!("{kind} {version} failed."),
            log_line: format!("[error] {kind} {version}: {reason}"),
            fraction: None,
            is_error: true,
            done: true,
        },
        SetupEvent::CloneStarted {
            base_key,
            target,
            strategy,
        } => UiUpdate {
            headline: format!("Installing {target}…"),
            summary: "Running installer inside sandbox.".to_owned(),
            log_line: format!("[install] start: target={target} base={base_key} strategy={strategy:?}"),
            fraction: None,
            is_error: false,
            done: false,
        },
        SetupEvent::CloneProgress {
            target: _,
            files_done,
            bytes_done,
        } => UiUpdate {
            headline: "Installing files…".to_owned(),
            summary: format!(
                "{files_done} files ({:.1} MiB)",
                *bytes_done as f64 / (1024.0 * 1024.0)
            ),
            log_line: format!("[progress] files={files_done} bytes={bytes_done}"),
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
            headline: "Ready to launch".to_owned(),
            summary: format!("{target} installed ({duration_ms} ms)."),
            log_line: format!(
                "[done] target={target} files={files_cloned} strategy={strategy:?} duration_ms={duration_ms}"
            ),
            fraction: Some(1.0),
            is_error: false,
            done: true,
        },
        SetupEvent::CleanupCompleted {
            removed_bases,
            removed_staging,
        } => UiUpdate {
            headline: "Cleanup complete".to_owned(),
            summary: format!("Removed {removed_bases} base(s), {removed_staging} temp dir(s)."),
            log_line: format!("[cleanup] bases={removed_bases} staging={removed_staging}"),
            fraction: Some(1.0),
            is_error: false,
            done: true,
        },
    }
}

fn parse_flag_path(flag: &str) -> Option<PathBuf> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == flag {
            return args.next().map(PathBuf::from);
        }
    }
    None
}

fn write_signal_file(path: &Option<PathBuf>, content: &str) {
    if let Some(p) = path {
        let _ = std::fs::write(p, content);
    }
}

fn build_ui(app: &adw::Application) {
    let app_name =
        std::env::var("RILL_SETUP_APP_NAME").unwrap_or_else(|_| "Windows Application".to_owned());
    let events_file = parse_flag_path("--events-file");
    let cancel_file = parse_flag_path("--cancel-file");
    let retry_file = parse_flag_path("--retry-file");
    let cancelled = Arc::new(AtomicBool::new(false));

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(format!("Installing {app_name}"))
        .default_width(440)
        .default_height(210)
        .resizable(false)
        .build();

    let header = adw::HeaderBar::builder()
        .show_end_title_buttons(true)
        .build();

    let content = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Vertical)
        .spacing(10)
        .margin_top(16)
        .margin_bottom(16)
        .margin_start(20)
        .margin_end(20)
        .build();

    let headline = gtk4::Label::builder()
        .label("Preparing setup…")
        .xalign(0.0)
        .css_classes(["title-3"])
        .build();
    let summary = gtk4::Label::builder()
        .label("Waiting for backend events.")
        .xalign(0.0)
        .ellipsize(gtk4::pango::EllipsizeMode::End)
        .css_classes(["dim-label"])
        .build();
    let progress = gtk4::ProgressBar::builder().fraction(0.0).build();

    let banner = adw::Banner::builder()
        .title("Setup error — expand Technical Details.")
        .revealed(false)
        .build();

    let log_buf = gtk4::TextBuffer::new(None);
    let log_view = gtk4::TextView::builder()
        .buffer(&log_buf)
        .editable(false)
        .monospace(true)
        .wrap_mode(gtk4::WrapMode::WordChar)
        .build();
    let log_scroll = gtk4::ScrolledWindow::builder()
        .child(&log_view)
        .min_content_height(96)
        .max_content_height(140)
        .build();
    let expander = gtk4::Expander::builder()
        .label("Technical Details")
        .child(&log_scroll)
        .expanded(false)
        .build();

    let button_row = gtk4::Box::builder()
        .orientation(gtk4::Orientation::Horizontal)
        .spacing(8)
        .halign(gtk4::Align::End)
        .margin_top(4)
        .build();

    let cancel_btn = gtk4::Button::builder()
        .label("Cancel")
        .tooltip_text("Cancel installation (Escape)")
        .build();
    let retry_btn = gtk4::Button::builder()
        .label("Retry")
        .tooltip_text("Retry failed installation")
        .visible(false)
        .build();
    let close_btn = gtk4::Button::builder()
        .label("Close")
        .sensitive(false)
        .css_classes(["suggested-action"])
        .build();
    button_row.append(&retry_btn);
    button_row.append(&cancel_btn);
    button_row.append(&close_btn);

    content.append(&headline);
    content.append(&summary);
    content.append(&progress);
    content.append(&expander);
    content.append(&button_row);

    let root_box = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    root_box.append(&header);
    root_box.append(&banner);
    root_box.append(&content);
    window.set_content(Some(&root_box));

    let key_ctrl = gtk4::EventControllerKey::new();
    let win_k = window.clone();
    let cancel_k = cancelled.clone();
    let cancel_file_k = cancel_file.clone();
    key_ctrl.connect_key_pressed(move |_, key, _, _| {
        if key == Key::Escape {
            cancel_k.store(true, Ordering::Relaxed);
            write_signal_file(&cancel_file_k, "cancelled\n");
            win_k.close();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    window.add_controller(key_ctrl);

    let win_c = window.clone();
    let cancel_b = cancelled.clone();
    let cancel_file_b = cancel_file.clone();
    cancel_btn.connect_clicked(move |_| {
        cancel_b.store(true, Ordering::Relaxed);
        write_signal_file(&cancel_file_b, "cancelled\n");
        win_c.close();
    });
    let retry_file_b = retry_file.clone();
    let retry_btn_b = retry_btn.clone();
    let banner_r = banner.clone();
    let headline_r = headline.clone();
    let summary_r = summary.clone();
    let progress_r = progress.clone();
    let cancel_btn_r = cancel_btn.clone();
    let close_btn_r = close_btn.clone();
    retry_btn.connect_clicked(move |_| {
        write_signal_file(&retry_file_b, "retry\n");
        retry_btn_b.set_visible(false);
        banner_r.set_revealed(false);
        headline_r.set_label("Retrying installation…");
        summary_r.set_label("Waiting for backend events.");
        progress_r.set_fraction(0.0);
        cancel_btn_r.set_sensitive(true);
        close_btn_r.set_sensitive(false);
    });
    let win_cl = window.clone();
    close_btn.connect_clicked(move |_| win_cl.close());

    let (tx, rx) = std::sync::mpsc::channel::<UiUpdate>();
    let cancel_r = cancelled.clone();
    thread::spawn(move || {
        let mut reader: Box<dyn BufRead + Send> = match events_file {
            Some(ref path) => {
                // Wait briefly for backend to create the events file.
                let mut f_opt = None;
                for _ in 0..50 {
                    if let Ok(f) = File::open(path) {
                        f_opt = Some(f);
                        break;
                    }
                    thread::sleep(std::time::Duration::from_millis(50));
                }
                match f_opt {
                    Some(f) => Box::new(BufReader::new(f)),
                    None => {
                        let _ = tx.send(UiUpdate {
                            headline: "Cannot read setup events".to_owned(),
                            summary: "Event stream file was not created.".to_owned(),
                            log_line: format!("[error] missing events file: {}", path.display()),
                            fraction: None,
                            is_error: true,
                            done: true,
                        });
                        return;
                    }
                }
            }
            None => Box::new(BufReader::new(io::stdin())),
        };
        let mut line = String::new();
        loop {
            if cancel_r.load(Ordering::Relaxed) {
                break;
            }
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) => {
                    // Tail briefly for appended events from active installer.
                    thread::sleep(std::time::Duration::from_millis(120));
                    continue;
                }
                Ok(_) => {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    match serde_json::from_str::<SetupEvent>(trimmed) {
                        Ok(ev) => {
                            let upd = event_to_update(&ev);
                            let finished = upd.done && !upd.is_error;
                            let _ = tx.send(upd);
                            if finished {
                                break;
                            }
                        }
                        Err(e) => {
                            let _ = tx.send(UiUpdate {
                                headline: "Malformed event".to_owned(),
                                summary: "See Technical Details.".to_owned(),
                                log_line: format!("[warn] invalid JSON event: {e}"),
                                fraction: None,
                                is_error: true,
                                done: false,
                            });
                        }
                    }
                }
                Err(_) => break,
            }
        }
    });

    let headline_c = headline.clone();
    let summary_c = summary.clone();
    let progress_c = progress.clone();
    let banner_c = banner.clone();
    let cancel_btn_c = cancel_btn.clone();
    let retry_btn_c = retry_btn.clone();
    let has_retry = retry_file.is_some();
    let close_btn_c = close_btn.clone();
    glib::timeout_add_local(std::time::Duration::from_millis(80), move || {
        while let Ok(u) = rx.try_recv() {
            headline_c.set_label(&u.headline);
            summary_c.set_label(&u.summary);
            if let Some(f) = u.fraction {
                progress_c.set_fraction(f.clamp(0.0, 1.0));
            } else {
                progress_c.pulse();
            }
            let mut end = log_buf.end_iter();
            log_buf.insert(&mut end, &format!("{}\n", u.log_line));
            if u.is_error {
                banner_c.set_revealed(true);
            }
            if u.done {
                cancel_btn_c.set_sensitive(false);
                close_btn_c.set_sensitive(true);
                if u.is_error && has_retry {
                    retry_btn_c.set_visible(true);
                }
            }
        }
        glib::ControlFlow::Continue
    });

    window.present();
}

fn main() -> glib::ExitCode {
    if std::env::args().any(|a| a == "--check") {
        println!("rill-wine-setup OK (GTK4/libadwaita compact event-driven dialog)");
        return glib::ExitCode::SUCCESS;
    }
    let app = adw::Application::builder()
        .application_id("org.rillos.WineSetup")
        .build();
    app.connect_activate(build_ui);
    app.run_with_args(&["rill-wine-setup"])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_real_setup_events_accurately() {
        let ev = SetupEvent::CloneCompleted {
            target: "Notepad++".to_owned(),
            strategy: rill_runtime_store::CloneStrategy::KernelOverlay,
            files_cloned: 1,
            reflinked_files: 0,
            copied_files: 1,
            duration_ms: 4200,
        };
        let u = event_to_update(&ev);
        assert_eq!(u.fraction, Some(1.0));
        assert!(!u.is_error);
        assert!(u.done);
    }
}
