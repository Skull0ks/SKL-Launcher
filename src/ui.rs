use crate::config::{initial_lang, open_path, total_ram_mb, Config, Paths, APP_NAME, IS_WIN, SHARED_DIRS};
use crate::i18n::{self, Lang};
use crate::minecraft::{
    fetch_fabric, fetch_forge, fetch_manifest, fetch_optifine, installed_mc_versions,
    launch_game, version_installed, LaunchParams, Loader,
};
use crate::net::{OptiFineEntry, Reporter, UiEvent, VersionEntry};
use crate::UserEvent;
use egui::{
    Align, Color32, FontData, FontDefinitions, FontFamily, Frame, Layout, Margin, Pos2, Rect,
    RichText, Rounding, ScrollArea, Sense, Stroke, TextEdit, Vec2,
};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};
use winit::event_loop::EventLoopProxy;

const BG: Color32 = Color32::from_rgb(16, 16, 22);
const CARD: Color32 = Color32::from_rgb(26, 26, 36);
const FIELD: Color32 = Color32::from_rgb(38, 38, 51);
const FG: Color32 = Color32::from_rgb(236, 236, 243);
const MUTED: Color32 = Color32::from_rgb(138, 138, 156);
const ACC: Color32 = Color32::from_rgb(74, 222, 128);
const ACC2: Color32 = Color32::from_rgb(34, 197, 94);
const DARK_FG: Color32 = Color32::from_rgb(11, 26, 16);
const LOG_BG: Color32 = Color32::from_rgb(14, 14, 20);
const BUSY_BG: Color32 = Color32::from_rgb(58, 58, 74);

pub const LOGO_BYTES: &[u8] = include_bytes!("../skl-launcher.png");

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let r = (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8;
    let g = (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8;
    let bl = (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8;
    Color32::from_rgb(r, g, bl)
}

struct Particle {
    x: f32,
    y: f32,
    size: f32,
    speed: f32,
    dx: f32,
    color: Color32,
}

struct Rng(u64);

impl Rng {
    fn new() -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(123456789);
        Self(seed | 1)
    }

    fn next_f32(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 40) as f32) / ((1u64 << 24) as f32)
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }
}

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let proportional_candidates: &[(&str, &str)] = if cfg!(target_os = "windows") {
        &[
            ("sys_ui", "C:\\Windows\\Fonts\\segoeui.ttf"),
            ("sys_sym", "C:\\Windows\\Fonts\\seguisym.ttf"),
            ("sys_emj", "C:\\Windows\\Fonts\\seguiemj.ttf"),
        ]
    } else {
        &[
            ("sys_ui", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
            ("sys_ui_alt", "/usr/share/fonts/TTF/DejaVuSans.ttf"),
            ("sys_lib", "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf"),
            ("sys_noto", "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf"),
        ]
    };

    let mut idx = 0;
    for (name, path) in proportional_candidates {
        if let Ok(bytes) = fs::read(path) {
            fonts
                .font_data
                .insert((*name).to_string(), FontData::from_owned(bytes));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(idx, (*name).to_string());
            idx += 1;
        }
    }

    let mono_candidates: &[&str] = if cfg!(target_os = "windows") {
        &[
            "C:\\Windows\\Fonts\\consola.ttf",
            "C:\\Windows\\Fonts\\lucon.ttf",
        ]
    } else {
        &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
            "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
        ]
    };

    for path in mono_candidates {
        if let Ok(bytes) = fs::read(path) {
            fonts
                .font_data
                .insert("sys_mono".to_string(), FontData::from_owned(bytes));
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .insert(0, "sys_mono".to_string());
            break;
        }
    }

    ctx.set_fonts(fonts);
}

fn setup_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.visuals.dark_mode = true;
    style.visuals.panel_fill = BG;
    style.visuals.window_fill = CARD;
    style.visuals.extreme_bg_color = FIELD;
    style.visuals.window_rounding = Rounding::ZERO;
    style.visuals.menu_rounding = Rounding::ZERO;

    let set_flat = |w: &mut egui::style::WidgetVisuals, bg: Color32, fg: Color32| {
        w.bg_fill = bg;
        w.weak_bg_fill = bg;
        w.bg_stroke = Stroke::NONE;
        w.fg_stroke = Stroke::new(1.0_f32, fg);
        w.rounding = Rounding::ZERO;
    };

    set_flat(&mut style.visuals.widgets.noninteractive, FIELD, FG);
    set_flat(&mut style.visuals.widgets.inactive, FIELD, FG);
    set_flat(&mut style.visuals.widgets.hovered, mix(FIELD, ACC, 0.25), FG);
    set_flat(&mut style.visuals.widgets.active, ACC2, DARK_FG);
    set_flat(&mut style.visuals.widgets.open, FIELD, FG);

    style.visuals.selection.bg_fill = ACC;
    style.visuals.selection.stroke = Stroke::new(1.0_f32, DARK_FG);
    ctx.set_style(style);
}

fn load_custom_bg(ctx: &egui::Context, path: &str) -> Option<egui::TextureHandle> {
    let path = std::path::Path::new(path);
    if path.exists() {
        if let Ok(img) = image::open(path) {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            return Some(ctx.load_texture(
                "custom_bg",
                color_img,
                egui::TextureOptions::LINEAR,
            ));
        }
    }
    None
}

