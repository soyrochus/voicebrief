use anyhow::{Result, ensure};
use gtk::{
    Align, FileChooserAction,
    Orientation::{Horizontal, Vertical},
    glib,
    prelude::*,
};
use std::{
    cell::RefCell,
    path::PathBuf,
    rc::Rc,
    sync::mpsc::{self, TryRecvError},
    thread,
    time::Duration,
};
use voicebrief_rs::{Config, Level, Options, run_voicebrief};

const APP_ID: &str = "org.soyrochus.VoiceBriefRust";
const LEVELS: [Level; 5] = [
    Level::Critical,
    Level::Error,
    Level::Warning,
    Level::Info,
    Level::Debug,
];

pub fn launch() -> Result<()> {
    gtk::init().map_err(|_| {
        anyhow::anyhow!(
            "Cannot open the GTK display. Launch --gui from a graphical desktop session."
        )
    })?;
    let app = gtk::Application::builder().application_id(APP_ID).build();
    app.connect_activate(|app| {
        if let Some(window) = app.active_window() {
            window.present();
            return;
        }
        let (window, _) = build_window(app);
        window.present();
    });
    let status = app.run_with_args(&["voicebrief-rs"]);
    ensure!(
        status == glib::ExitCode::SUCCESS,
        "Desktop application failed to start"
    );
    Ok(())
}

fn heading(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.);
    label.add_css_class("heading");
    label
}

#[derive(Clone)]
struct Picker {
    entry: gtk::Entry,
    path: Rc<RefCell<Option<PathBuf>>>,
}
impl Picker {
    fn choose(&self, path: Option<PathBuf>) {
        let text = path
            .as_deref()
            .map(|p| p.to_string_lossy())
            .unwrap_or_default();
        self.entry.set_text(&text);
        self.entry.set_tooltip_text(Some(&text));
        self.entry.set_position(-1);
        *self.path.borrow_mut() = path;
    }
    fn new(container: &gtk::Box, window: &gtk::ApplicationWindow, folder: bool) -> Self {
        let row = gtk::Box::new(Horizontal, 8);
        let which = if folder {
            "Choose transcript directory"
        } else {
            "Select audio or video"
        };
        let hint = if folder {
            "Save beside the audio (optional)"
        } else {
            "Select an audio or video file"
        };
        let entry = gtk::Entry::builder()
            .placeholder_text(hint)
            .editable(false)
            .hexpand(true)
            .build();
        let button = gtk::Button::with_label(if folder { "Choose…" } else { "Browse…" });
        button.set_width_request(104);
        button.set_tooltip_text(Some(which));
        let picker = Self {
            entry: entry.clone(),
            path: Rc::default(),
        };
        if folder {
            entry.set_icon_from_icon_name(
                gtk::EntryIconPosition::Secondary,
                Some("edit-clear-symbolic"),
            );
            entry.set_secondary_icon_tooltip_text(Some("Use the default destination"));
            let path = picker.path.clone();
            entry.connect_icon_release(move |entry, _| {
                *path.borrow_mut() = None;
                entry.set_text("");
                entry.set_tooltip_text(None);
            });
        }
        let target = picker.clone();
        let weak = window.downgrade();
        button.connect_clicked(move |_| {
            let Some(parent) = weak.upgrade() else { return };
            let action = if folder {
                FileChooserAction::SelectFolder
            } else {
                FileChooserAction::Open
            };
            let dialog = gtk::FileChooserNative::new(
                Some(which),
                Some(&parent),
                action,
                Some("Choose"),
                Some("Cancel"),
            );
            dialog.set_modal(true);
            if !folder {
                let media = gtk::FileFilter::new();
                media.set_name(Some("Audio and video"));
                media.add_mime_type("audio/*");
                media.add_mime_type("video/*");
                dialog.add_filter(&media);
                let any = gtk::FileFilter::new();
                any.set_name(Some("All files"));
                any.add_pattern("*");
                dialog.add_filter(&any);
            }
            let target = target.clone();
            glib::MainContext::default().spawn_local(async move {
                if dialog.run_future().await == gtk::ResponseType::Accept
                    && let Some(path) = dialog.file().and_then(|file| file.path())
                {
                    target.choose(Some(path));
                }
                dialog.destroy();
            });
        });
        row.append(&entry);
        row.append(&button);
        container.append(&row);
        picker
    }
}

fn option(row: &gtk::Box, label: &str, widget: &impl IsA<gtk::Widget>) {
    let group = gtk::Box::new(Vertical, 6);
    let title = gtk::Label::new(Some(label));
    title.set_mnemonic_widget(Some(widget));
    title.set_xalign(0.);
    group.append(&title);
    widget.set_halign(Align::Start);
    widget.set_valign(Align::Center);
    widget.set_hexpand(false);
    group.append(widget);
    row.append(&group);
}

