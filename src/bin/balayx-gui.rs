use eframe::egui::{self, Color32, RichText};
use balayx::clean::{self, Action};
use balayx::report::{self, Findings, Item, Limits};
use balayx::{explain, scan};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const ACCENT: Color32 = Color32::from_rgb(99, 102, 241);
const RED: Color32 = Color32::from_rgb(239, 93, 93);
const GREEN: Color32 = Color32::from_rgb(34, 170, 110);
const YELLOW: Color32 = Color32::from_rgb(215, 150, 30);
const GREY: Color32 = Color32::from_rgb(130, 136, 150);
const ROW: f32 = 58.0;
const ICON: &[u8] = include_bytes!("../../assets/icon-256.png");

fn icon_data() -> egui::IconData {
    eframe::icon_data::from_png_bytes(ICON).expect("the built-in icon is a valid PNG")
}

/// (window, cards, hover, border, muted text)
fn palette(dark: bool) -> [Color32; 5] {
    let c = Color32::from_rgb;
    if dark {
        [c(17, 19, 27), c(27, 30, 41), c(36, 40, 55), c(45, 50, 68), c(148, 155, 175)]
    } else {
        [c(245, 246, 250), c(255, 255, 255), c(238, 240, 252), c(224, 227, 236), c(100, 106, 122)]
    }
}

fn apply_style(ctx: &egui::Context) {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let dark = theme == egui::Theme::Dark;
        let [bg, card, hover, border, _] = palette(dark);
        ctx.style_mut_of(theme, |style| {
            style.spacing.item_spacing = egui::vec2(10.0, 8.0);
            style.spacing.button_padding = egui::vec2(14.0, 7.0);
            style.spacing.interact_size.y = 30.0;
            style.spacing.icon_width = 18.0;
            let v = &mut style.visuals;
            v.panel_fill = bg;
            v.window_fill = card;
            v.window_corner_radius = 14.into();
            v.extreme_bg_color = card;
            v.selection.bg_fill = ACCENT;
            v.selection.stroke.color = Color32::WHITE;
            v.hyperlink_color = ACCENT;
            for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
                w.corner_radius = 8.into();
                w.bg_stroke = egui::Stroke::new(1.0, border);
            }
            v.widgets.inactive.weak_bg_fill = card;
            v.widgets.inactive.bg_fill = hover;
            v.widgets.hovered.weak_bg_fill = hover;
            v.widgets.noninteractive.bg_stroke.color = border;
        });
    }
}

/// Used and total bytes of the drive holding `path`.
fn disk_space(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `name` is a valid C string and `s` is a valid place to write to.
    if unsafe { libc::statvfs(name.as_ptr(), &mut s) } != 0 {
        return None;
    }
    let block = s.f_frsize as u64;
    let total = s.f_blocks as u64 * block;
    Some((total.saturating_sub(s.f_bfree as u64 * block), total))
}

fn card_frame(ui: &egui::Ui) -> egui::Frame {
    let [_, card, _, border, _] = palette(ui.visuals().dark_mode);
    egui::Frame::new()
        .fill(card)
        .stroke(egui::Stroke::new(1.0, border))
        .corner_radius(12)
        .inner_margin(14)
}

fn primary(text: &str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(text).color(Color32::WHITE).strong()).fill(ACCENT)
}

/// One line of text, cut with "…" if it does not fit.
fn line(ui: &egui::Ui, pos: egui::Pos2, width: f32, text: &str, size: f32, color: Color32) -> f32 {
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.to_string(),
        egui::FontId::proportional(size),
        color,
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(20.0));
    let galley = ui.painter().layout_job(job);
    let used = galley.size().x;
    ui.painter().galley(pos, galley, color);
    used
}

/// A small coloured label; returns its width.
fn badge(ui: &egui::Ui, pos: egui::Pos2, text: &str, color: Color32) -> f32 {
    let font = egui::FontId::proportional(10.5);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, color);
    let size = galley.size() + egui::vec2(12.0, 4.0);
    ui.painter()
        .rect_filled(egui::Rect::from_min_size(pos, size), 8, color.gamma_multiply(0.16));
    ui.painter().galley(pos + egui::vec2(6.0, 2.0), galley, color);
    size.x
}