fn check_for_updates(current_ver: &str) -> Result<Option<String>, String> {
    let client = reqwest::blocking::Client::builder()
        .user_agent("SKL-Launcher")
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .get("https://api.github.com/repos/Skull0ks/SKL-Launcher/releases/latest")
        .send()
        .map_err(|e| e.to_string())?;

    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }

    #[derive(serde::Deserialize)]
    struct Release {
        tag_name: String,
    }

    let release: Release = resp.json().map_err(|e| e.to_string())?;
    let latest = release.tag_name.trim_start_matches('v');

    if latest != current_ver {
        Ok(Some(latest.to_string()))
    } else {
        Ok(None)
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_flat_button(
    ui: &mut egui::Ui,
    label: &str,
    font_size: f32,
    bold: bool,
    bg: Color32,
    hover_bg: Color32,
    fg: Color32,
    width: f32,
    height: f32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if resp.hovered() { hover_bg } else { bg };
        ui.painter().rect_filled(rect, Rounding::ZERO, fill);
        let font_id = if bold {
            egui::FontId::new(font_size, FontFamily::Proportional)
        } else {
            egui::FontId::proportional(font_size)
        };
        let galley = ui.painter().layout_no_wrap(label.to_string(), font_id, fg);
        let pos = Pos2::new(
            rect.center().x - galley.size().x / 2.0,
            rect.center().y - galley.size().y / 2.0,
        );
        ui.painter().galley(pos, galley, fg);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn draw_custom_slider(ui: &mut egui::Ui, value: &mut u32, lo: u32, hi: u32, step: u32) -> bool {
    let width = ui.available_width();
    let height = 38.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click_and_drag());
    let mut changed = false;
    let pad = 16.0;
    let usable = (rect.width() - 2.0 * pad).max(1.0);

    if (resp.clicked() || resp.dragged()) && rect.width() > 0.0 {
        if let Some(pos) = resp.interact_pointer_pos() {
            let frac = ((pos.x - (rect.min.x + pad)) / usable).clamp(0.0, 1.0);
            let raw = lo as f32 + frac * (hi - lo) as f32;
            let snapped = ((raw / step as f32).round() as u32 * step).clamp(lo, hi);
            if snapped != *value {
                *value = snapped;
                changed = true;
            }
        }
    }

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let y = rect.center().y;
        let x0 = rect.min.x + pad;
        let x1 = rect.max.x - pad;
        let frac = (*value - lo) as f32 / (hi - lo).max(1) as f32;
        let x = x0 + usable * frac;

        painter.line_segment([Pos2::new(x0, y), Pos2::new(x1, y)], Stroke::new(8.0_f32, FIELD));
        painter.circle_filled(Pos2::new(x0, y), 4.0, ACC);
        painter.circle_filled(Pos2::new(x1, y), 4.0, FIELD);
        if x > x0 {
            painter.line_segment([Pos2::new(x0, y), Pos2::new(x, y)], Stroke::new(8.0_f32, ACC));
        }

        let r = if resp.hovered() || resp.dragged() { 15.0 } else { 12.0 };
        painter.circle_filled(Pos2::new(x, y), r + 5.0, mix(CARD, ACC, 0.18));
        painter.circle_filled(Pos2::new(x, y), r, ACC);
        painter.circle_filled(Pos2::new(x, y), (r - 5.0).max(2.0), Color32::WHITE);
    }

    changed
}

fn draw_flat_combo(
    ui: &mut egui::Ui,
    id_salt: &str,
    selected: &mut String,
    options: &[String],
    installed: &HashSet<String>,
    enabled: bool,
) -> bool {
    let mut changed = false;
    let width = ui.available_width();
    let popup_id = ui.make_persistent_id(id_salt);
    let mut is_open = ui.memory(|m| m.is_popup_open(popup_id));

    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(width, 32.0),
        if enabled { Sense::click() } else { Sense::hover() },
    );

    if enabled && resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
        is_open = !is_open;
    }

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let bg = if enabled && resp.hovered() {
            mix(FIELD, ACC, 0.12)
        } else {
            FIELD
        };
        painter.rect_filled(rect, Rounding::ZERO, bg);
        let text_col = if enabled { FG } else { MUTED };
        let galley = painter.layout_no_wrap(
            selected.clone(),
            egui::FontId::proportional(13.0),
            text_col,
        );
        painter.galley(
            Pos2::new(rect.min.x + 10.0, rect.center().y - galley.size().y / 2.0),
            galley,
            text_col,
        );

        let ax = rect.max.x - 14.0;
        let ay = rect.center().y;
        let arrow_col = if enabled { ACC } else { MUTED };
        painter.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(ax - 4.0, ay - 2.0),
                Pos2::new(ax + 4.0, ay - 2.0),
                Pos2::new(ax, ay + 3.0),
            ],
            arrow_col,
            Stroke::NONE,
        ));
    }

    if enabled && is_open {
        let area_resp = egui::Area::new(popup_id)
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::new(rect.min.x, rect.max.y))
            .show(ui.ctx(), |ui| {
                Frame::none()
                    .fill(FIELD)
                    .stroke(Stroke::new(1.0_f32, ACC))
                    .inner_margin(Margin::same(2.0))
                    .show(ui, |ui| {
                        ui.set_width(width - 4.0);
                        ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                            for opt in options {
                                let is_sel = opt == selected;
                                let is_inst = installed.contains(opt);
                                let (item_rect, item_resp) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 26.0),
                                    Sense::click(),
                                );
                                if ui.is_rect_visible(item_rect) {
                                    let bg = if is_sel {
                                        ACC
                                    } else if item_resp.hovered() {
                                        if is_inst {
                                            mix(CARD, ACC, 0.18)
                                        } else {
                                            mix(FIELD, ACC, 0.25)
                                        }
                                    } else if is_inst {
                                        CARD
                                    } else {
                                        FIELD
                                    };
                                    let fg = if is_sel {
                                        DARK_FG
                                    } else if is_inst {
                                        mix(FG, CARD, 0.45)
                                    } else {
                                        FG
                                    };
                                    ui.painter().rect_filled(item_rect, Rounding::ZERO, bg);
                                    let g = ui.painter().layout_no_wrap(
                                        opt.clone(),
                                        egui::FontId::proportional(13.0),
                                        fg,
                                    );
                                    ui.painter().galley(
                                        Pos2::new(
                                            item_rect.min.x + 8.0,
                                            item_rect.center().y - g.size().y / 2.0,
                                        ),
                                        g,
                                        fg,
                                    );
                                }
                                if item_resp.clicked() {
                                    if selected != opt {
                                        *selected = opt.clone();
                                        changed = true;
                                    }
                                    ui.memory_mut(|m| m.close_popup());
                                }
                            }
                        });
                    });
            });
        if ui.input(|i| i.pointer.any_click())
            && !resp.hovered()
            && !area_resp.response.hovered()
        {
            ui.memory_mut(|m| m.close_popup());
        }
    }

    changed
}

fn draw_flat_checkbox(
    ui: &mut egui::Ui,
    checked: &mut bool,
    label: &str,
    text_col: Color32,
    size: f32,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let (box_rect, box_resp) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::click());
        if ui.is_rect_visible(box_rect) {
            ui.painter().rect_filled(box_rect, Rounding::ZERO, FIELD);
            if *checked {
                let inner = box_rect.shrink(3.0);
                ui.painter().rect_filled(inner, Rounding::ZERO, ACC);
            }
        }
        let lbl_resp = ui.add(
            egui::Label::new(RichText::new(label).size(size).color(text_col)).sense(Sense::click()),
        );
        if box_resp.clicked() || lbl_resp.clicked() {
            *checked = !*checked;
            changed = true;
        }
    });
    changed
}

pub struct SklApp {
    paths: Paths,
    cfg: Config,
    lang: Lang,
    total_ram: u64,
    max_ram: u32,

    nick: String,
    loader: Loader,
    snap: bool,
    selected_mc: String,
    selected_lver: String,