fn text_area(container: &gtk::Box, editable: bool) -> gtk::TextView {
    let text = gtk::TextView::builder()
        .editable(editable)
        .accepts_tab(false)
        .cursor_visible(editable)
        .wrap_mode(gtk::WrapMode::WordChar)
        .monospace(!editable)
        .left_margin(12)
        .right_margin(12)
        .top_margin(10)
        .bottom_margin(10)
        .build();
    let scroll = gtk::ScrolledWindow::builder()
        .has_frame(true)
        .child(&text)
        .hexpand(true)
        .vexpand(!editable)
        .min_content_height(if editable { 94 } else { 120 })
        .build();
    container.append(&scroll);
    text
}

struct Form {
    fields: gtk::Box,
    source: Picker,
    destination: Picker,
    force: gtk::Switch,
    auto: gtk::Switch,
    level: gtk::DropDown,
    instructions: gtk::TextView,
    start: gtk::Button,
    log: gtk::TextView,
    spinner: gtk::Spinner,
    status: gtk::Label,
}

enum Event {
    Line(String),
    Done(Result<(), String>),
}

impl Form {
    fn append(&self, line: &str) {
        let buffer = self.log.buffer();
        let mut end = buffer.end_iter();
        buffer.insert(&mut end, &format!("{line}\n"));
        self.log.scroll_to_iter(&mut end, 0., false, 0., 0.);
    }
    fn busy(&self, active: bool) {
        self.start.set_sensitive(!active);
        self.fields.set_sensitive(!active);
        self.spinner.set_spinning(active);
        self.spinner.set_visible(active);
    }
    fn finish(&self, result: Result<(), String>) {
        self.busy(false);
        match result {
            Ok(()) => self.status.set_text("Complete"),
            Err(e) => {
                self.append(&format!("Error — {e}"));
                self.status.set_text("Processing failed");
            }
        }
    }
    fn process(self: &Rc<Self>, configure: impl FnOnce() -> Result<Config> + Send + 'static) {
        let Some(path) = self.source.path.borrow().clone() else {
            self.finish(Err("Choose an audio or video file to get started.".into()));
            return;
        };
        let mut opts = Options::new(path);
        opts.destination = self.destination.path.borrow().clone();
        opts.force_video = self.force.is_active();
        opts.auto_detect_video = self.auto.is_active();
        opts.generate_optimized = true;
        let buf = self.instructions.buffer();
        opts.custom_instructions = Some(buf.text(&buf.start_iter(), &buf.end_iter(), false).into());
        let level = LEVELS[self.level.selected() as usize];
        self.busy(true);
        self.status.set_text("Processing…");
        self.append(&format!("Processing {}", opts.source.display()));
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let progress = |severity: Level, line: &str| {
                if severity >= level {
                    let _ = sender.send(Event::Line(format!("{}  {line}", severity.label())));
                }
            };
            let result = configure()
                .and_then(|cfg| run_voicebrief(&opts, &cfg, &progress))
                .map(|job| {
                    if level > Level::Info
                        && let Some(saved) = job.optimized_transcript
                    {
                        let _ = sender.send(Event::Line(format!(
                            "Saved to {}",
                            saved.text_path.display()
                        )));
                    }
                })
                .map_err(|e| format!("{e:#}"));
            let _ = sender.send(Event::Done(result));
        });
        let form = self.clone();
        glib::timeout_add_local(Duration::from_millis(60), move || {
            loop {
                match receiver.try_recv() {
                    Ok(Event::Line(text)) => form.append(&text),
                    Ok(Event::Done(outcome)) => {
                        form.finish(outcome);
                        break;
                    }
                    Err(TryRecvError::Disconnected) => {
                        form.finish(Err("Worker stopped unexpectedly.".into()));
                        break;
                    }
                    Err(TryRecvError::Empty) => return glib::ControlFlow::Continue,
                }
            }
            glib::ControlFlow::Break
        });
    }
}

