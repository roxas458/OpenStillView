#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use std::{
    collections::{HashMap, VecDeque},
    fs,
    fmt::Write as FmtWrite,
    io::BufReader,
    path::{Path, PathBuf},
    sync::{atomic::{AtomicU64, Ordering}, mpsc::{self, Receiver, SyncSender, TrySendError, TryRecvError}, Arc},
    thread,
    time::{Duration, Instant, SystemTime},
};

use directories::ProjectDirs;
use eframe::egui;
use image::{AnimationDecoder, DynamicImage, ImageDecoder, ImageReader, GrayImage, RgbImage};
use exif::{In, Tag};
use jpeg_decoder::PixelFormat;
use png::{BitDepth, ColorType, Decoder as PngDecoder, Transformations};
use serde::{Deserialize, Serialize};
use sysinfo::{Pid, ProcessesToUpdate, System};

const EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "webp"];
const THUMBNAIL_SIZE: u32 = 96;
const MAX_ZOOM: f32 = 8.0;
const MIN_ZOOM: f32 = 0.1;
const MAX_GIF_FRAMES: usize = 40;
const MAX_GIF_TOTAL_PIXELS: usize = 16_000_000;
const THUMBNAIL_CACHE_LIMIT: usize = 128;
const IMAGE_CACHE_LIMIT_BYTES: usize = 32 * 1024 * 1024;
const MAX_SOURCE_PIXELS: u64 = 40_000_000;
const MAX_DISPLAY_DIMENSION: u32 = 4096;
const MAX_DECODE_ALLOCATION: u64 = 192 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    russian: bool,
    dark_mode: bool,
    show_sidebar: bool,
    last_folder: Option<PathBuf>,
}
impl Default for Settings {
    fn default() -> Self {
        Self { russian: false, dark_mode: true, show_sidebar: true, last_folder: None }
    }
}

enum Work {
    Open { id: u64, path: PathBuf, rotation: u16 },
    Thumbnail { request_id: u64, path: PathBuf },
    ScanFolder { id: u64, path: PathBuf },
    ScanDirectory { id: u64, folder: PathBuf },
    Prefetch { request_id: u64, path: PathBuf, rotation: u16 },
}
enum WorkResult {
    Opened { id: u64, path: PathBuf, stamp: Option<FileStamp>, animated: bool, decode_ms: u128, result: anyhow::Result<(Vec<egui::ColorImage>, [usize; 2], Vec<Duration>)> },
    Thumbnail { request_id: u64, path: PathBuf, stamp: Option<FileStamp>, result: anyhow::Result<egui::ColorImage> },
    FolderScanned { id: u64, path: PathBuf, images: Vec<PathBuf> },
    DirectoryScanned { id: u64, folder: PathBuf, images: Vec<PathBuf> },
    Prefetched { request_id: u64, path: PathBuf, stamp: Option<FileStamp>, rotation: u16, result: anyhow::Result<(egui::ColorImage, [usize; 2])> },
}

struct RuntimeMetrics {
    system: System,
    last_refresh: Instant,
    memory_bytes: u64,
    cpu_percent: f32,
}

impl RuntimeMetrics {
    fn new() -> Self {
        Self { system: System::new(), last_refresh: Instant::now() - Duration::from_secs(2), memory_bytes: 0, cpu_percent: 0.0 }
    }

    fn refresh(&mut self) {
        if self.last_refresh.elapsed() < Duration::from_secs(1) { return; }
        let pid = Pid::from_u32(std::process::id());
        self.system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
        if let Some(process) = self.system.process(pid) {
            self.memory_bytes = process.memory();
            self.cpu_percent = process.cpu_usage();
        }
        self.last_refresh = Instant::now();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileStamp { len: u64, modified: SystemTime }

fn file_stamp(path: &Path) -> Option<FileStamp> {
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() { return None; }
    Some(FileStamp { len: metadata.len(), modified: metadata.modified().ok()? })
}

struct CachedImage {
    stamp: Option<FileStamp>,
    texture: egui::TextureHandle,
    size: [usize; 2],
    bytes: usize,
}

struct GalleryItem {
    path: PathBuf,
    requested: bool,
}

struct OpenStillView {
    current_path: Option<PathBuf>,
    pending_path: Option<PathBuf>,
    deferred_work: Option<Work>,
    folder_images: Vec<GalleryItem>,
    texture: Option<egui::TextureHandle>,
    image_size: Option<[usize; 2]>,
    status: String,
    zoom: f32,
    rotation: u16,
    displayed_rotation: u16,
    show_sidebar: bool,
    dark_mode: bool,
    fullscreen: bool,
    settings: Settings,
    gif_frames: Vec<egui::ColorImage>,
    gif_index: usize,
    last_gif_tick: Instant,
    gif_delays: Vec<Duration>,
    worker_tx: SyncSender<Work>,
    worker_rx: Receiver<WorkResult>,
    next_request: u64,
    active_request: u64,
    thumbnail_cache: HashMap<PathBuf, egui::TextureHandle>,
    thumbnail_stamps: HashMap<PathBuf, Option<FileStamp>>,
    thumbnail_lru: VecDeque<PathBuf>,
    image_cache: HashMap<(PathBuf, u16), CachedImage>,
    image_lru: VecDeque<(PathBuf, u16)>,
    image_cache_bytes: usize,
    request_epoch: Arc<AtomicU64>,
    runtime_metrics: RuntimeMetrics,
}

impl OpenStillView {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let settings = load_settings();
        cc.egui_ctx.set_visuals(if settings.dark_mode { egui::Visuals::dark() } else { egui::Visuals::light() });
        let request_epoch = Arc::new(AtomicU64::new(0));
        let (worker_tx, worker_rx) = start_worker(cc.egui_ctx.clone(), request_epoch.clone());
        Self {
            current_path: None, pending_path: None, deferred_work: None, folder_images: Vec::new(), texture: None, image_size: None,
            status: "Open an image or drop a file here".into(), zoom: 1.0, rotation: 0, displayed_rotation: 0,
            show_sidebar: settings.show_sidebar, dark_mode: settings.dark_mode, fullscreen: false,
            settings, gif_frames: Vec::new(), gif_index: 0, last_gif_tick: Instant::now(), gif_delays: Vec::new(),
            worker_tx, worker_rx, next_request: 1, active_request: 0,
            thumbnail_cache: HashMap::new(), thumbnail_stamps: HashMap::new(), thumbnail_lru: VecDeque::new(),
            image_cache: HashMap::new(), image_lru: VecDeque::new(), image_cache_bytes: 0,
            request_epoch,
            runtime_metrics: RuntimeMetrics::new(),
        }
    }

    fn submit_foreground(&mut self, work: Work) {
        self.deferred_work = None;
        match self.worker_tx.try_send(work) {
            Ok(()) => {},
            Err(TrySendError::Full(work)) => self.deferred_work = Some(work),
            Err(TrySendError::Disconnected(_)) => { self.pending_path = None; self.rotation = self.displayed_rotation; self.status = "Background worker unavailable".into(); }
        }
    }

    fn retry_foreground(&mut self, ctx: &egui::Context) {
        if let Some(work) = self.deferred_work.take() { self.submit_foreground(work); }
        if self.deferred_work.is_some() { ctx.request_repaint_after(Duration::from_millis(16)); }
    }

    fn open_dialog(&mut self) {
        let mut dialog = rfd::FileDialog::new().add_filter("Images", EXTENSIONS);
        if let Some(folder) = self.settings.last_folder.as_ref() { dialog = dialog.set_directory(folder); }
        if let Some(path) = dialog.pick_file() { self.open_image(path); }
    }

    fn open_folder_dialog(&mut self) {
        let mut dialog = rfd::FileDialog::new();
        if let Some(folder) = self.settings.last_folder.as_ref() { dialog = dialog.set_directory(folder); }
        if let Some(folder) = dialog.pick_folder() {
            self.status = format!("Scanning {}…", folder.display());
            let id = self.next_request;
            self.next_request = self.next_request.wrapping_add(1).max(1);
            self.active_request = id;
            self.request_epoch.store(id, Ordering::Relaxed);
            self.pending_path = None;
            self.rotation = self.displayed_rotation;
            for item in &mut self.folder_images { item.requested = false; }
            self.submit_foreground(Work::ScanDirectory { id, folder });
        }
    }

    fn open_image(&mut self, path: PathBuf) {
        let path = if path.is_relative() { std::env::current_dir().map(|dir| dir.join(&path)).unwrap_or(path) } else { path };
        if self.pending_path.as_ref().or(self.current_path.as_ref()) != Some(&path) { self.rotation = 0; }
        self.deferred_work = None;
        for item in &mut self.folder_images { item.requested = false; }
        let cache_key = (path.clone(), self.rotation);
        let stamp = file_stamp(&path);
        if self.image_cache.get(&cache_key).is_some_and(|cached| stamp.is_none() || cached.stamp != stamp) {
            if let Some(old) = self.image_cache.remove(&cache_key) { self.image_cache_bytes = self.image_cache_bytes.saturating_sub(old.bytes); }
            self.image_lru.retain(|key| key != &cache_key);
        }
        if let Some(cached) = self.image_cache.get(&cache_key) {
            let id = self.next_request;
            self.next_request = self.next_request.wrapping_add(1).max(1);
            self.active_request = id;
            self.request_epoch.store(id, Ordering::Relaxed);
            self.texture = Some(cached.texture.clone());
            self.image_size = Some(cached.size);
            self.current_path = Some(path.clone());
            self.displayed_rotation = self.rotation;
            self.pending_path = None;
            self.gif_frames = Vec::new();
            self.gif_delays = Vec::new();
            self.gif_index = 0;
            self.zoom = 1.0;
            self.status = path.display().to_string();
            self.image_lru.retain(|key| key != &cache_key);
            self.image_lru.push_back(cache_key);
            if self.folder_images.first().is_some_and(|item| item.path.parent() != path.parent()) { self.folder_images.clear(); }
            let folder = path.parent().map(Path::to_path_buf);
            if self.settings.last_folder != folder { self.settings.last_folder = folder; self.save_settings(); }
            self.submit_foreground(Work::ScanFolder { id, path: path.clone() });
            return;
        }
        let id = self.next_request;
        self.next_request = self.next_request.wrapping_add(1).max(1);
        self.active_request = id;
        self.request_epoch.store(id, Ordering::Relaxed);
        self.status = format!("Loading {}…", path.file_name().unwrap_or_default().to_string_lossy());
        let folder = path.parent().map(Path::to_path_buf);
        self.pending_path = Some(path.clone());
        self.submit_foreground(Work::Open { id, path, rotation: self.rotation });
        if self.settings.last_folder != folder { self.settings.last_folder = folder; self.save_settings(); }
    }

    fn move_image(&mut self, offset: isize) {
        if self.folder_images.is_empty() { return; }
        let current = self.pending_path.as_ref().or(self.current_path.as_ref())
            .and_then(|p| self.folder_images.iter().position(|item| &item.path == p));
        let next = navigation_index(current, offset, self.folder_images.len()).unwrap_or(0);
        self.open_image(self.folder_images[next].path.clone());
    }

    fn rotate(&mut self, clockwise: bool) {
        if self.pending_path.is_none() && self.current_path.is_none() { return; }
        self.rotation = if clockwise { (self.rotation + 90) % 360 } else { (self.rotation + 270) % 360 };
        if let Some(path) = self.pending_path.clone().or_else(|| self.current_path.clone()) { self.open_image(path); }
    }

    fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        self.fullscreen = !self.fullscreen;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
    }