    manifest: Vec<VersionEntry>,
    known_ids: HashSet<String>,
    forge: HashMap<String, Vec<String>>,
    forge_rec: HashMap<String, String>,
    fabric_games: HashSet<String>,
    fabric_loaders: Vec<String>,
    of: HashMap<String, Vec<OptiFineEntry>>,

    mc_versions: Vec<String>,
    lver_options: Vec<String>,
    installed_mc: HashSet<String>,
    installed_lver: HashSet<String>,
    is_installed: bool,

    busy: bool,
    dl_only: bool,
    progress_done: u64,
    progress_total: u64,
    status_text: String,
    log_visible: bool,
    logs: Vec<String>,

    show_settings: bool,
    show_lang_modal: bool,
    alert_msg: Option<String>,

    // Custom background
    custom_background: Option<String>,
    bg_tex: Option<egui::TextureHandle>,

    // Update check
    update_available: bool,
    latest_version: Option<String>,
    updating: bool,
    update_status: String,

    tx: Sender<UiEvent>,
    rx: Receiver<UiEvent>,
    window_proxy: EventLoopProxy<UserEvent>,
    last_refresh: Instant,
    last_frame: Instant,
    particles: Vec<Particle>,
    last_canvas_size: Vec2,
    target_particles: usize,
    rng: Rng,
    logo_tex: Option<egui::TextureHandle>,
    last_card_h: f32,
}

impl SklApp {
    pub fn new(ctx: &egui::Context, window_proxy: EventLoopProxy<UserEvent>) -> Self {
        setup_fonts(ctx);
        setup_style(ctx);

        let paths = Paths::init();
        let mut cfg = Config::load(&paths.config);
        let (lang, ask_lang) = initial_lang(&cfg, &paths.root);
        let total_ram = total_ram_mb();
        let max_ram = (((total_ram * 3 / 4) / 128) * 128).clamp(2048, 32768) as u32;
        cfg.ram = cfg.ram.clamp(512, max_ram);

        let logo_tex = image::load_from_memory(LOGO_BYTES).ok().map(|img| {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            ctx.load_texture("skl_logo", color_img, egui::TextureOptions::LINEAR)
        });

        let (tx, rx) = mpsc::channel();
        let custom_bg = cfg.custom_background.clone();
        let mut app = Self {
            paths,
            nick: cfg.nick.clone(),
            loader: Loader::from_str(&cfg.loader),
            snap: cfg.snap,
            selected_mc: cfg.version.clone(),
            selected_lver: String::new(),
            cfg,
            lang,
            total_ram,
            max_ram,
            manifest: Vec::new(),
            known_ids: HashSet::new(),
            forge: HashMap::new(),
            forge_rec: HashMap::new(),
            fabric_games: HashSet::new(),
            fabric_loaders: Vec::new(),
            of: HashMap::new(),
            mc_versions: Vec::new(),
            lver_options: Vec::new(),
            installed_mc: HashSet::new(),
            installed_lver: HashSet::new(),
            is_installed: false,
            busy: false,
            dl_only: false,
            progress_done: 0,
            progress_total: 1,
            status_text: i18n::strings(lang).loading.to_string(),
            log_visible: false,
            logs: Vec::new(),
            show_settings: false,
            show_lang_modal: ask_lang,
            alert_msg: None,
            custom_background: custom_bg,
            bg_tex: None,
            update_available: false,
            latest_version: None,
            updating: false,
            update_status: String::new(),
            tx,
            rx,
            window_proxy,
            last_refresh: Instant::now(),
            last_frame: Instant::now(),
            particles: Vec::new(),
            last_canvas_size: Vec2::ZERO,
            target_particles: 0,
            rng: Rng::new(),
            logo_tex,
            last_card_h: 490.0,
        };

        app.load_data_async(ctx);
        
        // Load custom background if configured
        if let Some(ref bg_path) = app.custom_background {
            app.bg_tex = load_custom_bg(ctx, bg_path);
        }
        
        // Spawn update check
        app.spawn_update_check(ctx);
        
        app
    }

    fn spawn_update_check(&self, ctx: &egui::Context) {
        let current_ver = crate::config::APP_VER;
        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();
        std::thread::spawn(move || {
            match check_for_updates(current_ver) {
                Ok(Some(latest)) => {
                    tx.send(UiEvent::UpdateAvailable(latest)).ok();
                    ctx_clone.request_repaint();
                }
                Ok(None) => {
                    tx.send(UiEvent::UpdateAvailable(String::new())).ok();
                }
                Err(_) => {
                    // Silently ignore update check errors
                }
            }
        });
    }

    fn load_custom_bg(&mut self, ctx: &egui::Context) {
        if let Some(ref bg_path) = self.custom_background {
            self.bg_tex = load_custom_bg(ctx, bg_path);
        } else {
            self.bg_tex = None;
        }
    }

    fn start_auto_update(&mut self, ctx: &egui::Context) {
        if self.updating {
            return;
        }
        let s = i18n::strings(self.lang);
        self.updating = true;
        self.update_status = s.update_downloading.to_string();
        ctx.request_repaint();

        let latest_version = self.latest_version.clone().unwrap_or_default();
        let tx = self.tx.clone();
        let ctx_clone = ctx.clone();

        std::thread::spawn(move || {
            // Download the installer from GitHub releases
            // Windows: SKL-Launcher-Setup.exe, Linux: SKL-Launcher-Linux.tar.gz
            let installer_url = if cfg!(target_os = "windows") {
                format!(
                    "https://github.com/Skull0ks/SKL-Launcher/releases/download/v{}/SKL-Launcher-Setup.exe",
                    latest_version
                )
            } else {
                format!(
                    "https://github.com/Skull0ks/SKL-Launcher/releases/download/v{}/SKL-Launcher-Linux.tar.gz",
                    latest_version
                )
            };

            let temp_dir = std::env::temp_dir();
            let installer_path = if cfg!(target_os = "windows") {
                temp_dir.join("SKL-Launcher-Setup.exe")
            } else {
                temp_dir.join("SKL-Launcher-Linux.tar.gz")
            };

            let client = reqwest::blocking::Client::builder()
                .user_agent("SKL-Launcher")
                .timeout(std::time::Duration::from_secs(60))
                .build();

            let mut success = false;
            if let Ok(client) = client {
                if let Ok(resp) = client.get(&installer_url).send() {
                    if resp.status().is_success() {
                        if let Ok(mut file) = std::fs::File::create(&installer_path) {
                            if let Ok(bytes) = resp.bytes() {
                                if std::io::Write::write_all(&mut file, &bytes).is_ok() {
                                    success = true;
                                }
                            }
                        }
                    }
                }
            }

            if success {
                tx.send(UiEvent::AutoUpdateProgress(s.update_installing.to_string())).ok();
                ctx_clone.request_repaint();

                if cfg!(target_os = "windows") {
                    // Run the Windows installer silently
                    let _current_exe = std::env::current_exe().unwrap_or_default();
                    let status = std::process::Command::new("cmd")
                        .args(["/C", "start", "/wait", installer_path.to_str().unwrap(), "/S"])
                        .status();

                    if status.map(|s| s.success()).unwrap_or(false) {
                        tx.send(UiEvent::AutoUpdateDone).ok();
                    } else {
                        tx.send(UiEvent::AutoUpdateError(s.update_error.to_string())).ok();
                    }
                } else {
                    // On Linux, extract the tar.gz and replace the binary
                    let status = std::process::Command::new("tar")
                        .args(["-xzf", installer_path.to_str().unwrap(), "-C", temp_dir.to_str().unwrap()])
                        .status();

                    if status.map(|s| s.success()).unwrap_or(false) {
                        // Try to replace the current executable
                        let current_exe = std::env::current_exe().unwrap_or_default();
                        let extracted_binary = temp_dir.join("skl-launcher");
                        if extracted_binary.exists() {
                            let _ = std::fs::copy(&extracted_binary, &current_exe);
                            let _ = std::process::Command::new("chmod")
                                .args(["+x", current_exe.to_str().unwrap()])
                                .status();
                        }
                        tx.send(UiEvent::AutoUpdateDone).ok();
                    } else {
                        tx.send(UiEvent::AutoUpdateError(s.update_error.to_string())).ok();
                    }
                }
                ctx_clone.request_repaint();
            } else {
                tx.send(UiEvent::AutoUpdateError(s.update_error.to_string())).ok();
                ctx_clone.request_repaint();
            }
        });
    }