fn build_window(app: &gtk::Application) -> (gtk::ApplicationWindow, Rc<Form>) {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("VoiceBrief Rust")
        .default_width(760)
        .default_height(620)
        .build();
    let root = gtk::Box::new(Vertical, 12);
    root.set_margin_top(20);
    root.set_margin_bottom(20);
    root.set_margin_start(24);
    root.set_margin_end(24);
    window.set_child(Some(&root));
    let fields = gtk::Box::new(Vertical, 10);
    root.append(&fields);
    fields.append(&heading("Recording and destination"));
    let source = Picker::new(&fields, &window, false);
    let destination = Picker::new(&fields, &window, true);
    let options = gtk::Box::new(Horizontal, 32);
    options.set_margin_top(4);
    options.set_margin_bottom(4);
    let force = gtk::Switch::new();
    let auto = gtk::Switch::new();
    auto.set_active(true);
    let level = gtk::DropDown::from_strings(&LEVELS.map(Level::label));
    level.set_selected(3);
    option(&options, "Force video extraction", &force);
    option(&options, "Auto-detect video by extension", &auto);
    option(&options, "Log level", &level);
    fields.append(&options);
    fields.append(&heading("Custom LLM instructions"));
    let instructions = text_area(&fields, true);
    let start = gtk::Button::with_label("Start Processing");
    start.set_height_request(40);
    start.add_css_class("suggested-action");
    root.append(&start);
    let logbar = gtk::Box::new(Horizontal, 8);
    let title = heading("Activity log");
    title.set_hexpand(true);
    logbar.append(&title);
    let spinner = gtk::Spinner::new();
    spinner.set_visible(false);
    logbar.append(&spinner);
    let status = gtk::Label::new(Some("Ready"));
    status.add_css_class("dim-label");
    logbar.append(&status);
    root.append(&logbar);
    let log = text_area(&root, false);
    let form = Rc::new(Form {
        fields,
        source,
        destination,
        force,
        auto,
        level,
        instructions,
        start,
        log,
        spinner,
        status,
    });
    let weak = Rc::downgrade(&form);
    form.start.connect_clicked(move |_| {
        if let Some(form) = weak.upgrade() {
            form.process(Config::load)
        }
    });
    let active = form.clone();
    window.connect_close_request(move |_| {
        if active.start.is_sensitive() {
            glib::Propagation::Proceed
        } else {
            active.append("Please wait for processing to finish before closing.");
            glib::Propagation::Stop
        }
    });
    (window, form)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, process::Command, time::Instant};
    use tiny_http::{Response, Server};

    fn wait_for(condition: impl Fn() -> bool) {
        let start = Instant::now();
        while !condition() {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "Timed out waiting for GTK"
            );
            glib::MainContext::default().iteration(false);
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    #[ignore = "requires GTK with a graphical session or Xvfb"]
    fn layout_error_then_success() {
        gtk::init().unwrap();
        let app = gtk::Application::builder()
            .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
            .application_id("org.soyrochus.VoiceBriefRust.Test")
            .build();
        app.register(None::<&gtk::gio::Cancellable>).unwrap();
        let (window, form) = build_window(&app);
        window.present();
        wait_for(|| form.log.height() > 0);
        let width = form.source.entry.width();
        let height = form.log.height();
        assert!(width > 400 && width == form.destination.entry.width());
        assert!(!form.force.is_active() && form.auto.is_active());
        assert!(window.child_focus(gtk::DirectionType::TabForward));
        window.set_default_size(940, 760);
        wait_for(|| form.log.height() > height && form.source.entry.width() > width);
        assert!(form.auto.width() < 90 && form.force.width() < 90);
        form.start.emit_clicked();
        assert_eq!(form.status.text(), "Processing failed");
        let dir = tempfile::tempdir().unwrap();
        let src = dir
            .path()
            .join(format!("{}é.wav", "a long path ".repeat(12)));
        let dest = dir.path().join("notes");
        let server = Server::http("127.0.0.1:0").unwrap();
        let settings = Config {
            api_key: "offline".into(),
            model: "gpt-6-luna".into(),
            log_level: Level::Info,
            base_url: format!("http://{}/v1", server.server_addr()),
        };
        form.source.choose(Some(src.clone()));
        form.destination.choose(Some(dest.clone()));
        let config = settings.clone();
        form.process(move || Ok(config));
        assert!(!form.start.is_sensitive());
        wait_for(|| form.start.is_sensitive());
        assert_eq!(form.status.text(), "Processing failed");
        assert!(!dest.exists() && server.try_recv().unwrap().is_none());
        assert!(
            Command::new("ffmpeg")
                .args([
                    "-nostdin",
                    "-loglevel",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=duration=0.1"
                ])
                .arg(src)
                .status()
                .unwrap()
                .success()
        );
        let stub = thread::spawn(move || {
            for (endpoint, body) in [
                ("/v1/audio/transcriptions", r#"{"text":"raw"}"#),
                (
                    "/v1/chat/completions",
                    r#"{"choices":[{"finish_reason":"stop","message":{"content":"optimized"}}]}"#,
                ),
            ] {
                let mut req = server
                    .recv_timeout(Duration::from_secs(10))
                    .unwrap()
                    .unwrap();
                assert_eq!(req.url(), endpoint);
                let mut data = Vec::new();
                req.as_reader().read_to_end(&mut data).unwrap();
                if endpoint.ends_with("completions") {
                    assert!(String::from_utf8_lossy(&data).contains("Use headings"));
                }
                req.respond(Response::from_string(body)).unwrap();
            }
        });
        form.instructions.buffer().set_text("Use headings");
        form.process(move || Ok(settings));
        wait_for(|| form.start.is_sensitive());
        stub.join().unwrap();
        assert_eq!(form.status.text(), "Complete");
        let mut results: Vec<_> = fs::read_dir(dest)
            .unwrap()
            .map(|file| fs::read_to_string(file.unwrap().path()).unwrap())
            .collect();
        results.sort();
        assert_eq!(results, ["optimized", "raw"]);
        window.close();
    }
}