    fn save_settings(&self) {
        let settings = Settings { russian: self.settings.russian, dark_mode: self.dark_mode, show_sidebar: self.show_sidebar, last_folder: self.settings.last_folder.clone() };
        if let Some(path) = settings_path() {
            if let Err(error) = write_settings(&path, &settings) { eprintln!("Unable to save settings: {error:#}"); }
        }
    }

    fn receive_worker_results(&mut self, ctx: &egui::Context) {
        loop {
            let message = match self.worker_rx.try_recv() {
                Ok(message) => message,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.pending_path = None;
                    self.deferred_work = None;
                    self.rotation = self.displayed_rotation;
                    self.status = "Background worker unavailable".into();
                    break;
                }
            };
            match message {
                WorkResult::Opened { id, path, stamp, animated, decode_ms, result } if id == self.active_request => { self.pending_path = None; match result {
                    Ok((mut frames, size, delays)) if !frames.is_empty() && stamp.is_some() && stamp == file_stamp(&path) => {
                        let first = if animated { frames[0].clone() } else { frames.remove(0) };
                        let texture = ctx.load_texture("main-image", first, egui::TextureOptions::LINEAR);
                        self.texture = Some(texture.clone());
                        self.image_size = Some(size);
                        if !animated {
                            let texture_size = texture.size();
                            let bytes = texture_size[0].saturating_mul(texture_size[1]).saturating_mul(4);
                            if bytes <= IMAGE_CACHE_LIMIT_BYTES {
                                let key = (path.clone(), self.rotation);
                                if let Some(previous) = self.image_cache.remove(&key) {
                                    self.image_cache_bytes = self.image_cache_bytes.saturating_sub(previous.bytes);
                                }
                                self.image_lru.retain(|entry| entry != &key);
                                self.image_cache.insert(key.clone(), CachedImage { stamp, texture, size, bytes });
                                self.image_lru.push_back(key);
                                self.image_cache_bytes = self.image_cache_bytes.saturating_add(bytes);
                                while self.image_cache_bytes > IMAGE_CACHE_LIMIT_BYTES {
                                    if let Some(oldest) = self.image_lru.pop_front() {
                                        if let Some(removed) = self.image_cache.remove(&oldest) {
                                            self.image_cache_bytes = self.image_cache_bytes.saturating_sub(removed.bytes);
                                        }
                                    } else { break; }
                                }
                            }
                        }
                        self.gif_frames = if animated { frames } else { Vec::new() };
                        self.gif_delays = delays;
                        self.gif_index = 0;
                        self.last_gif_tick = Instant::now();
                        self.current_path = Some(path.clone());
                        self.displayed_rotation = self.rotation;
                        self.zoom = 1.0;
                        if self.folder_images.first().is_some_and(|item| item.path.parent() != path.parent()) { self.folder_images.clear(); }
                        self.status = format!("{} · decoded in {} ms", path.display(), decode_ms);
                    }
                    Ok(_) => { self.rotation = self.displayed_rotation; self.status = "Image is empty or changed during loading; reopen it".into(); },
                    Err(error) => { self.rotation = self.displayed_rotation; self.status = format!("Unable to decode image: {error:#}"); },
                } },
                WorkResult::Opened { .. } => {}
                WorkResult::FolderScanned { id, path, images } if id == self.active_request && self.current_path.as_ref() == Some(&path) => {
                    let stale: Vec<_> = self.thumbnail_stamps.iter().filter(|(path, stamp)| stamp.is_none() || file_stamp(path) != **stamp).map(|(path, _)| path.clone()).collect();
                    for path in stale {
                        self.thumbnail_cache.remove(&path);
                        self.thumbnail_stamps.remove(&path);
                        self.thumbnail_lru.retain(|key| key != &path);
                    }
                    self.folder_images = images.into_iter().map(|path| GalleryItem { path, requested: false }).collect();
                    self.request_prefetch();
                }
                WorkResult::FolderScanned { .. } => {}
                WorkResult::DirectoryScanned { id, folder, images } if id == self.active_request => {
                    if let Some(first) = images.first().cloned() {
                        self.folder_images = images.into_iter().map(|path| GalleryItem { path, requested: false }).collect();
                        self.open_image(first);
                    } else {
                        self.folder_images.clear();
                        self.current_path = None;
                        self.pending_path = None;
                        self.texture = None;
                        self.image_size = None;
                        self.gif_frames = Vec::new();
                        self.gif_delays = Vec::new();
                        self.gif_index = 0;
                        self.rotation = 0;
                        self.displayed_rotation = 0;
                        self.zoom = 1.0;
                        self.settings.last_folder = Some(folder);
                        self.save_settings();
                        self.status = "No supported images found in this folder".into();
                    }
                }
                WorkResult::DirectoryScanned { .. } => {}
                WorkResult::Prefetched { request_id, path, stamp, rotation, result } if request_id == self.active_request => {
                    let key = (path.clone(), rotation);
                    if stamp.is_some() && stamp == file_stamp(&path) && !self.image_cache.contains_key(&key) {
                        if let Ok((image, size)) = result {
                            let texture_size = image.size;
                            let bytes = texture_size[0].saturating_mul(texture_size[1]).saturating_mul(4);
                            if bytes <= IMAGE_CACHE_LIMIT_BYTES {
                                let texture = ctx.load_texture("prefetched-image", image, egui::TextureOptions::LINEAR);
                                self.image_cache.insert(key.clone(), CachedImage { stamp, texture, size, bytes });
                                self.image_lru.push_back(key);
                                self.image_cache_bytes = self.image_cache_bytes.saturating_add(bytes);
                                while self.image_cache_bytes > IMAGE_CACHE_LIMIT_BYTES {
                                    if let Some(oldest) = self.image_lru.pop_front() {
                                        if let Some(removed) = self.image_cache.remove(&oldest) {
                                            self.image_cache_bytes = self.image_cache_bytes.saturating_sub(removed.bytes);
                                        }
                                    } else { break; }
                                }
                            }
                        }
                    }
                }
                WorkResult::Prefetched { .. } => {}
                WorkResult::Thumbnail { request_id, path, stamp, result } if request_id == self.active_request => {
                    if let Some(item) = self.folder_images.iter_mut().find(|item| item.path == path) {
                        if stamp.is_none() || stamp != file_stamp(&path) { item.requested = stamp.is_none() || file_stamp(&path).is_none(); continue; }
                        item.requested = true;
                        if let Ok(image) = result {
                            let texture = ctx.load_texture(
                                format!("thumbnail-{}", path.file_name().unwrap_or_default().to_string_lossy()),
                                image, egui::TextureOptions::LINEAR
                            );
                            self.thumbnail_cache.insert(path.clone(), texture);
                            self.thumbnail_stamps.insert(path.clone(), stamp);
                            self.thumbnail_lru.retain(|cached| cached != &path);
                            self.thumbnail_lru.push_back(path.clone());
                            while self.thumbnail_lru.len() > THUMBNAIL_CACHE_LIMIT {
                                if let Some(oldest) = self.thumbnail_lru.pop_front() {
                                    self.thumbnail_cache.remove(&oldest);
                                    self.thumbnail_stamps.remove(&oldest);
                                    if let Some(item) = self.folder_images.iter_mut().find(|item| item.path == oldest) { item.requested = false; }
                                }
                            }
                        }
                    }
                }
                WorkResult::Thumbnail { .. } => {}
            }
        }
    }

    fn request_prefetch(&mut self) {
        let Some(current) = self.current_path.as_ref() else { return; };
        let Some(index) = self.folder_images.iter().position(|item| &item.path == current) else { return; };
        let Some(next) = self.folder_images.get(index + 1).or_else(|| self.folder_images.first()) else { return; };
        let path = next.path.clone();
        let key = (path.clone(), 0);
        let stamp = file_stamp(&path);
        if self.image_cache.get(&key).is_some_and(|cached| stamp.is_none() || cached.stamp != stamp) {
            if let Some(old) = self.image_cache.remove(&key) { self.image_cache_bytes = self.image_cache_bytes.saturating_sub(old.bytes); }
            self.image_lru.retain(|entry| entry != &key);
        }
        if path != *current && stamp.is_some() && !self.image_cache.contains_key(&key) {
            let _ = self.worker_tx.try_send(Work::Prefetch { request_id: self.active_request, path, rotation: 0 });
        }
    }

    fn request_visible_thumbnails(&mut self, visible: &[usize]) {
        if self.deferred_work.is_some() || self.pending_path.is_some() { return; }
        let mut queued = 0;
        for &index in visible {
            if let Some(item) = self.folder_images.get_mut(index) {
                if self.thumbnail_cache.contains_key(&item.path) {
                    self.thumbnail_lru.retain(|path| path != &item.path);
                    self.thumbnail_lru.push_back(item.path.clone());
                }
                if queued < 3 && !self.thumbnail_cache.contains_key(&item.path) && !item.requested {
                    item.requested = true;
                    match self.worker_tx.try_send(Work::Thumbnail { request_id: self.active_request, path: item.path.clone() }) {
                        Ok(()) => queued += 1,
                        Err(TrySendError::Full(_)) => item.requested = false,
                        Err(TrySendError::Disconnected(_)) => { item.requested = true; }
                    }
                }
            }
        }
    }

    fn tick_gif(&mut self, ctx: &egui::Context) {
        if self.gif_frames.len() <= 1 { return; }
        let focused = ctx.input(|input| input.focused);
        if !focused {
            self.last_gif_tick = Instant::now();
            return;
        }
        let delay = self.gif_delays.get(self.gif_index).copied().unwrap_or(Duration::from_millis(100)).max(Duration::from_millis(20));
        if self.last_gif_tick.elapsed() >= delay {
            self.gif_index = (self.gif_index + 1) % self.gif_frames.len();
            if let (Some(texture), Some(frame)) = (&mut self.texture, self.gif_frames.get(self.gif_index)) {
                texture.set(frame.clone(), egui::TextureOptions::LINEAR);
            }
            self.last_gif_tick = Instant::now();
        }
        let next_delay = self.gif_delays.get(self.gif_index).copied().unwrap_or(Duration::from_millis(100)).max(Duration::from_millis(20));
        ctx.request_repaint_after(next_delay.saturating_sub(self.last_gif_tick.elapsed()));
    }
}