    fn save_cfg(&mut self) {
        self.cfg.lang = Some(self.lang.as_str().to_string());
        self.cfg.nick = self.nick.clone();
        self.cfg.loader = self.loader.as_str().to_string();
        self.cfg.snap = self.snap;
        self.cfg.version = self.selected_mc.clone();
        self.cfg.custom_background = self.custom_background.clone();
        self.cfg.save(&self.paths.config);
    }

    fn change_lang(&mut self, lang: Lang) {
        self.lang = lang;
        self.save_cfg();
        if self.manifest.is_empty() && !self.busy {
            self.status_text = i18n::strings(lang).loading.to_string();
        }
    }

    fn load_data_async(&self, ctx: &egui::Context) {
        let rep = Reporter::new(self.tx.clone(), ctx.clone());
        let paths = self.paths.clone();
        let lang = self.lang;

        {
            let rep = rep.clone();
            std::thread::spawn(move || {
                if let Err(e) = fetch_manifest(&paths, &rep) {
                    rep.log(i18n::tr_data_err(lang, &e));
                }
            });
        }
        {
            let rep = rep.clone();
            std::thread::spawn(move || {
                if let Err(e) = fetch_forge(&rep) {
                    rep.log(i18n::tr_data_err(lang, &e));
                }
            });
        }
        {
            let rep = rep.clone();
            std::thread::spawn(move || {
                if let Err(e) = fetch_fabric(&rep) {
                    rep.log(i18n::tr_data_err(lang, &e));
                }
            });
        }
        {
            let rep = rep.clone();
            std::thread::spawn(move || {
                if let Err(e) = fetch_optifine(&rep) {
                    rep.log(i18n::tr_data_err(lang, &e));
                }
            });
        }
    }

    fn refresh_versions(&mut self) {
        if self.manifest.is_empty() {
            return;
        }
        let ids: Vec<String> = self
            .manifest
            .iter()
            .filter(|v| v.vtype == "release" || self.snap)
            .filter(|v| match self.loader {
                Loader::Vanilla => true,
                Loader::Forge => self.forge.contains_key(&v.id),
                Loader::Fabric => self.fabric_games.contains(&v.id),
                Loader::OptiFine => self.of.contains_key(&v.id),
            })
            .map(|v| v.id.clone())
            .collect();

        let cur = if !self.selected_mc.is_empty() {
            self.selected_mc.clone()
        } else {
            self.cfg.version.clone()
        };

        self.mc_versions = ids;
        if self.mc_versions.iter().any(|x| x == &cur) {
            self.selected_mc = cur;
        } else {
            self.selected_mc = self.mc_versions.first().cloned().unwrap_or_default();
        }
        self.update_lvers();
    }

    fn update_lvers(&mut self) {
        let mc = &self.selected_mc;
        let mut vals: Vec<String> = Vec::new();
        let mut star: Option<String> = None;

        match self.loader {
            Loader::Vanilla => {}
            Loader::Forge => {
                if let Some(list) = self.forge.get(mc) {
                    vals = list
                        .iter()
                        .rev()
                        .map(|f| f.split_once('-').map(|x| x.1).unwrap_or(f).to_string())
                        .collect();
                    if let Some(rec) = self.forge_rec.get(mc) {
                        let prefix = format!("{}-", rec);
                        star = vals
                            .iter()
                            .find(|v| *v == rec || v.starts_with(&prefix))
                            .cloned();
                    }
                }
            }
            Loader::Fabric => {
                vals = self.fabric_loaders.clone();
                star = vals.first().cloned();
            }
            Loader::OptiFine => {
                if let Some(entries) = self.of.get(mc) {
                    vals = entries
                        .iter()
                        .map(|e| format!("{}_{}", e.opt_type, e.patch))
                        .collect();
                    star = entries
                        .iter()
                        .zip(vals.iter())
                        .find(|(e, _)| !e.patch.contains("pre"))
                        .map(|(_, v)| v.clone());
                }
            }
        }

        if let Some(s) = star {
            let mut ordered = vec![s.clone()];
            ordered.extend(vals.into_iter().filter(|v| v != &s));
            vals = ordered;
        }

        self.lver_options = vals;
        self.selected_lver = self.lver_options.first().cloned().unwrap_or_default();
        self.update_installed();
    }

    fn update_installed(&mut self) {
        self.installed_mc = installed_mc_versions(&self.paths);
        self.installed_lver = self
            .lver_options
            .iter()
            .filter(|v| version_installed(&self.paths, &self.selected_mc, self.loader, v.trim()))
            .cloned()
            .collect();
        self.is_installed = version_installed(
            &self.paths,
            &self.selected_mc,
            self.loader,
            self.selected_lver.trim(),
        );
    }

    fn instance_name(&self) -> String {
        if self.loader == Loader::Vanilla {
            self.selected_mc.clone()
        } else {
            format!("{}-{}", self.loader.as_str(), self.selected_mc)
        }
    }