/// Folder and file icons are drawn, so no icon font is needed.
fn icon(ui: &egui::Ui, at: egui::Pos2, is_dir: bool) {
    let p = ui.painter();
    let rect = |x, y, w, h| egui::Rect::from_min_size(at + egui::vec2(x, y), egui::vec2(w, h));
    if is_dir {
        p.rect_filled(rect(0.0, 2.0, 11.0, 6.0), 2, ACCENT);
        p.rect_filled(rect(0.0, 5.0, 24.0, 16.0), 3, ACCENT);
    } else {
        p.rect_filled(rect(3.0, 0.0, 18.0, 23.0), 3, GREY.gamma_multiply(0.55));
        for y in [7.0, 12.0, 17.0] {
            p.rect_filled(rect(7.0, y, 10.0, 1.5), 0, Color32::WHITE);
        }
    }
}

struct Row<'a> {
    path: &'a Path,
    name: String,
    size: u64,
    is_dir: bool,
    /// Clicking the row opens the folder.
    opens: bool,
    /// Text for the second line when there is no explanation.
    detail: String,
    badges: Vec<(&'static str, Color32)>,
    /// Share of the largest item, for the bar.
    share: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Folders,
    Caches,
    Big,
    Unused,
}

struct Done {
    tree: scan::Node,
    root: PathBuf,
    found: Findings,
    limits: Limits,
    errors: u64,
    seconds: f64,
}

struct Running {
    progress: Arc<scan::Progress>,
    result: Receiver<std::io::Result<Done>>,
    start: Instant,
}

/// What the user ticked: path -> (size, what will happen to it).
type Selection = BTreeMap<PathBuf, (u64, Action)>;

enum Confirm {
    Clean,
    EmptyTrash,
}

struct App {
    path: String,
    days: u64,
    big: u64,
    home: PathBuf,
    protected: Vec<PathBuf>,
    is_root: bool,
    running: Option<Running>,
    done: Option<Done>,
    tab: Tab,
    /// Folder names opened below the scanned root.
    open: Vec<std::ffi::OsString>,
    selected: Selection,
    confirm: Option<Confirm>,
    cleaning: Option<Receiver<String>>,
    message: String,
    dark: bool,
    logo: Option<egui::TextureHandle>,
}