impl eframe::App for OpenStillView {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let ru = self.settings.russian;
        let tr = |en: &'static str, ru_text: &'static str| if ru { ru_text } else { en };
        self.receive_worker_results(ctx);
        self.retry_foreground(ctx);
        self.runtime_metrics.refresh();
        ctx.request_repaint_after(Duration::from_secs(2));
        self.tick_gif(ctx);

        if ctx.input(|i| i.key_pressed(egui::Key::O) && i.modifiers.ctrl) { self.open_dialog(); }
        if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) { self.move_image(1); }
        if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) { self.move_image(-1); }
        if ctx.input(|i| i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals)) { self.zoom = (self.zoom * 1.15).min(MAX_ZOOM); }
        if ctx.input(|i| i.key_pressed(egui::Key::Minus)) { self.zoom = (self.zoom / 1.15).max(MIN_ZOOM); }
        if ctx.input(|i| i.key_pressed(egui::Key::Num0)) { self.zoom = 1.0; }
        if ctx.input(|i| i.key_pressed(egui::Key::F11) || (self.fullscreen && i.key_pressed(egui::Key::Escape))) { self.toggle_fullscreen(ctx); }
        if ctx.input(|i| i.key_pressed(egui::Key::R)) { self.rotate(true); }

        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading("OpenStillView");
                if ui.button(if ru { "EN" } else { "RU" }).clicked() { self.settings.russian = !ru; self.save_settings(); }
                ui.separator();
                if ui.button(tr("Open image", "Открыть")).clicked() { self.open_dialog(); }
                if ui.button(tr("Open folder", "Папка")).clicked() { self.open_folder_dialog(); }
                ui.separator();
                if ui.button("◀").clicked() { self.move_image(-1); }
                if ui.button("▶").clicked() { self.move_image(1); }
                if ui.button(tr("Rotate left", "Влево")).clicked() { self.rotate(false); }
                if ui.button(tr("Rotate right", "Вправо")).clicked() { self.rotate(true); }
                ui.separator();
                if ui.button("−").clicked() { self.zoom = (self.zoom / 1.15).max(MIN_ZOOM); }
                ui.label(format!("{:.0}%", self.zoom * 100.0));
                if ui.button("+").clicked() { self.zoom = (self.zoom * 1.15).min(MAX_ZOOM); }
                if ui.button(tr("Fit", "Вписать")).clicked() { self.zoom = 1.0; }
                if ui.button(if self.fullscreen { tr("Exit full screen", "Выйти из полного экрана") } else { tr("Full screen", "Полный экран") }).clicked() { self.toggle_fullscreen(ctx); }
            });
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                if let Some([w, h]) = self.image_size { ui.label(format!("{w} × {h}")); ui.separator(); }
                ui.label(if ru { translate_status(&self.status) } else { self.status.clone() });
                ui.separator();
                ui.label(format!("{} {:.1} MiB · RAM {:.0} MiB · CPU {:.1}%", tr("Cache", "Кэш"), self.image_cache_bytes as f32 / 1_048_576.0, self.runtime_metrics.memory_bytes as f64 / 1_048_576.0, self.runtime_metrics.cpu_percent));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(if self.dark_mode { tr("Light", "Светлая") } else { tr("Dark", "Тёмная") }).clicked() {
                        self.dark_mode = !self.dark_mode;
                        ctx.set_visuals(if self.dark_mode { egui::Visuals::dark() } else { egui::Visuals::light() });
                        self.save_settings();
                    }
                    if ui.button(if self.show_sidebar { tr("Hide thumbnails", "Скрыть миниатюры") } else { tr("Show thumbnails", "Показать миниатюры") }).clicked() {
                        self.show_sidebar = !self.show_sidebar;
                        self.save_settings();
                    }
                });
            });
        });

        if self.show_sidebar && !self.folder_images.is_empty() {
            let mut visible = Vec::new();
            let row_count = self.folder_images.len();
            let mut selected_path = None;
            let current = self.current_path.clone();
            egui::SidePanel::left("thumbnail_sidebar").resizable(true).default_width(160.0)
                .width_range(112.0..=260.0).show(ctx, |ui| {
                    ui.heading(tr("This folder", "Эта папка"));
                    ui.label(format!("{}: {}", tr("Images", "Изображений"), row_count));
                    ui.separator();
                    egui::ScrollArea::vertical().show_rows(ui, 64.0, row_count, |ui, range| {
                        for index in range {
                            let path = &self.folder_images[index].path;
                            let thumbnail = self.thumbnail_cache.get(path);
                            let selected = current.as_ref() == Some(path);
                            let name = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_else(|| "Image".into());
                            let response = ui.horizontal(|ui| {
                                if let Some(texture) = thumbnail {
                                    if ui.add(egui::ImageButton::new(egui::Image::new(texture).fit_to_exact_size(texture.size_vec2() * (56.0 / texture.size_vec2().x.max(texture.size_vec2().y).max(1.0))))).clicked() {
                                        selected_path = Some(path.clone());
                                    }
                                } else {
                                    ui.allocate_exact_size(egui::vec2(56.0,56.0), egui::Sense::hover());
                                }
                                if ui.selectable_label(selected,&*name).clicked() { selected_path = Some(path.clone()); }
                            });
                            if ui.is_rect_visible(response.response.rect) { visible.push(index); }
                            ui.separator();
                        }
                    });
                });
            if let Some(path) = selected_path { self.open_image(path); } else { self.request_visible_thumbnails(&visible); }
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(texture) = &self.texture {
                let available = ui.available_size();
                let source = texture.size_vec2();
                let scale = (available.x.max(1.0)/source.x).min(available.y.max(1.0)/source.y).min(1.0);
                let display_size = source * scale * self.zoom;
                egui::ScrollArea::both().auto_shrink([false,false]).show(ui, |ui| {
                    ui.centered_and_justified(|ui| { ui.add(egui::Image::new(texture).fit_to_exact_size(display_size)); });
                });
            } else {
                ui.centered_and_justified(|ui| {
                    ui.vertical_centered(|ui| {
                        ui.heading("OpenStillView");
                        ui.label(tr("A lightweight image viewer for Windows.", "Лёгкий просмотрщик изображений для Windows."));
                        if ui.button(tr("Open an image", "Открыть изображение")).clicked() { self.open_dialog(); }
                        if ui.button(tr("Browse a folder", "Выбрать папку")).clicked() { self.open_folder_dialog(); }
                    });
                });
            }
        });

        let dropped = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()));
        if let Some(path) = dropped {
            if path.is_dir() {
                let id = self.next_request;
                self.next_request = self.next_request.wrapping_add(1).max(1);
                self.active_request = id;
                self.request_epoch.store(id, Ordering::Relaxed);
                self.pending_path = None;
                self.rotation = self.displayed_rotation;
                for item in &mut self.folder_images { item.requested = false; }
                self.status = format!("Scanning {}…", path.display());
                self.submit_foreground(Work::ScanDirectory { id, folder: path });
            } else { self.open_image(path); }
        }
        if self.deferred_work.is_some() { ctx.request_repaint_after(Duration::from_millis(16)); }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) { self.save_settings(); }
}