    fn open_folder(&self) {
        let mut path = self.paths.root.clone();
        if !self.cfg.shared_folders && !self.selected_mc.is_empty() {
            path = self.paths.instances.join(self.instance_name());
            for n in SHARED_DIRS {
                let _ = fs::create_dir_all(path.join(n));
            }
        }
        let _ = fs::create_dir_all(&path);
        open_path(&path);
    }

    fn on_play(&mut self, ctx: &egui::Context) {
        if self.busy {
            return;
        }
        let s = i18n::strings(self.lang);
        let nick = self.nick.trim().to_string();
        let re = Regex::new(r"^[A-Za-z0-9_]{3,16}$").unwrap();
        if !re.is_match(&nick) {
            self.alert_msg = Some(s.nick_err.to_string());
            return;
        }
        if self.selected_mc.is_empty() {
            self.alert_msg = Some(s.vers_wait.to_string());
            return;
        }
        let lver = self.selected_lver.trim().to_string();
        if self.loader != Loader::Vanilla && lver.is_empty() {
            self.alert_msg = Some(s.no_lver.to_string());
            return;
        }
        let Some(manifest_entry) = self
            .manifest
            .iter()
            .find(|v| v.id == self.selected_mc)
            .cloned()
        else {
            self.alert_msg = Some(s.vers_wait.to_string());
            return;
        };

        let optifine_entry = if self.loader == Loader::OptiFine {
            self.of
                .get(&self.selected_mc)
                .and_then(|lst| {
                    lst.iter()
                        .find(|e| format!("{}_{}", e.opt_type, e.patch) == lver)
                })
                .cloned()
        } else {
            None
        };

        self.save_cfg();
        self.update_installed();
        let download_only = !self.is_installed;
        self.dl_only = download_only;
        self.busy = true;

        let params = LaunchParams {
            paths: self.paths.clone(),
            nick,
            mc: self.selected_mc.clone(),
            loader: self.loader,
            lver,
            ram: self.cfg.ram,
            inst: self.instance_name(),
            hide_on_launch: self.cfg.close_on_launch,
            shared_folders: self.cfg.shared_folders,
            download_only,
            lang: self.lang,
            manifest_entry,
            optifine_entry,
        };
        let rep = Reporter::new(self.tx.clone(), ctx.clone())
            .with_window_proxy(self.window_proxy.clone());
        std::thread::spawn(move || launch_game(params, rep));
    }