fn human(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let (mut value, mut unit) = (bytes as f64, 0);
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

fn duration(seconds: f64) -> String {
    if seconds < 1.0 {
        format!("{:.0} ms", (seconds * 1000.0).max(1.0))
    } else {
        format!("{seconds:.2} s")
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Drops items that sit inside another ticked item, so nothing counts twice.
fn outermost(selected: &Selection) -> Vec<(PathBuf, u64, Action)> {
    selected
        .iter()
        .filter(|(path, _)| !path.ancestors().skip(1).any(|a| selected.contains_key(a)))
        .map(|(path, (size, action))| (path.clone(), *size, *action))
        .collect()
}

impl App {
    fn new() -> Self {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| "/".into());
        let home = home.canonicalize().unwrap_or(home);
        App {
            path: std::env::args().nth(1).unwrap_or_else(|| home.display().to_string()),
            days: 180,
            big: 500,
            protected: clean::standard_folders(&home),
            home,
            // Cleaning as root could remove other people's files.
            is_root: unsafe { libc::geteuid() } == 0,
            running: None,
            done: None,
            tab: Tab::Folders,
            open: Vec::new(),
            selected: Selection::new(),
            confirm: None,
            cleaning: None,
            message: String::new(),
            dark: true,
            logo: None,
        }
    }

    fn start_scan(&mut self, ctx: &egui::Context) {
        let typed = self.path.trim();
        let path = match typed.strip_prefix('~') {
            Some(rest) => self.home.join(rest.trim_start_matches('/')),
            None => PathBuf::from(typed),
        };
        let progress = Arc::new(scan::Progress::default());
        let (send, result) = channel();
        let limits = Limits {
            cutoff: now().saturating_sub(self.days * 86_400),
            big: self.big << 20,
            min_unused: 10 << 20,
        };
        let (shared, ctx) = (progress.clone(), ctx.clone());
        let start = Instant::now();
        std::thread::spawn(move || {
            let outcome = path.canonicalize().and_then(|root| {
                let scanned = scan::scan_with(&root, &shared)?;
                let seconds = start.elapsed().as_secs_f64();
                let found = report::find(&scanned.root, &root, &limits);
                Ok(Done { tree: scanned.root, root, found, limits, errors: scanned.errors, seconds })
            });
            let _ = send.send(outcome);
            ctx.request_repaint();
        });
        self.running = Some(Running { progress, result, start });
        self.done = None;
        self.selected.clear();
    }

    fn start_cleaning(&mut self, ctx: &egui::Context, trash: bool) {
        let (send, receive) = channel();
        let ctx = ctx.clone();
        let home = self.home.clone();
        let plan = if trash { Vec::new() } else { outermost(&self.selected) };
        std::thread::spawn(move || {
            let message = if trash {
                match clean::empty_trash() {
                    Ok(n) => format!("Trash emptied ({n} items)."),
                    Err(e) => format!("Could not empty the Trash: {e}"),
                }
            } else {
                let (mut ok, mut trashed, mut failed) = (0, 0, Vec::new());
                for (path, _, action) in plan {
                    match clean::perform(&path, &home, action) {
                        Ok(()) => {
                            ok += 1;
                            trashed += u32::from(action == Action::Trash);
                        }
                        Err(e) => failed.push(format!("{}: {e}", path.display())),
                    }
                }
                let mut text = format!("Cleaned {ok} items.");
                if trashed > 0 {
                    text += " Space from trashed items is freed when you empty the Trash.";
                }
                if let Some(first) = failed.first() {
                    text += &format!(" {} failed, first: {first}", failed.len());
                }
                text
            };
            let _ = send.send(message);
            ctx.request_repaint();
        });
        self.cleaning = Some(receive);
        self.selected.clear();
    }

    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(running) = &self.running {
            if let Ok(outcome) = running.result.try_recv() {
                match outcome {
                    Ok(done) => self.done = Some(done),
                    Err(e) => self.message = format!("Scan: {e}"),
                }
                self.running = None;
            }
        }
        if let Some(receive) = &self.cleaning {
            if let Ok(message) = receive.try_recv() {
                self.message = message;
                self.cleaning = None;
                self.start_scan(ctx); // show the new sizes
            }
        }
    }

    fn scan_path(&mut self, ctx: &egui::Context, path: Option<String>) {
        if let Some(path) = path {
            self.path = path;
        }
        self.open.clear();
        self.message.clear();
        self.start_scan(ctx);
    }

    fn sidebar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let muted = palette(ui.visuals().dark_mode)[4];
        ui.add_space(8.0);
        let logo = self.logo.get_or_insert_with(|| {
            let icon = icon_data();
            let size = [icon.width as usize, icon.height as usize];
            let image = egui::ColorImage::from_rgba_unmultiplied(size, &icon.rgba);
            // Mipmaps keep the shrunken logo smooth.
            let options = egui::TextureOptions {
                mipmap_mode: Some(egui::TextureFilter::Linear),
                ..egui::TextureOptions::LINEAR
            };
            ctx.load_texture("logo", image, options)
        });
        ui.horizontal(|ui| {
            ui.add(egui::Image::new((logo.id(), egui::vec2(46.0, 46.0))));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new("Balayx").size(23.0).strong().color(ACCENT));
                ui.label(RichText::new("Disk cleaner").color(muted));
            });
        });
        ui.add_space(18.0);

        let found = self.done.as_ref().map(|d| &d.found);
        let entries = [
            (Tab::Folders, "Folders", None),
            (Tab::Caches, "Safe caches", found.map(|f| f.caches.len())),
            (Tab::Big, "Big files", found.map(|f| f.big_files.len())),
            (Tab::Unused, "Unused", found.map(|f| f.unused.len())),
        ];
        for (tab, text, count) in entries {
            let label = match count {
                Some(n) => format!("{text}  ({n})"),
                None => text.to_string(),
            };
            let on = self.tab == tab;
            let color = if on { Color32::WHITE } else { ui.visuals().text_color() };
            let button = egui::Button::new(RichText::new(label).size(14.0).color(color))
                .fill(if on { ACCENT } else { Color32::TRANSPARENT })
                .stroke(egui::Stroke::NONE)
                .right_text("")
                .min_size(egui::vec2(ui.available_width(), 36.0));
            if ui.add(button).clicked() {
                self.tab = tab;
            }
        }

        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.add_space(8.0);
            let text = if self.dark { "Light mode" } else { "Dark mode" };
            if ui.button(text).clicked() {
                self.dark = !self.dark;
                ctx.set_theme(if self.dark { egui::Theme::Dark } else { egui::Theme::Light });
            }
            ui.add_space(10.0);
            ui.add(egui::DragValue::new(&mut self.big).range(1..=1_000_000).suffix(" MiB"));
            ui.label(RichText::new("Big file from").color(muted));
            ui.add(egui::DragValue::new(&mut self.days).range(1..=3650).suffix(" days"));
            ui.label(RichText::new("Unused after").color(muted));
        });
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let idle = self.running.is_none() && self.cleaning.is_none();
        ui.horizontal(|ui| {
            let buttons = 300.0;
            let edit = ui.add(
                egui::TextEdit::singleline(&mut self.path)
                    .desired_width((ui.available_width() - buttons).max(160.0))
                    .margin(egui::vec2(12.0, 7.0))
                    .hint_text("Folder to scan"),
            );
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if idle {
                if ui.add(primary("Scan")).clicked() || enter {
                    self.scan_path(&ctx, None);
                }
                if ui.button("Home").clicked() {
                    let home = self.home.display().to_string();
                    self.scan_path(&ctx, Some(home));
                }
                if ui.button("Whole disk").clicked() {
                    self.scan_path(&ctx, Some("/".into()));
                }
            } else if let Some(running) = &self.running {
                if ui.button("Stop").clicked() {
                    running.progress.cancel.store(true, Ordering::Relaxed);
                }
            }
        });
    }

    fn live(&self, ui: &mut egui::Ui, running: &Running) {
        let p = &running.progress;
        let muted = palette(ui.visuals().dark_mode)[4];
        card_frame(ui).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(28.0).color(ACCENT));
                ui.label(
                    RichText::new(format!(
                        "Scanning…  {}   {} files   {:.1} s",
                        human(p.bytes.load(Ordering::Relaxed)),
                        p.files.load(Ordering::Relaxed),
                        running.start.elapsed().as_secs_f64()
                    ))
                    .size(20.0)
                    .strong(),
                );
            });
            if let Ok(current) = p.current.lock() {
                ui.add(egui::Label::new(RichText::new(current.as_str()).color(muted)).truncate());
            }
        });
        let mut finished = p.done.lock().map(|d| d.clone()).unwrap_or_default();
        finished.sort_by(|a, b| b.1.cmp(&a.1));
        let max = finished.first().map_or(1, |f| f.1.max(1));
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for (name, size) in finished.iter().take(200) {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::ProgressBar::new(*size as f32 / max as f32)
                            .desired_width(220.0)
                            .desired_height(8.0)
                            .fill(ACCENT),
                    );
                    ui.label(RichText::new(human(*size)).strong());
                    ui.label(format!("{name}/"));
                });
            }
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
    }

    fn summary(&self, ui: &mut egui::Ui, done: &Done) {
        let muted = palette(ui.visuals().dark_mode)[4];
        let caches: u64 = done.found.caches.iter().map(|i| i.size).sum();
        let cards = [
            ("Scanned", human(done.tree.size), format!("{} files", done.tree.files), ACCENT),
            ("Safe to clean", human(caches), "in caches".to_string(), GREEN),
            (
                "Finished in",
                duration(done.seconds),
                if done.errors > 0 {
                    format!("{} could not be read", done.errors)
                } else {
                    "everything was read".to_string()
                },
                YELLOW,
            ),
        ];
        ui.columns(cards.len(), |columns| {
            for (ui, (title, value, detail, color)) in columns.iter_mut().zip(cards) {
                card_frame(ui).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(RichText::new(title).color(muted));
                    ui.label(RichText::new(value).size(22.0).strong().color(color));
                    ui.add(egui::Label::new(RichText::new(detail).color(muted)).truncate());
                });
            }
        });
        if let Some((used, total)) = disk_space(&done.root) {
            let share = used as f32 / total.max(1) as f32;
            ui.add(
                egui::ProgressBar::new(share)
                    .desired_height(8.0)
                    .fill(if share > 0.9 { RED } else { ACCENT }),
            );
            ui.label(
                RichText::new(format!(
                    "Drive: {} used of {}, {} free",
                    human(used),
                    human(total),
                    human(total - used)
                ))
                .color(muted),
            );
        }
    }

    /// Draws one file or folder. Returns true if a folder was clicked to open it.
    fn row(&mut self, ui: &mut egui::Ui, row: Row) -> bool {
        let [_, card, hover, border, muted] = palette(ui.visuals().dark_mode);
        let sense = if row.opens { egui::Sense::click() } else { egui::Sense::hover() };
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), sense);
        let inner = rect.shrink2(egui::vec2(0.0, 2.0));
        let hovered = ui.rect_contains_pointer(inner);
        ui.painter().rect(
            inner,
            10,
            if hovered { hover } else { card },
            egui::Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );

        let tick = egui::Rect::from_center_size(
            egui::pos2(inner.left() + 24.0, inner.center().y),
            egui::vec2(24.0, 24.0),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(tick), |ui| {
            // A clear outline, so the box stands out on the card.
            let widgets = &mut ui.visuals_mut().widgets;
            widgets.inactive.bg_stroke = egui::Stroke::new(1.5, GREY);
            widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, GREY);
            self.tick(ui, row.path, row.size)
        });
        icon(ui, egui::pos2(inner.left() + 48.0, inner.center().y - 11.0), row.is_dir);

        let left = inner.left() + 84.0;
        let right = inner.right() - 14.0;
        let width = right - left - 160.0;
        let text = ui.visuals().strong_text_color();
        let badges: f32 = row.badges.len() as f32 * 66.0;
        let mut x = left
            + line(ui, egui::pos2(left, inner.top() + 8.0), width - badges, &row.name, 14.5, text)
            + 8.0;
        for (label, color) in &row.badges {
            x += badge(ui, egui::pos2(x, inner.top() + 8.0), label, *color) + 6.0;
        }

        let info = explain::explain(&row.path.to_string_lossy());
        let (note, color) = match info {
            Some(i) => {
                let color = match i.kind {
                    explain::Kind::System => ACCENT,
                    explain::Kind::Cleanable => GREEN,
                    explain::Kind::Data => muted,
                };
                let note = if row.detail.is_empty() {
                    i.note.to_string()
                } else {
                    format!("{}  ·  {}", i.note, row.detail)
                };
                (note, color)
            }
            None => (row.detail.clone(), muted),
        };
        line(ui, egui::pos2(left, inner.top() + 30.0), width, &note, 12.0, color);
        if ui.rect_contains_pointer(egui::Rect::from_min_max(
            egui::pos2(left, inner.top()),
            egui::pos2(left + width, inner.bottom()),
        )) && !note.is_empty()
        {
            response.clone().on_hover_text(&note);
        }

        // Size and share bar on the right.
        ui.painter().text(
            egui::pos2(right, inner.top() + 17.0),
            egui::Align2::RIGHT_CENTER,
            human(row.size),
            egui::FontId::proportional(14.5),
            text,
        );
        let track = egui::Rect::from_min_size(
            egui::pos2(right - 130.0, inner.top() + 36.0),
            egui::vec2(130.0, 5.0),
        );
        ui.painter().rect_filled(track, 3, border);
        let mut fill = track;
        fill.set_width((track.width() * row.share).max(3.0));
        ui.painter().rect_filled(fill, 3, ACCENT);

        row.opens && response.clicked()
    }

    fn tick(&mut self, ui: &mut egui::Ui, path: &Path, size: u64) {
        let action = if self.is_root {
            None
        } else {
            clean::action_for(path, &self.home, &self.protected)
        };
        let mut on = self.selected.contains_key(path);
        let response = ui.add_enabled(action.is_some(), egui::Checkbox::without_text(&mut on));
        if response.changed() {
            match action {
                Some(action) if on => drop(self.selected.insert(path.to_path_buf(), (size, action))),
                _ => drop(self.selected.remove(path)),
            }
        }
        response.on_disabled_hover_text("Protected: Balayx will not delete this");
    }

    fn folders(&mut self, ui: &mut egui::Ui, done: &Done) {
        // Follow the opened names down the tree.
        let mut node = &done.tree;
        let mut path = done.root.clone();
        let mut depth = 0;
        for name in &self.open {
            let Some(child) = node.children.iter().find(|c| &c.name == name) else { break };
            node = child;
            path.push(name);
            depth += 1;
        }
        self.open.truncate(depth);

        ui.horizontal(|ui| {
            if ui.add_enabled(depth > 0, egui::Button::new("< Back")).clicked() {
                self.open.pop();
            }
            ui.label(RichText::new(path.display().to_string()).strong().size(15.0));
            ui.label(human(node.size));
        });
        let max = node.children.first().map_or(1, |c| c.size.max(1));
        let rows = node.children.len();
        egui::ScrollArea::vertical()
            .id_salt(&path)
            .auto_shrink(false)
            .show_rows(ui, ROW, rows, |ui, range| {
                for child in &node.children[range] {
                    let child_path = path.join(&child.name);
                    let mut badges = Vec::new();
                    if report::is_safe_cache(&child_path) {
                        badges.push(("CACHE", GREEN));
                    }
                    if !child.is_dir && child.size >= done.limits.big {
                        badges.push(("BIG", RED));
                    }
                    if report::is_unused(child, &child_path, &done.limits) {
                        badges.push(("UNUSED", YELLOW));
                    }
                    let detail = match (child.is_dir, child.files) {
                        (false, _) => String::new(),
                        (true, 1) => "1 file".to_string(),
                        (true, n) => format!("{n} files"),
                    };
                    let row = Row {
                        path: &child_path,
                        name: child.name.to_string_lossy().into_owned(),
                        size: child.size,
                        is_dir: child.is_dir,
                        opens: child.is_dir,
                        detail,
                        badges,
                        share: child.size as f32 / max as f32,
                    };
                    if self.row(ui, row) {
                        self.open.push(child.name.clone());
                    }
                }
            });
    }

    fn list(&mut self, ui: &mut egui::Ui, items: &[Item], color: Color32, hint: &str) {
        ui.horizontal(|ui| {
            ui.colored_label(color, hint);
            if !self.is_root && !items.is_empty() && ui.button("Select all").clicked() {
                for i in items {
                    if let Some(a) = clean::action_for(&i.path, &self.home, &self.protected) {
                        self.selected.insert(i.path.clone(), (i.size, a));
                    }
                }
            }
        });
        if items.is_empty() {
            ui.label("Nothing found here.");
        }
        let max = items.first().map_or(1, |i| i.size.max(1));
        let time = now();
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, ROW, items.len(), |ui, range| {
            for i in &items[range] {
                let days = time.saturating_sub(i.last_used) / 86_400;
                let row = Row {
                    path: &i.path,
                    name: i.path.display().to_string(),
                    size: i.size,
                    is_dir: i.is_dir,
                    // Lists do not open folders.
                    opens: false,
                    detail: format!("used {days} days ago"),
                    badges: Vec::new(),
                    share: i.size as f32 / max as f32,
                };
                self.row(ui, row);
            }
        });
    }

    fn bottom_bar(&mut self, ui: &mut egui::Ui) {
        if !self.message.is_empty() {
            ui.label(&self.message);
        }
        ui.horizontal(|ui| {
            if self.is_root {
                ui.colored_label(YELLOW, "Running as administrator: cleaning is off.");
                return;
            }
            if self.cleaning.is_some() {
                ui.spinner();
                ui.label("Cleaning…");
                return;
            }
            let plan = outermost(&self.selected);
            let total: u64 = plan.iter().map(|p| p.1).sum();
            ui.label(format!("{} selected", plan.len()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let text = format!("Clean selected ({})", human(total));
                if ui
                    .add_enabled(!plan.is_empty() && self.running.is_none(), primary(&text))
                    .clicked()
                {
                    self.confirm = Some(Confirm::Clean);
                }
                if ui.add_enabled(self.running.is_none(), egui::Button::new("Empty Trash…")).clicked() {
                    self.confirm = Some(Confirm::EmptyTrash);
                }
            });
        });
    }

    fn confirm_box(&mut self, ctx: &egui::Context) {
        let Some(confirm) = &self.confirm else { return };
        let empty = matches!(confirm, Confirm::EmptyTrash);
        let (mut yes, mut no) = (false, false);
        let modal = egui::Modal::new(egui::Id::unique("confirm")).show(ctx, |ui| {
            ui.set_width(520.0);
            if empty {
                ui.heading("Empty the Trash?");
                ui.label("This permanently deletes everything in the Trash, including things you put there earlier.");
            } else {
                ui.heading("Clean these items?");
                let plan = outermost(&self.selected);
                egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                    for (path, size, action) in &plan {
                        let (color, verb) = match action {
                            Action::DeleteCache => (RED, "DELETE cache"),
                            Action::Trash => (YELLOW, "Move to Trash"),
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.colored_label(color, verb);
                            ui.label(format!("{}  {}", human(*size), path.display()));
                        });
                    }
                });
                if plan.iter().any(|p| p.2 == Action::DeleteCache) {
                    ui.label("Close your apps first. Deleted caches cannot be restored.");
                } else {
                    ui.label("You can restore these from the Trash.");
                }
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                no = ui.button("Cancel").clicked();
                yes = ui.button(if empty { "Empty Trash" } else { "Clean" }).clicked();
            });
        });
        if yes {
            self.confirm = None;
            self.start_cleaning(ctx, empty);
        } else if no || modal.should_close() {
            self.confirm = None;
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        let [bg, card, ..] = palette(ui.visuals().dark_mode);
        let pad = |fill| egui::Frame::new().fill(fill).inner_margin(14);
        egui::Panel::left("side")
            .exact_size(190.0)
            .resizable(false)
            .frame(pad(card))
            .show(ui, |ui| self.sidebar(ui));
        egui::Panel::top("top").frame(pad(bg)).show(ui, |ui| self.top_bar(ui));
        egui::Panel::bottom("bottom").frame(pad(card)).show(ui, |ui| self.bottom_bar(ui));
        egui::CentralPanel::default().frame(pad(bg)).show(ui, |ui| {
            if let Some(running) = &self.running {
                self.live(ui, running);
            } else if let Some(done) = self.done.take() {
                self.summary(ui, &done);
                ui.add_space(4.0);
                match self.tab {
                    Tab::Folders => self.folders(ui, &done),
                    Tab::Caches => self.list(ui, &done.found.caches, GREEN, "Apps rebuild these."),
                    Tab::Big => self.list(ui, &done.found.big_files, RED, "Check before removing."),
                    Tab::Unused => {
                        self.list(ui, &done.found.unused, YELLOW, "Old does not mean useless. Check first.")
                    }
                }
                self.done = Some(done);
            } else {
                ui.centered_and_justified(|ui| {
                    ui.label(RichText::new("Press Home or Whole disk to start.").size(18.0))
                });
            }
        });
        self.confirm_box(&ctx);
    }
}

fn main() -> eframe::Result {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()) * 2;
    // If this fails, rayon's default pool is used.
    let _ = rayon::ThreadPoolBuilder::new().num_threads(threads).build_global();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([820.0, 520.0])
            .with_app_id("balayx")
            .with_icon(icon_data()),
        ..Default::default()
    };
    eframe::run_native(
        "Balayx",
        options,
        Box::new(|cc| {
            apply_style(&cc.egui_ctx);
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            Ok(Box::new(App::new()))
        }),
    )
}