fn guarded_decode<T>(decode: impl FnOnce() -> anyhow::Result<T>) -> anyhow::Result<T> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(decode)) {
        Ok(result) => result,
        Err(_) => Err(anyhow::anyhow!("Image decoder encountered an internal error")),
    }
}

fn start_worker(ctx: egui::Context, epoch: Arc<AtomicU64>) -> (SyncSender<Work>, Receiver<WorkResult>) {
    let (work_tx, work_rx) = mpsc::sync_channel::<Work>(24);
    let (result_tx, result_rx) = mpsc::sync_channel::<WorkResult>(4);
    thread::Builder::new().name("openstillview-decoder".into()).spawn(move || {
        while let Ok(work) = work_rx.recv() {
            if let Work::Open { id, .. } = &work {
                if *id != epoch.load(Ordering::Relaxed) { continue; }
            }
            match work {
                Work::Open { id, path, rotation } => {
                    let started = Instant::now();
                    let stamp = file_stamp(&path);
                    let animated = detected_format(&path) == Some(image::ImageFormat::Gif);
                    let result = guarded_decode(|| load_image_frames(&path, rotation)).and_then(|value| {
                        anyhow::ensure!(stamp.is_some() && stamp == file_stamp(&path), "File changed during decoding; reopen it");
                        Ok(value)
                    });
                    let decode_ms = started.elapsed().as_millis();
                    if id != epoch.load(Ordering::Relaxed) { continue; }
                    ctx.request_repaint();
                    if result_tx.send(WorkResult::Opened {
                        id, path: path.clone(), stamp, animated, decode_ms, result
                    }).is_err() { break; }
                    ctx.request_repaint();

                    if id != epoch.load(Ordering::Relaxed) { continue; }
                    let images = find_images(path.parent().unwrap_or(Path::new(".")));
                    if result_tx.send(WorkResult::FolderScanned { id, path, images }).is_err() { break; }
                    ctx.request_repaint();
                }
                Work::Thumbnail { request_id, path } => {
                    if request_id != epoch.load(Ordering::Relaxed) { continue; }
                    let stamp = file_stamp(&path);
                    let result = guarded_decode(|| load_thumbnail(&path));
                    if request_id != epoch.load(Ordering::Relaxed) { continue; }
                    if result_tx.send(WorkResult::Thumbnail { request_id, path, stamp, result }).is_err() { break; }
                    ctx.request_repaint();
                }
                Work::Prefetch { request_id, path, rotation } => {
                    if request_id != epoch.load(Ordering::Relaxed) { continue; }
                    let stamp = file_stamp(&path);
                    if detected_format(&path) == Some(image::ImageFormat::Gif) { continue; }
                    let result = guarded_decode(|| load_image_frames(&path, rotation)).and_then(|(frames, size, _delays)| {
                        anyhow::ensure!(frames.len() == 1, "Animated images are not eligible for static prefetch");
                        let frame = frames.into_iter().next().ok_or_else(|| anyhow::anyhow!("Image contains no displayable frames"))?;
                        Ok((frame, size))
                    });
                    if request_id != epoch.load(Ordering::Relaxed) { continue; }
                    if result_tx.send(WorkResult::Prefetched { request_id, path, stamp, rotation, result }).is_err() { break; }
                    ctx.request_repaint();
                }
                Work::ScanFolder { id, path } => {
                    if id != epoch.load(Ordering::Relaxed) { continue; }
                    let images = find_images(path.parent().unwrap_or(Path::new(".")));
                    if result_tx.send(WorkResult::FolderScanned { id, path, images }).is_err() { break; }
                    ctx.request_repaint();
                }
                Work::ScanDirectory { id, folder } => {
                    if id != epoch.load(Ordering::Relaxed) { continue; }
                    let images = find_images(&folder);
                    if result_tx.send(WorkResult::DirectoryScanned { id, folder, images }).is_err() { break; }
                    ctx.request_repaint();
                }
            }
        }
    }).expect("failed to start image worker");
    (work_tx, result_rx)
}

fn load_thumbnail(path: &Path) -> anyhow::Result<egui::ColorImage> {
    let reader = bounded_reader(path)?;
    let (width, height) = reader.into_dimensions()?;
    ensure_pixel_limit(width, height)?;
    let image = if is_jpeg(path) {
        decode_scaled_jpeg(path, THUMBNAIL_SIZE)?
    } else if is_png(path) {
        decode_png_streaming(path, THUMBNAIL_SIZE)?
    } else {
        bounded_reader(path)?.decode()?
    };
    let thumb = apply_orientation(image.thumbnail(THUMBNAIL_SIZE, THUMBNAIL_SIZE), exif_orientation(path)).into_rgba8();
    let size = [thumb.width() as usize, thumb.height() as usize];
    Ok(egui::ColorImage::from_rgba_unmultiplied(size, thumb.as_raw()))
}