    fn process_events(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                UiEvent::Status(t) => self.status_text = t,
                UiEvent::Log(line) => {
                    self.logs.push(line);
                    if self.logs.len() > 2000 {
                        let excess = self.logs.len() - 2000;
                        self.logs.drain(0..excess);
                    }
                }
                UiEvent::Progress(d, t) => {
                    self.progress_done = d;
                    self.progress_total = t.max(1);
                }
                UiEvent::ManifestLoaded(versions) => {
                    let new_vers: Vec<String> = versions
                        .iter()
                        .filter(|v| !self.known_ids.contains(&v.id))
                        .map(|v| v.id.clone())
                        .collect();
                    if !self.known_ids.is_empty() && !new_vers.is_empty() {
                        let preview = new_vers
                            .iter()
                            .take(5)
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", ");
                        self.logs
                            .push(format!("{}{}", i18n::strings(self.lang).newver, preview));
                    }
                    self.known_ids = versions.iter().map(|v| v.id.clone()).collect();
                    self.manifest = versions;
                    self.refresh_versions();
                    if !self.busy {
                        self.status_text = i18n::strings(self.lang).ready.to_string();
                    }
                }
                UiEvent::ForgeLoaded(map, rec) => {
                    self.forge = map;
                    self.forge_rec = rec;
                    self.refresh_versions();
                }
                UiEvent::FabricLoaded(games, loaders) => {
                    self.fabric_games = games;
                    self.fabric_loaders = loaders;
                    self.refresh_versions();
                }
                UiEvent::OptiFineLoaded(map) => {
                    self.of = map;
                    self.refresh_versions();
                }
                UiEvent::HideWindow => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                }
                UiEvent::ShowWindow => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                UiEvent::Finished => {
                    self.busy = false;
                    self.dl_only = false;
                    self.progress_done = 0;
                    self.progress_total = 1;
                    self.update_installed();
                }
                UiEvent::UpdateAvailable(latest) => {
                    if latest.is_empty() {
                        self.update_available = false;
                        self.latest_version = None;
                    } else {
                        self.update_available = true;
                        self.latest_version = Some(latest);
                    }
                }
                UiEvent::AutoUpdateProgress(msg) => {
                    self.update_status = msg;
                }
                UiEvent::AutoUpdateDone => {
                    self.updating = false;
                    self.update_available = false;
                    self.latest_version = None;
                    self.update_status = String::new();
                    let s = i18n::strings(self.lang);
                    self.alert_msg = Some(format!("{}\n{}", s.update_done, s.restart_required));
                }
                UiEvent::AutoUpdateError(err) => {
                    self.updating = false;
                    self.update_status = err;
                }
            }
        }
    }

    fn spawn_particle(&mut self, w: f32, h: f32, anywhere: bool) -> Particle {
        let d = self.rng.next_f32();
        let size = (6.0 + d * 28.0).floor();
        let x = self.rng.range(0.0, w);
        let y = if anywhere { self.rng.range(0.0, h) } else { h };
        let color = mix(BG, ACC, 0.04 + 0.15 * d);
        Particle {
            x,
            y,
            size,
            speed: 0.25 + d * 0.9,
            dx: self.rng.range(-0.25, 0.25),
            color,
        }
    }

    fn update_and_draw_particles(&mut self, ui: &egui::Ui, rect: Rect) {
        if !self.cfg.anim {
            self.particles.clear();
            return;
        }
        let w = rect.width();
        let h = rect.height();
        if w < 100.0 || h < 100.0 {
            return;
        }

        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;
        // Use actual delta time for consistent speed regardless of frame rate
        let step = dt * 60.0;

        // Only recalculate target particle count on resize
        let size_changed = (self.last_canvas_size.x - w).abs() > 1.0
            || (self.last_canvas_size.y - h).abs() > 1.0;

        if size_changed && self.last_canvas_size.x > 0.0 {
            let sx = w / self.last_canvas_size.x;
            let sy = h / self.last_canvas_size.y;
            for p in &mut self.particles {
                p.x *= sx;
                p.y *= sy;
            }
            self.target_particles = ((38.0 * (w * h) / (820.0 * 720.0)).round() as usize).clamp(10, 60);
        } else if self.target_particles == 0 {
            // First frame
            self.target_particles = ((38.0 * (w * h) / (820.0 * 720.0)).round() as usize).clamp(10, 60);
        }
        self.last_canvas_size = Vec2::new(w, h);

        // Adjust particle count only when target changes
        while self.particles.len() < self.target_particles {
            let p = self.spawn_particle(w, h, true);
            self.particles.push(p);
        }
        while self.particles.len() > self.target_particles {
            self.particles.pop();
        }

        let painter = ui.painter_at(rect);
        for p in &mut self.particles {
            p.x += p.dx * step;
            p.y -= p.speed * step;
            if p.y + p.size < 0.0 || p.x + p.size < -10.0 || p.x > w + 10.0 {
                p.x = self.rng.range(0.0, w);
                p.y = h;
            }
            let r = Rect::from_min_size(
                Pos2::new(rect.min.x + p.x, rect.min.y + p.y),
                Vec2::splat(p.size),
            );
            painter.rect_filled(r, Rounding::ZERO, p.color);
        }
    }

    fn draw_settings_modal(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let s = i18n::strings(self.lang);
        let mut open = self.show_settings;
        egui::Window::new(s.settings)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(420.0, 520.0))
            .frame(
                Frame::window(&ctx.style())
                    .fill(CARD)
                    .stroke(Stroke::new(1.0_f32, FIELD))
                    .inner_margin(Margin::same(24.0))
                    .rounding(Rounding::ZERO),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.label(RichText::new(s.settings).size(18.0).strong().color(FG));
                        ui.add_space(12.0);

                    ui.horizontal(|ui| {
                        ui.label(RichText::new(s.ram).size(10.0).strong().color(MUTED));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(i18n::tr_ramfmt(self.lang, self.cfg.ram))
                                    .size(12.0)
                                    .strong()
                                    .color(ACC),
                            );
                        });
                    });

                    if draw_custom_slider(ui, &mut self.cfg.ram, 512, self.max_ram, 128) {
                        self.save_cfg();
                    }

                    ui.label(
                        RichText::new(i18n::tr_raminfo(self.lang, self.total_ram))
                            .size(10.5)
                            .color(MUTED),
                    );
                    ui.add_space(14.0);

                    if draw_flat_checkbox(ui, &mut self.cfg.close_on_launch, s.hide, FG, 12.5) {
                        self.save_cfg();
                    }
                    ui.add_space(4.0);
                    if draw_flat_checkbox(ui, &mut self.cfg.anim, s.anim, FG, 12.5) {
                        self.save_cfg();
                    }
                    ui.add_space(4.0);
                    if draw_flat_checkbox(ui, &mut self.cfg.shared_folders, s.shared, FG, 12.5) {
                        self.save_cfg();
                    }

                    ui.add_space(14.0);

                    // Custom background selector
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(s.background).size(10.0).strong().color(MUTED));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let w = ui.available_width().min(180.0);
                            if draw_flat_button(ui, s.select_bg, 12.0, true, FIELD, mix(FIELD, ACC, 0.25), FG, w, 28.0).clicked() {
                                if let Some(path) = rfd::FileDialog::new()
                                    .add_filter("Images", &["png", "jpg", "jpeg", "bmp", "webp"])
                                    .pick_file() {
                                    self.custom_background = Some(path.to_string_lossy().to_string());
                                    self.load_custom_bg(ctx);
                                    self.save_cfg();
                                }
                            }
                        });
                    });
                    
                    if self.custom_background.is_some() {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.add_space(ui.available_width() - 180.0);
                            if draw_flat_button(ui, s.clear_bg, 12.0, false, FIELD, mix(FIELD, ACC, 0.25), MUTED, 180.0, 24.0).clicked() {
                                self.custom_background = None;
                                self.bg_tex = None;
                                self.save_cfg();
                            }
                        });
                    }

                    ui.add_space(14.0);

                    // Update check section
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(s.check_updates).size(10.0).strong().color(MUTED));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let w = ui.available_width().min(180.0);
                            if draw_flat_button(ui, s.check_updates, 12.0, true, FIELD, mix(FIELD, ACC, 0.25), FG, w, 28.0).clicked() {
                                self.spawn_update_check(ctx);
                            }
                        });
                    });
                    
                    if self.update_available {
                        ui.add_space(4.0);
                        ui.label(RichText::new(s.update_available).size(12.0).strong().color(ACC));
                        if let Some(ref latest) = self.latest_version {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(format!("{}: {}", s.current_version, crate::config::APP_VER)).size(11.0).color(MUTED));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(RichText::new(format!("{}: {}", s.latest_version, latest)).size(11.0).strong().color(ACC));
                                });
                            });
                            ui.add_space(4.0);
                            let w = ui.available_width();
                            if draw_flat_button(ui, "🌐 GitHub Releases", 12.0, true, ACC, ACC2, DARK_FG, w, 28.0).clicked() {
                                let _ = open::that("https://github.com/Skull0ks/SKL-Launcher/releases");
                            }
                        }
                    }

                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(s.language).size(10.0).strong().color(MUTED));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            for (code, label) in [(Lang::En, "English"), (Lang::Ru, "Русский")] {
                                let cur = self.lang == code;
                                let bg = if cur { ACC } else { FIELD };
                                let hover = if cur { ACC2 } else { mix(FIELD, ACC, 0.25) };
                                let fg = if cur { DARK_FG } else { FG };
                                if draw_flat_button(ui, label, 12.0, true, bg, hover, fg, 86.0, 28.0)
                                    .clicked()
                                {
                                    self.change_lang(code);
                                }
                            }
                        });
                    });

                    ui.add_space(18.0);
                    let w = ui.available_width();
                    if draw_flat_button(ui, s.done, 13.0, true, ACC, ACC2, DARK_FG, w, 34.0)
                        .clicked()
                    {
                        self.show_settings = false;
                    }
                });
            });
            });
        if !open {
            self.show_settings = false;
        }
    }

    fn draw_lang_modal(&mut self, ctx: &egui::Context) {
        if !self.show_lang_modal {
            return;
        }
        egui::Window::new("Language / Язык")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(320.0, 180.0))
            .frame(
                Frame::window(&ctx.style())
                    .fill(CARD)
                    .stroke(Stroke::new(1.0_f32, FIELD))
                    .inner_margin(Margin::same(24.0))
                    .rounding(Rounding::ZERO),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new("Choose your language\nВыберите язык")
                            .size(14.0)
                            .strong()
                            .color(FG),
                    );
                    ui.add_space(16.0);
                    for (code, name) in [(Lang::En, "English"), (Lang::Ru, "Русский")] {
                        if draw_flat_button(ui, name, 13.0, true, ACC, ACC2, DARK_FG, 220.0, 34.0)
                            .clicked()
                        {
                            self.change_lang(code);
                            self.show_lang_modal = false;
                        }
                        ui.add_space(6.0);
                    }
                });
            });
    }

    fn draw_alert_modal(&mut self, ctx: &egui::Context) {
        let Some(msg) = self.alert_msg.clone() else {
            return;
        };
        egui::Window::new(APP_NAME)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(340.0, 120.0))
            .frame(
                Frame::window(&ctx.style())
                    .fill(CARD)
                    .stroke(Stroke::new(1.0_f32, ACC))
                    .inner_margin(Margin::same(20.0))
                    .rounding(Rounding::ZERO),
            )
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(msg).color(FG).size(13.0));
                    ui.add_space(16.0);
                    if draw_flat_button(ui, "OK", 13.0, true, ACC, ACC2, DARK_FG, 100.0, 30.0)
                        .clicked()
                    {
                        self.alert_msg = None;
                    }
                });
            });
    }

    pub fn update(&mut self, ctx: &egui::Context) {
        self.process_events(ctx);

        if self.last_refresh.elapsed() >= Duration::from_secs(300) {
            self.last_refresh = Instant::now();
            let rep = Reporter::new(self.tx.clone(), ctx.clone());
            let paths = self.paths.clone();
            let lang = self.lang;
            std::thread::spawn(move || {
                if let Err(e) = fetch_manifest(&paths, &rep) {
                    rep.log(i18n::tr_data_err(lang, &e));
                }
            });
        }

        // Only request repaint when there's actual work to do:
        // - Particles are animating: 15 FPS for smooth enough motion, low CPU
        // - App is busy (downloading, launching): use 30 FPS (33ms) for smooth progress
        // - Otherwise: no repaint (0% render CPU when idle)
        let (needs_repaint, interval_ms) = if self.busy {
            (true, 33) // 30 FPS for smooth progress bars
        } else if self.cfg.anim && !self.particles.is_empty() {
            (true, 66) // 15 FPS for idle particle animation - low CPU
        } else {
            (false, 0)
        };
        if needs_repaint {
            ctx.request_repaint_after(Duration::from_millis(interval_ms));
        }

        let s = i18n::strings(self.lang);

        egui::CentralPanel::default()
            .frame(Frame::central_panel(&ctx.style()).fill(BG).inner_margin(Margin::ZERO))
            .show(ctx, |ui| {
                let panel_rect = ui.max_rect();
                
                // Draw custom background if set
                if let Some(ref bg_tex) = self.bg_tex {
                    ui.painter().image(
                        bg_tex.id(),
                        panel_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    // Dark overlay for readability
                    ui.painter().rect_filled(panel_rect, Rounding::ZERO, Color32::from_rgba_premultiplied(0, 0, 0, 180));
                }
                
                self.update_and_draw_particles(ui, panel_rect);

                let w = panel_rect.width();
                let h = panel_rect.height();
                let fs = (w / 20.0).clamp(22.0, 44.0);
                let hy = 20.0 + fs * 1.1;
                let hdr = hy + fs * 1.0;

                // Кнопка настроек в правом верхнем углу
                let gear_rect = Rect::from_min_size(
                    Pos2::new(panel_rect.max.x - 52.0, panel_rect.min.y + 12.0),
                    Vec2::splat(36.0),
                );
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(gear_rect), |ui| {
                    let gear_resp = ui.add(
                        egui::Label::new(RichText::new("⚙").size(22.0).color(MUTED))
                            .sense(Sense::click()),
                    );
                    if gear_resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if gear_resp.clicked() {
                        self.show_settings = true;
                    }
                });

                // Update notification button в левом верхнем углу
                if self.update_available && !self.updating {
                    let update_rect = Rect::from_min_size(
                        Pos2::new(panel_rect.min.x + 16.0, panel_rect.min.y + 12.0),
                        Vec2::new(80.0, 28.0),
                    );
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(update_rect), |ui| {
                        let mut update_resp = draw_flat_button(
                            ui, s.update_btn, 11.0, true, ACC, ACC2, DARK_FG, 80.0, 28.0
                        );
                        if let Some(ref latest) = self.latest_version {
                            update_resp = update_resp.on_hover_text(format!("{} v{}", s.update_available, latest));
                        }
                        if update_resp.clicked() {
                            self.start_auto_update(ctx);
                        }
                    });
                } else if self.updating {
                    let update_rect = Rect::from_min_size(
                        Pos2::new(panel_rect.min.x + 16.0, panel_rect.min.y + 12.0),
                        Vec2::new(120.0, 28.0),
                    );
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(update_rect), |ui| {
                        draw_flat_button(
                            ui, &self.update_status, 11.0, false, BUSY_BG, BUSY_BG, MUTED, 120.0, 28.0
                        );
                    });
                }

                // Заголовок строго по центру
                let logo_sz = fs * 1.25;
                let skl_font = egui::FontId::new(fs, FontFamily::Proportional);
                let skl_galley = ui.painter().layout_no_wrap("SKL".to_string(), skl_font, ACC);
                let lnch_font = egui::FontId::proportional(fs);
                let lnch_galley = ui.painter().layout_no_wrap(" LAUNCHER".to_string(), lnch_font, FG);
                let total_hdr_w = logo_sz + 14.0 + skl_galley.size().x + lnch_galley.size().x;
                let x0 = panel_rect.min.x + (w - total_hdr_w) / 2.0;
                if let Some(tex) = &self.logo_tex {
                    let img_rect = Rect::from_min_size(
                        Pos2::new(x0, panel_rect.min.y + hy - logo_sz / 2.0),
                        Vec2::splat(logo_sz),
                    );
                    ui.painter().image(
                        tex.id(),
                        img_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                let x1 = x0 + logo_sz + 14.0;
                ui.painter().galley(
                    Pos2::new(x1, panel_rect.min.y + hy - skl_galley.size().y / 2.0),
                    skl_galley.clone(),
                    ACC,
                );
                ui.painter().galley(
                    Pos2::new(
                        x1 + skl_galley.size().x,
                        panel_rect.min.y + hy - lnch_galley.size().y / 2.0,
                    ),
                    lnch_galley,
                    FG,
                );

                // Карточка строго по центру (по X и Y)
                let cw = (w - 60.0).clamp(380.0, 580.0);
                let card_y = hdr + ((h - hdr - self.last_card_h) / 2.0 - 10.0).max(0.0);
                let card_x = (w - cw) / 2.0;
                let card_rect = Rect::from_min_size(
                    Pos2::new(panel_rect.min.x + card_x, panel_rect.min.y + card_y),
                    Vec2::new(cw, h - card_y),
                );

                let card_resp = ui.allocate_new_ui(egui::UiBuilder::new().max_rect(card_rect), |ui| {
                    Frame::none()
                        .fill(CARD)
                        .inner_margin(Margin::symmetric(28.0, 24.0))
                        .rounding(Rounding::ZERO)
                        .show(ui, |ui| {
                            ui.set_width(cw - 56.0);
                            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                // НИК
                                ui.label(RichText::new(s.nick).size(10.0).strong().color(MUTED));
                                ui.add_space(4.0);
                                let nick_frame = Frame::none()
                                    .fill(FIELD)
                                    .inner_margin(Margin::symmetric(10.0, 8.0));
                                nick_frame.show(ui, |ui| {
                                    ui.add(
                                        TextEdit::singleline(&mut self.nick)
                                            .desired_width(ui.available_width())
                                            .frame(false)
                                            .font(egui::FontId::proportional(14.0))
                                            .text_color(FG),
                                    );
                                });

                                ui.add_space(14.0);

                                // Сегментированный переключатель загрузчика
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    let avail = ui.available_width();
                                    let btn_w = (avail - 6.0) / 4.0;
                                    for loader in Loader::ALL {
                                        let sel = self.loader == loader;
                                        let bg = if sel { ACC } else { FIELD };
                                        let hover = if sel { ACC2 } else { mix(FIELD, ACC, 0.15) };
                                        let fg = if sel { DARK_FG } else { MUTED };
                                        if draw_flat_button(
                                            ui,
                                            loader.as_str(),
                                            12.5,
                                            true,
                                            bg,
                                            hover,
                                            fg,
                                            btn_w,
                                            34.0,
                                        )
                                        .clicked()
                                            && !self.busy
                                        {
                                            self.loader = loader;
                                            self.refresh_versions();
                                        }
                                    }
                                });

                                ui.add_space(14.0);

                                // ВЕРСИЯ MINECRAFT
                                ui.label(RichText::new(s.mcver).size(10.0).strong().color(MUTED));
                                ui.add_space(4.0);
                                if draw_flat_combo(
                                    ui,
                                    "mc_ver_combo",
                                    &mut self.selected_mc,
                                    &self.mc_versions,
                                    &self.installed_mc,
                                    true,
                                ) {
                                    self.update_lvers();
                                }

                                ui.add_space(6.0);
                                if draw_flat_checkbox(ui, &mut self.snap, s.snaps, MUTED, 11.5) {
                                    self.refresh_versions();
                                }

                                ui.add_space(10.0);

                                // ВЕРСИЯ ЗАГРУЗЧИКА
                                ui.label(RichText::new(s.lver).size(10.0).strong().color(MUTED));
                                ui.add_space(4.0);
                                if draw_flat_combo(
                                    ui,
                                    "lver_combo",
                                    &mut self.selected_lver,
                                    &self.lver_options,
                                    &self.installed_lver,
                                    self.loader != Loader::Vanilla,
                                ) {
                                    self.update_installed();
                                }

                                ui.add_space(16.0);

                                // Кнопка ИГРАТЬ / СКАЧАТЬ
                                let play_text = if self.busy {
                                    if self.dl_only {
                                        s.downloading
                                    } else {
                                        s.starting
                                    }
                                } else if self.is_installed {
                                    s.play
                                } else {
                                    s.download
                                };
                                let play_bg = if self.busy { BUSY_BG } else { ACC };
                                let play_hover = if self.busy { BUSY_BG } else { ACC2 };
                                let play_fg = if self.busy { MUTED } else { DARK_FG };
                                let full_w = ui.available_width();
                                if draw_flat_button(
                                    ui, play_text, 18.0, true, play_bg, play_hover, play_fg,
                                    full_w, 48.0,
                                )
                                .clicked()
                                {
                                    self.on_play(ctx);
                                }

                                ui.add_space(8.0);

                                // Кнопка Открыть папку игры
                                let folder_label = if IS_WIN {
                                    format!("📁  {}", s.openfolder)
                                } else {
                                    s.openfolder.to_string()
                                };
                                if draw_flat_button(
                                    ui,
                                    &folder_label,
                                    12.5,
                                    false,
                                    FIELD,
                                    mix(FIELD, ACC, 0.25),
                                    FG,
                                    full_w,
                                    34.0,
                                )
                                .clicked()
                                {
                                    self.open_folder();
                                }

                                ui.add_space(10.0);

                                // Плоский прямоугольный прогрессбар 6 px
                                let frac = if self.progress_total > 0 {
                                    (self.progress_done as f32 / self.progress_total as f32)
                                        .clamp(0.0, 1.0)
                                } else {
                                    0.0
                                };
                                let (bar_rect, _) = ui.allocate_exact_size(
                                    Vec2::new(full_w, 6.0),
                                    Sense::hover(),
                                );
                                if ui.is_rect_visible(bar_rect) {
                                    ui.painter().rect_filled(bar_rect, Rounding::ZERO, FIELD);
                                    if frac > 0.0 {
                                        let fill_rect = Rect::from_min_size(
                                            bar_rect.min,
                                            Vec2::new(bar_rect.width() * frac, bar_rect.height()),
                                        );
                                        ui.painter().rect_filled(fill_rect, Rounding::ZERO, ACC);
                                    }
                                }

                                ui.add_space(6.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        RichText::new(&self.status_text).size(11.5).color(MUTED),
                                    );
                                    ui.add_space(2.0);
                                    let toggle_txt = if self.log_visible {
                                        s.hidelog
                                    } else {
                                        s.showlog
                                    };
                                    let log_resp = ui.add(
                                        egui::Label::new(
                                            RichText::new(toggle_txt).size(10.5).color(MUTED),
                                        )
                                        .sense(Sense::click()),
                                    );
                                    if log_resp.hovered() {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if log_resp.clicked() {
                                        self.log_visible = !self.log_visible;
                                    }
                                });

                                if self.log_visible {
                                    ui.add_space(6.0);
                                    Frame::none()
                                        .fill(LOG_BG)
                                        .inner_margin(Margin::same(8.0))
                                        .rounding(Rounding::ZERO)
                                        .show(ui, |ui| {
                                            ScrollArea::vertical()
                                                .max_height(110.0)
                                                .stick_to_bottom(true)
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    for line in &self.logs {
                                                        ui.label(
                                                            RichText::new(line)
                                                                .monospace()
                                                                .size(10.0)
                                                                .color(MUTED),
                                                        );
                                                    }
                                                });
                                        });
                                }
                            });
                        });
                });
                self.last_card_h = card_resp.response.rect.height();
            });

        self.draw_settings_modal(ctx);
        self.draw_lang_modal(ctx);
        self.draw_alert_modal(ctx);
    }
}

pub fn load_icon_rgba() -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory(LOGO_BYTES).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some((img.into_raw(), width, height))
}