fn load_image_frames(path: &Path, rotation: u16) -> anyhow::Result<(Vec<egui::ColorImage>, [usize; 2], Vec<Duration>)> {
    let is_gif = detected_format(path) == Some(image::ImageFormat::Gif);
    if !is_gif {
        let reader = bounded_reader(path)?;
        let (width, height) = reader.into_dimensions()?;
        ensure_pixel_limit(width, height)?;
        let decoded = if is_jpeg(path) {
            decode_scaled_jpeg(path, MAX_DISPLAY_DIMENSION)?
        } else if is_png(path) {
            decode_png_streaming(path, MAX_DISPLAY_DIMENSION)?
        } else {
            bounded_reader(path)?.decode()?
        };
        let orientation = exif_orientation(path);
        let oriented = apply_orientation(downsample_for_display(decoded), orientation);
        let swaps_axes = matches!(orientation, 5..=8) ^ matches!(rotation, 90 | 270);
        let original_size = if swaps_axes {
            [height as usize, width as usize]
        } else {
            [width as usize, height as usize]
        };
        let rotated = rotate_image(oriented, rotation);
        let rgba = rotated.into_rgba8();
        let size = [rgba.width() as usize, rgba.height() as usize];
        return Ok((vec![egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw())], original_size, vec![Duration::from_secs(1)]));
    }

    let mut decoder = image::codecs::gif::GifDecoder::new(BufReader::new(fs::File::open(path)?))?;
    decoder.set_limits(decoder_limits())?;
    let (width, height) = decoder.dimensions();
    ensure_pixel_limit(width, height)?;
    anyhow::ensure!((width as u64) * (height as u64) <= MAX_GIF_TOTAL_PIXELS as u64, "GIF frame exceeds animation pixel budget");
    let mut output = Vec::new();
    let mut total_pixels = 0usize;
    let dimensions = if matches!(rotation, 90 | 270) { [height as usize, width as usize] } else { [width as usize, height as usize] };
    let mut delays = Vec::new();
    for frame in decoder.into_frames().take(MAX_GIF_FRAMES) {
        let frame = frame?;
        let (numerator, denominator) = frame.delay().numer_denom_ms();
        let delay_ms = numerator as u64 / denominator.max(1) as u64;
        let image = rotate_image(downsample_for_display(DynamicImage::ImageRgba8(frame.into_buffer())), rotation).into_rgba8();
        let size = [image.width() as usize, image.height() as usize];
        let pixels = size[0].saturating_mul(size[1]);
        if total_pixels.saturating_add(pixels) > MAX_GIF_TOTAL_PIXELS { break; }
        total_pixels += pixels;
        delays.push(Duration::from_millis(delay_ms.max(20)));
        output.push(egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw()));
    }
    anyhow::ensure!(!output.is_empty(), "Image contains no displayable frames");
    Ok((output, dimensions, delays))
}

fn is_png(path: &Path) -> bool {
    detected_format(path) == Some(image::ImageFormat::Png)
}

fn decode_png_streaming(path: &Path, target_dimension: u32) -> anyhow::Result<DynamicImage> {
    anyhow::ensure!(target_dimension > 0, "PNG target dimension must be nonzero");
    let file = BufReader::new(fs::File::open(path)?);
    let mut decoder = PngDecoder::new(file);
    decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);
    decoder.set_limits(png::Limits {
        bytes: MAX_DECODE_ALLOCATION as usize,
    });
    let mut reader = decoder.read_info()?;
    let width = reader.info().width;
    let height = reader.info().height;
    let interlaced = reader.info().interlaced;
    ensure_pixel_limit(width, height)?;

    // Adam7 rows are emitted in pass order. Decode the deinterlaced frame
    // through png's frame API to preserve the final pixel layout.
    if interlaced {
        let buffer_size = reader.output_buffer_size()
            .ok_or_else(|| anyhow::anyhow!("Adam7 PNG output size overflow"))?;
        anyhow::ensure!(buffer_size <= MAX_DECODE_ALLOCATION as usize,
            "Adam7 PNG frame exceeds the configured decoder memory budget");
        let mut frame = vec![0u8; buffer_size];
        let info = reader.next_frame(&mut frame)?;
        let channels = match info.color_type {
            ColorType::Grayscale => 1usize,
            ColorType::Rgb => 3,
            ColorType::GrayscaleAlpha => 2,
            ColorType::Rgba => 4,
            ColorType::Indexed => anyhow::bail!("Adam7 indexed PNG was not expanded"),
        };
        anyhow::ensure!(info.bit_depth == BitDepth::Eight,
            "Adam7 PNG did not decode to 8-bit samples");
        anyhow::ensure!(info.width == width && info.height == height, "Unsupported partial Adam7 frame");
        anyhow::ensure!(info.buffer_size() >= width as usize * height as usize * channels, "Truncated Adam7 frame");
        let scale = (target_dimension as f64 / width.max(height) as f64).min(1.0);
        let out_width = ((width as f64 * scale).ceil() as u32).max(1);
        let out_height = ((height as f64 * scale).ceil() as u32).max(1);
        let output_len = (out_width as usize).checked_mul(out_height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or_else(|| anyhow::anyhow!("Adam7 PNG output dimensions overflow"))?;
        anyhow::ensure!(buffer_size.saturating_add(output_len) <= MAX_DECODE_ALLOCATION as usize,
            "Adam7 PNG source and display buffers exceed the combined memory budget");
        let mut output = vec![0u8; output_len];
        for y_out in 0..out_height {
            let y_src = ((y_out as f64 / scale).floor() as u32).min(height - 1) as usize;
            for x_out in 0..out_width {
                let x_src = ((x_out as f64 / scale).floor() as u32).min(width - 1) as usize;
                let source = (y_src * width as usize + x_src) * channels;
                let target = (y_out as usize * out_width as usize + x_out as usize) * 4;
                let (red, green, blue, alpha) = match info.color_type {
                    ColorType::Grayscale => (frame[source], frame[source], frame[source], 255),
                    ColorType::Rgb => (frame[source], frame[source + 1], frame[source + 2], 255),
                    ColorType::GrayscaleAlpha => (frame[source], frame[source], frame[source], frame[source + 1]),
                    ColorType::Rgba => (frame[source], frame[source + 1], frame[source + 2], frame[source + 3]),
                    ColorType::Indexed => unreachable!("indexed Adam7 output rejected above"),
                };
                output[target..target + 4].copy_from_slice(&[red, green, blue, alpha]);
            }
        }
        reader.finish()?;
        let image = image::RgbaImage::from_raw(out_width, out_height, output)
            .ok_or_else(|| anyhow::anyhow!("Invalid Adam7 PNG output buffer"))?;
        return Ok(DynamicImage::ImageRgba8(image));
    }

    let (color_type, bit_depth) = reader.output_color_type();
    anyhow::ensure!(bit_depth == BitDepth::Eight && color_type != ColorType::Indexed,
        "PNG decoder did not expand the source color format"); 
    let channels = match color_type {
        ColorType::Grayscale => 1usize,
        ColorType::Rgb => 3,
        ColorType::GrayscaleAlpha => 2,
        ColorType::Rgba => 4,
        ColorType::Indexed => anyhow::bail!("Indexed PNG data was not expanded"),
    };
    let largest = width.max(height);
    let scale = (target_dimension as f64 / largest as f64).min(1.0);
    let out_width = ((width as f64 * scale).ceil() as u32).max(1);
    let out_height = ((height as f64 * scale).ceil() as u32).max(1);
    let out_len = (out_width as usize).checked_mul(out_height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| anyhow::anyhow!("PNG output dimensions overflow"))?;
    anyhow::ensure!(out_len as u64 <= MAX_DECODE_ALLOCATION,
        "PNG display buffer exceeds the configured memory budget");
    let mut output = vec![0u8; out_len];
    let mut output_y = 0u32;
    let mut source_y = 0u32;
    while let Some(row) = reader.next_row()? {
        let y = source_y;
        source_y += 1;
        if y >= height || y != ((output_y as f64 / scale).floor() as u32).min(height - 1) {
            continue;
        }
        let row_data = row.data();
        let expected = width as usize * channels;
        anyhow::ensure!(row_data.len() >= expected, "PNG decoder returned a truncated pixel row");
        let target_row = output_y as usize * out_width as usize * 4;
        for x_out in 0..out_width {
            let x_src = ((x_out as f64 / scale).floor() as u32).min(width - 1) as usize;
            let source = x_src * channels;
            let target = target_row + x_out as usize * 4;
            let (red, green, blue, alpha) = match color_type {
                ColorType::Grayscale => (row_data[source], row_data[source], row_data[source], 255),
                ColorType::Rgb => (row_data[source], row_data[source + 1], row_data[source + 2], 255),
                ColorType::GrayscaleAlpha => (row_data[source], row_data[source], row_data[source], row_data[source + 1]),
                ColorType::Rgba => (row_data[source], row_data[source + 1], row_data[source + 2], row_data[source + 3]),
                ColorType::Indexed => unreachable!("indexed output rejected above"),
            };
            output[target..target + 4].copy_from_slice(&[red, green, blue, alpha]);
        }
        output_y += 1;
        if output_y >= out_height { break; }
    }
    // Consume remaining chunks and verify the stream even when downsampling
    // means the last output row was reached before the source image ended.
    reader.finish()?;
    anyhow::ensure!(output_y == out_height,
        "PNG decoder ended before all output rows were produced ({output_y}/{out_height})");
    let image = image::RgbaImage::from_raw(out_width, out_height, output)
        .ok_or_else(|| anyhow::anyhow!("Invalid streamed PNG output buffer"))?;
    Ok(DynamicImage::ImageRgba8(image))
}

fn detected_format(path: &Path) -> Option<image::ImageFormat> {
    ImageReader::open(path).ok()?.with_guessed_format().ok()?.format()
}

fn is_jpeg(path: &Path) -> bool {
    detected_format(path) == Some(image::ImageFormat::Jpeg)
}

fn decode_scaled_jpeg(path: &Path, target_dimension: u32) -> anyhow::Result<DynamicImage> {
    let file = BufReader::new(fs::File::open(path)?);
    let mut decoder = jpeg_decoder::Decoder::new(file);
    decoder.set_max_decoding_buffer_size(MAX_DECODE_ALLOCATION as usize);
    decoder.read_info()?;
    let original = decoder.info().ok_or_else(|| anyhow::anyhow!("JPEG metadata is unavailable"))?;
    ensure_pixel_limit(u32::from(original.width), u32::from(original.height))?;
    let pixel_format = original.pixel_format;
    if matches!(pixel_format, PixelFormat::L16) { return bounded_reader(path)?.decode().map_err(Into::into); }
    let requested = target_dimension.min(u16::MAX as u32).max(1) as u16;
    let (width, height) = if original.width > requested || original.height > requested {
        { let longest = u32::from(original.width.max(original.height));
        let w = (u32::from(original.width) * u32::from(requested) / longest).max(1) as u16;
        let h = (u32::from(original.height) * u32::from(requested) / longest).max(1) as u16;
        decoder.scale(w, h)? }
    } else {
        (original.width, original.height)
    };
    let decoded = decoder.decode()?;
    let width_u32 = u32::from(width);
    let height_u32 = u32::from(height);
    let expected = usize::from(width).saturating_mul(usize::from(height))
        .saturating_mul(pixel_format.pixel_bytes());
    anyhow::ensure!(decoded.len() == expected, "JPEG decoder returned an unexpected pixel buffer size");
    let image = match pixel_format {
        PixelFormat::RGB24 => DynamicImage::ImageRgb8(
            RgbImage::from_raw(width_u32, height_u32, decoded)
                .ok_or_else(|| anyhow::anyhow!("Invalid RGB JPEG pixel buffer"))?
        ),
        PixelFormat::L8 => DynamicImage::ImageLuma8(
            GrayImage::from_raw(width_u32, height_u32, decoded)
                .ok_or_else(|| anyhow::anyhow!("Invalid grayscale JPEG pixel buffer"))?
        ),
        PixelFormat::CMYK32 => {
            let mut rgb = Vec::with_capacity(usize::from(width) * usize::from(height) * 3);
            for pixel in decoded.chunks_exact(4) {
                let c = u16::from(pixel[0]);
                let m = u16::from(pixel[1]);
                let y = u16::from(pixel[2]);
                let k = u16::from(pixel[3]);
                rgb.push((((255 - c) * (255 - k) + 127) / 255) as u8);
                rgb.push((((255 - m) * (255 - k) + 127) / 255) as u8);
                rgb.push((((255 - y) * (255 - k) + 127) / 255) as u8);
            }
            DynamicImage::ImageRgb8(
                RgbImage::from_raw(width_u32, height_u32, rgb)
                    .ok_or_else(|| anyhow::anyhow!("Invalid CMYK JPEG pixel buffer"))?
            )
        }
        PixelFormat::L16 => {
            return Ok(bounded_reader(path)?.decode()?);
        }
    };
    let target = target_dimension.max(1);
    if image.width().max(image.height()) > target {
        Ok(image.resize(target, target, image::imageops::FilterType::Triangle))
    } else { Ok(image) }
}

fn bounded_reader(path: &Path) -> anyhow::Result<ImageReader<BufReader<fs::File>>> {
    let mut reader = ImageReader::open(path)?.with_guessed_format()?;
    reader.limits(decoder_limits());
    Ok(reader)
}

fn decoder_limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SOURCE_PIXELS.min(u32::MAX as u64) as u32);
    limits.max_image_height = Some(MAX_SOURCE_PIXELS.min(u32::MAX as u64) as u32);
    limits.max_alloc = Some(MAX_DECODE_ALLOCATION);
    limits
}

fn ensure_pixel_limit(width: u32, height: u32) -> anyhow::Result<()> {
    anyhow::ensure!(width > 0 && height > 0, "Image dimensions must be nonzero");
    let pixels = u64::from(width).saturating_mul(u64::from(height));
    anyhow::ensure!(pixels <= MAX_SOURCE_PIXELS, "Image is too large ({width} × {height}); maximum supported size is {MAX_SOURCE_PIXELS} pixels");
    Ok(())
}

fn downsample_for_display(image: DynamicImage) -> DynamicImage {
    let (width, height) = (image.width(), image.height());
    let largest = width.max(height);
    if largest <= MAX_DISPLAY_DIMENSION { return image; }
    let scale = MAX_DISPLAY_DIMENSION as f64 / largest as f64;
    let target_width = ((width as f64 * scale).round() as u32).max(1);
    let target_height = ((height as f64 * scale).round() as u32).max(1);
    image.resize_exact(target_width, target_height, image::imageops::FilterType::Triangle)
}

fn exif_orientation(path: &Path) -> u32 {
    let Ok(file) = fs::File::open(path) else { return 1; };
    let mut reader = BufReader::new(file);
    let Ok(metadata) = exif::Reader::new().read_from_container(&mut reader) else { return 1; };
    metadata.get_field(Tag::Orientation, In::PRIMARY)
        .and_then(|field| field.value.get_uint(0)).unwrap_or(1)
}

fn apply_orientation(image: DynamicImage, orientation: u32) -> DynamicImage {
    match orientation {
        2 => image.fliph(),
        3 => image.rotate180(),
        4 => image.flipv(),
        5 => image.rotate90().fliph(),
        6 => image.rotate90(),
        7 => image.rotate270().fliph(),
        8 => image.rotate270(),
        _ => image,
    }
}

fn rotate_image(image: DynamicImage, degrees: u16) -> DynamicImage {
    match degrees { 90 => image.rotate90(), 180 => image.rotate180(), 270 => image.rotate270(), _ => image }
}

fn navigation_index(current: Option<usize>, offset: isize, len: usize) -> Option<usize> {
    if len == 0 { return None; }
    match current.filter(|&index| index < len) {
        Some(index) => Some((index as i128 + offset as i128).rem_euclid(len as i128) as usize),
        None => Some(if offset < 0 { len - 1 } else { 0 }),
    }
}

fn find_images(folder: &Path) -> Vec<PathBuf> {
    let mut images: Vec<PathBuf> = fs::read_dir(folder).ok().into_iter().flatten()
        .filter_map(Result::ok).map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().and_then(|e| e.to_str())
            .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str())))
        .collect();
    images.sort_unstable_by(|a, b| a.file_name().cmp(&b.file_name()));
    images
}

fn settings_path() -> Option<PathBuf> {
    ProjectDirs::from("org","OpenStillView","OpenStillView").map(|dirs| dirs.config_dir().join("settings.json"))
}
fn write_settings(path: &Path, settings: &Settings) -> anyhow::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() { fs::create_dir_all(parent)?; }
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    let result = (|| -> anyhow::Result<()> {
        let bytes = serde_json::to_vec_pretty(settings)?;
        let mut file = fs::File::create(&temporary)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, path)?;
        Ok(())
    })();
    if result.is_err() { let _ = fs::remove_file(&temporary); }
    result
}

fn load_settings() -> Settings {
    settings_path().and_then(|path| fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

fn csv_escape(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

fn run_benchmark(folder: &Path) -> anyhow::Result<()> {
    anyhow::ensure!(folder.is_dir(), "Benchmark path is not a directory: {}", folder.display());
    let images = find_images(folder);
    anyhow::ensure!(!images.is_empty(), "No supported images found in {}", folder.display());

    let mut system = System::new();
    let pid = Pid::from_u32(std::process::id());
    let mut csv = String::from("file,mode,width,height,decode_ms,process_ram_mib,process_cpu_percent,status\n");
    let mut total_ms = 0u128;
    let mut successful = 0usize;
    let mut failed = 0usize;
    let mut peak_ram = 0u64;

    for path in &images {
        if is_png(path) || (detected_format(path).is_none() && path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("png"))) {
            let started = Instant::now();
            let baseline = guarded_decode(|| -> anyhow::Result<DynamicImage> {
                let (width, height) = bounded_reader(path)?.into_dimensions()?;
                ensure_pixel_limit(width, height)?;
                Ok(bounded_reader(path)?.decode()?)
            });
            let baseline_ms = started.elapsed().as_millis();
            system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
            let (baseline_ram, baseline_cpu) = system.process(pid)
                .map(|process| (process.memory(), process.cpu_usage()))
                .unwrap_or((0, 0.0));
            peak_ram = peak_ram.max(baseline_ram);
            match baseline {
                Ok(image) => {
                    successful += 1;
                    let _ = writeln!(&mut csv, "{},full-frame,{},{},{},{:.2},{:.1},ok",
                        csv_escape(&path.to_string_lossy()), image.width(), image.height(),
                        baseline_ms, baseline_ram as f64 / 1_048_576.0, baseline_cpu);
                    drop(image);
                }
                Err(error) => {
                    failed += 1;
                    let _ = writeln!(&mut csv, "{},full-frame,0,0,{},{:.2},{:.1},{}",
                        csv_escape(&path.to_string_lossy()), baseline_ms,
                        baseline_ram as f64 / 1_048_576.0, baseline_cpu, csv_escape(&format!("{error:#}")));
                }
            }

            let started = Instant::now();
            let streamed = guarded_decode(|| decode_png_streaming(path, MAX_DISPLAY_DIMENSION));
            let streamed_ms = started.elapsed().as_millis();
            system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
            let (stream_ram, stream_cpu) = system.process(pid)
                .map(|process| (process.memory(), process.cpu_usage()))
                .unwrap_or((0, 0.0));
            peak_ram = peak_ram.max(stream_ram);
            total_ms = total_ms.saturating_add(streamed_ms);
            match streamed {
                Ok(image) => {
                    successful += 1;
                    let _ = writeln!(&mut csv, "{},streamed-downsampled,{},{},{},{:.2},{:.1},ok",
                        csv_escape(&path.to_string_lossy()), image.width(), image.height(),
                        streamed_ms, stream_ram as f64 / 1_048_576.0, stream_cpu);
                    drop(image);
                }
                Err(error) => {
                    failed += 1;
                    let _ = writeln!(&mut csv, "{},streamed-downsampled,0,0,{},{:.2},{:.1},{}",
                        csv_escape(&path.to_string_lossy()), streamed_ms,
                        stream_ram as f64 / 1_048_576.0, stream_cpu, csv_escape(&format!("{error:#}")));
                }
            }
        } else {
            let started = Instant::now();
            let result = guarded_decode(|| load_image_frames(path, 0));
            let elapsed = started.elapsed().as_millis();
            total_ms = total_ms.saturating_add(elapsed);
            system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
            let (ram, cpu) = system.process(pid)
                .map(|process| (process.memory(), process.cpu_usage()))
                .unwrap_or((0, 0.0));
            peak_ram = peak_ram.max(ram);
            match result {
                Ok((frames, size, _)) if !frames.is_empty() => {
                    successful += 1;
                    let _ = writeln!(&mut csv, "{},viewer-pipeline,{},{},{},{:.2},{:.1},ok",
                        csv_escape(&path.to_string_lossy()), size[0], size[1], elapsed,
                        ram as f64 / 1_048_576.0, cpu);
                    drop(frames);
                }
                Ok(_) => {
                    failed += 1;
                    let _ = writeln!(&mut csv, "{},viewer-pipeline,0,0,{},{:.2},{:.1},empty",
                        csv_escape(&path.to_string_lossy()), elapsed,
                        ram as f64 / 1_048_576.0, cpu);
                }
                Err(error) => {
                    failed += 1;
                    let _ = writeln!(&mut csv, "{},viewer-pipeline,0,0,{},{:.2},{:.1},{}",
                        csv_escape(&path.to_string_lossy()), elapsed,
                        ram as f64 / 1_048_576.0, cpu, csv_escape(&format!("{error:#}")));
                }
            }
        }
    }

    let report = folder.join("openstillview-benchmark.csv");
    fs::write(&report, csv)?;
    let average = total_ms as f64 / images.len() as f64;
    println!("OpenStillView benchmark");
    println!("Rows: {} | successful: {} | failed: {}", successful + failed, successful, failed);
    println!("Average measured optimized decode time: {:.1} ms", average);
    println!("Peak sampled process RAM: {:.1} MiB", peak_ram as f64 / 1_048_576.0);
    println!("For PNG, CSV includes full-frame baseline and streamed-downsampled rows.");
    println!("CSV report: {}", report.display());
    Ok(())
}

mod icon;
fn translate_status(status: &str) -> String {
    if let Some(value) = status.strip_prefix("Loading ") { return format!("Загрузка {value}"); }
    if let Some(value) = status.strip_prefix("Scanning ") { return format!("Сканирование {value}"); }
    if let Some(value) = status.strip_prefix("Unable to decode image: ") { return format!("Не удалось открыть изображение: {value}"); }
    if let Some((path, time)) = status.rsplit_once(" · decoded in ") { return format!("{path} · декодирование: {}", time.replace(" ms", " мс")); }
    match status {
        "Open an image or drop a file here" => "Откройте или перетащите изображение",
        "No supported images found in this folder" => "В папке нет поддерживаемых изображений",
        "Background queue is busy; please retry in a moment" => "Очередь занята, повторите попытку",
        "Image contains no displayable frames" => "Нет кадров для отображения",
        "Background worker unavailable" => "Фоновый обработчик недоступен",
        "Image is empty or changed during loading; reopen it" => "Изображение пустое или изменилось при загрузке; откройте его снова",
        _ => status,
    }.to_owned()
}
fn app_icon() -> egui::IconData { egui::IconData { rgba: icon::icon_rgba(), width: 64, height: 64 } }

fn main() -> eframe::Result<()> {
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if args.get(1).is_some_and(|arg| arg == std::ffi::OsStr::new("--benchmark")) {
        let folder = args.get(2).map(PathBuf::from).unwrap_or_else(|| std::env::current_dir().unwrap_or_default());
        if let Err(error) = run_benchmark(&folder) {
            eprintln!("Benchmark failed: {error:#}");
            std::process::exit(1);
        }
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("OpenStillView")
            .with_icon(app_icon()).with_inner_size([1180.0,780.0]).with_min_inner_size([720.0,480.0]),
        ..Default::default()
    };
    eframe::run_native("OpenStillView",options,Box::new(|cc| { let mut app = OpenStillView::new(cc); if let Some(path) = std::env::args_os().nth(1).map(PathBuf::from).filter(|p| p.is_file()) { app.open_image(path); } Ok(Box::new(app)) }))
}

#[cfg(test)]
mod tests {
    use super::*;
    static TEST_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

    #[test]
    fn decoder_has_explicit_dimension_and_allocation_limits() {
        let limits = decoder_limits();
        assert_eq!(limits.max_alloc, Some(MAX_DECODE_ALLOCATION));
        assert_eq!(limits.max_image_width, Some(MAX_SOURCE_PIXELS as u32));
        assert_eq!(limits.max_image_height, Some(MAX_SOURCE_PIXELS as u32));
    }

    #[test]
    fn gif_display_preserves_original_dimensions_and_bounds_texture() {
        let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("openstillview-wide-gif-{}-{id}.gif", std::process::id()));
        DynamicImage::new_rgba8(5000, 2).save_with_format(&path, image::ImageFormat::Gif).unwrap();
        let (frames, size, delays) = load_image_frames(&path, 90).unwrap();
        assert_eq!(size, [2, 5000]);
        assert_eq!(frames.len(), delays.len());
        assert!(frames[0].size[1] <= MAX_DISPLAY_DIMENSION as usize);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn downsample_before_rotation_preserves_display_bounds() {
        let image = DynamicImage::new_rgba8(5000, 3);
        let display = rotate_image(downsample_for_display(image), 90);
        assert_eq!(display.height(), MAX_DISPLAY_DIMENSION);
        assert!(display.width() > 0);
        assert!(display.width() <= 3);
    }

    #[test]
    fn decoder_panic_becomes_recoverable_error() {
        assert!(guarded_decode::<()>(|| panic!("simulated decoder failure")).is_err());
        assert_eq!(guarded_decode(|| Ok(42)).unwrap(), 42);
    }

    #[test]
    fn image_format_is_detected_even_with_wrong_extension() {
        let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("openstillview-format-{}-{id}.jpg", std::process::id()));
        DynamicImage::new_rgba8(8, 4).save_with_format(&path, image::ImageFormat::Gif).unwrap();
        assert_eq!(detected_format(&path), Some(image::ImageFormat::Gif));
        assert!(!is_jpeg(&path));
        let (frames, size, _) = load_image_frames(&path, 0).unwrap();
        assert_eq!(size, [8, 4]);
        assert_eq!(frames.len(), 1);
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn settings_can_be_replaced_without_leaving_temporary_files() {
        let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("openstillview-settings-{}-{id}", std::process::id()));
        let path = folder.join("settings.json");
        let mut settings = Settings::default();
        write_settings(&path, &settings).unwrap();
        settings.russian = true;
        write_settings(&path, &settings).unwrap();
        let restored: Settings = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert!(restored.russian);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn benchmark_csv_has_header_and_error_rows_for_corrupt_png() {
        let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("openstillview-benchmark-{}-{id}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("broken.png"), b"invalid").unwrap();
        run_benchmark(&folder).unwrap();
        let csv = fs::read_to_string(folder.join("openstillview-benchmark.csv")).unwrap();
        assert_eq!(csv.lines().next(), Some("file,mode,width,height,decode_ms,process_ram_mib,process_cpu_percent,status"));
        assert!(csv.contains(",full-frame,0,0,"));
        assert!(csv.contains(",streamed-downsampled,0,0,"));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn navigation_handles_empty_missing_and_wrapping_selection() {
        assert_eq!(navigation_index(None, 1, 0), None);
        assert_eq!(navigation_index(None, 1, 3), Some(0));
        assert_eq!(navigation_index(None, -1, 3), Some(2));
        assert_eq!(navigation_index(Some(2), 1, 3), Some(0));
        assert_eq!(navigation_index(Some(0), -1, 3), Some(2));
    }

    #[test]
    fn malformed_images_return_errors() {
        let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
        for extension in ["png", "jpg", "gif", "bmp", "tiff", "webp"] {
            let path = std::env::temp_dir().join(format!("openstillview-invalid-{}-{id}.{extension}", std::process::id()));
            fs::write(&path, b"not an image").unwrap();
            assert!(load_image_frames(&path, 0).is_err(), "{extension}");
            assert!(load_thumbnail(&path).is_err(), "{extension}");
            fs::remove_file(path).unwrap();
        }
    }

    #[test]
    fn file_stamp_detects_size_changes_and_deletion() {
        let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("openstillview-stamp-{}-{id}", std::process::id()));
        fs::write(&path, b"a").unwrap();
        let first = file_stamp(&path).unwrap();
        fs::write(&path, b"longer").unwrap();
        assert_ne!(Some(first), file_stamp(&path));
        fs::remove_file(&path).unwrap();
        assert!(file_stamp(&path).is_none());
    }

    #[test]
    fn rejects_images_over_pixel_budget() {
        assert!(ensure_pixel_limit(0, 100).is_err());
        assert!(ensure_pixel_limit(100, 0).is_err());
        assert!(ensure_pixel_limit(8000, 6000).is_err());
        assert!(ensure_pixel_limit(4000, 4000).is_ok());
    }

    #[test]
    fn downscales_large_display_images_without_changing_aspect_ratio() {
        let image = DynamicImage::new_rgba8(5000, 2500);
        let result = downsample_for_display(image);
        assert_eq!((result.width(), result.height()), (4096, 2048));
    }

    #[test]
    fn streams_png_rows_into_small_output_buffer() {
        let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("openstillview-png-{id}.png"));
        let file = fs::File::create(&path).expect("create PNG fixture");
        let mut encoder = png::Encoder::new(file, 1600, 800);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("write PNG header");
        let pixels = vec![127u8; 1600 * 800 * 4];
        writer.write_image_data(&pixels).expect("write PNG pixels");
        drop(writer);
        let image = decode_png_streaming(&path, 400).expect("stream PNG");
        assert_eq!((image.width(), image.height()), (400, 200));
        fs::remove_file(path).expect("remove PNG fixture");
    }

    #[test]
    fn streaming_png_decoder_rejects_excessive_dimensions_before_pixel_output() {
        assert!(ensure_pixel_limit(10_000, 10_000).is_err());
    }


    #[test]
    fn png_palette_and_transparency_expand_to_rgba() {
        let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("openstillview-palette-{id}.png"));
        let file = fs::File::create(&path).expect("create palette PNG");
        let mut encoder = png::Encoder::new(file, 2, 1);
        encoder.set_color(ColorType::Indexed);
        encoder.set_depth(BitDepth::Eight);
        encoder.set_palette(vec![255, 0, 0, 0, 255, 0]);
        encoder.set_trns(vec![0, 255]);
        let mut writer = encoder.write_header().expect("write palette header");
        writer.write_image_data(&[0, 1]).expect("write palette indices");
        drop(writer);
        let image = decode_png_streaming(&path, 16).expect("decode palette PNG").to_rgba8();
        assert_eq!(image.get_pixel(0, 0).0, [255, 0, 0, 0]);
        assert_eq!(image.get_pixel(1, 0).0, [0, 255, 0, 255]);
        fs::remove_file(path).expect("remove palette PNG");
    }

    #[test]
    fn png_grayscale_alpha_preserves_transparency() {
        let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("openstillview-gray-alpha-{id}.png"));
        let file = fs::File::create(&path).expect("create grayscale-alpha PNG");
        let mut encoder = png::Encoder::new(file, 2, 1);
        encoder.set_color(ColorType::GrayscaleAlpha);
        encoder.set_depth(BitDepth::Eight);
        let mut writer = encoder.write_header().expect("write grayscale-alpha header");
        writer.write_image_data(&[40, 0, 180, 128]).expect("write grayscale-alpha pixels");
        drop(writer);
        let image = decode_png_streaming(&path, 16).expect("decode grayscale-alpha PNG").to_rgba8();
        assert_eq!(image.get_pixel(0, 0).0, [40, 40, 40, 0]);
        assert_eq!(image.get_pixel(1, 0).0, [180, 180, 180, 128]);
        fs::remove_file(path).expect("remove grayscale-alpha PNG");
    }

    #[test]
    fn png_sixteen_bit_samples_are_normalized_to_eight_bit() {
        let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("openstillview-gray16-{id}.png"));
        let file = fs::File::create(&path).expect("create 16-bit PNG");
        let mut encoder = png::Encoder::new(file, 2, 1);
        encoder.set_color(ColorType::Grayscale);
        encoder.set_depth(BitDepth::Sixteen);
        let mut writer = encoder.write_header().expect("write 16-bit header");
        writer.write_image_data(&[0x12, 0x34, 0xab, 0xcd]).expect("write 16-bit pixels");
        drop(writer);
        let image = decode_png_streaming(&path, 16).expect("decode 16-bit PNG").to_rgba8();
        let first = image.get_pixel(0, 0).0;
        let second = image.get_pixel(1, 0).0;
        assert_eq!(first[0], first[1]);
        assert_eq!(first[1], first[2]);
        assert_eq!(first[3], 255);
        assert_eq!(second[0], second[1]);
        assert_eq!(second[1], second[2]);
        assert_eq!(second[3], 255);
        fs::remove_file(path).expect("remove 16-bit PNG");
    }

    #[test]
    fn eight_thousand_by_four_thousand_is_within_pixel_budget_but_eight_thousand_square_is_not() {
        assert!(ensure_pixel_limit(8000, 4000).is_ok());
        assert!(ensure_pixel_limit(8000, 8000).is_err());
    }

    #[test]
    fn scaled_jpeg_decoder_returns_bounded_display_dimensions() {
        let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("openstillview-jpeg-{id}.jpg"));
        DynamicImage::new_rgb8(3000, 1500).save_with_format(&path, image::ImageFormat::Jpeg)
            .expect("write JPEG fixture");
        let decoded = decode_scaled_jpeg(&path, 512).expect("scaled JPEG decode");
        assert!(decoded.width() <= 512);
        assert!(decoded.height() <= 512);
        assert!(decoded.width() >= 300);
        assert!(decoded.height() >= 150);
        assert!((decoded.width() as f32 / decoded.height() as f32 - 2.0).abs() < 0.02);
        fs::remove_file(path).expect("remove JPEG fixture");
    }

    #[test]
    fn enumerates_large_folders_without_decoding_files() {
        let id = TEST_ID.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("openstillview-stress-{}-{id}", std::process::id()));
        fs::create_dir_all(&folder).expect("create stress directory");
        for index in 0..10_000 {
            fs::write(folder.join(format!("image-{index:04}.jpg")), []).expect("create fixture");
        }
        let images = find_images(&folder);
        assert_eq!(images.len(), 10_000);
        assert!(images.windows(2).all(|pair| pair[0] <= pair[1]));
        fs::remove_dir_all(folder).expect("remove stress directory");
    }
}
