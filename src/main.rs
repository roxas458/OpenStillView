use std::{
    fs,
    io::BufReader,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use directories::ProjectDirs;
use eframe::egui;
use image::{AnimationDecoder, DynamicImage, ImageReader};
use serde::{Deserialize, Serialize};

const EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "webp"];
const THUMBNAIL_SIZE: u32 = 112;
const MAX_ZOOM: f32 = 8.0;
const MIN_ZOOM: f32 = 0.1;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    dark_mode: bool,
    show_sidebar: bool,
    last_folder: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { dark_mode: true, show_sidebar: true, last_folder: None }
    }
}

struct GalleryItem {
    path: PathBuf,
    thumbnail: Option<egui::TextureHandle>,
}

struct OpenStillView {
    current_path: Option<PathBuf>,
    folder_images: Vec<GalleryItem>,
    texture: Option<egui::TextureHandle>,
    image_size: Option<[usize; 2]>,
    status: String,
    zoom: f32,
    rotation: u16,
    show_sidebar: bool,
    dark_mode: bool,
    fullscreen: bool,
    settings: Settings,
    gif_frames: Vec<egui::ColorImage>,
    gif_index: usize,
    last_gif_tick: Instant,
}

impl OpenStillView {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let settings = load_settings();
        cc.egui_ctx.set_visuals(if settings.dark_mode {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        });
        Self {
            current_path: None,
            folder_images: Vec::new(),
            texture: None,
            image_size: None,
            status: "Open an image or drop a file here".into(),
            zoom: 1.0,
            rotation: 0,
            show_sidebar: settings.show_sidebar,
            dark_mode: settings.dark_mode,
            fullscreen: false,
            settings,
            gif_frames: Vec::new(),
            gif_index: 0,
            last_gif_tick: Instant::now(),
        }
    }

    fn open_dialog(&mut self, ctx: &egui::Context) {
        let mut dialog = rfd::FileDialog::new().add_filter("Images", EXTENSIONS);
        if let Some(folder) = self.settings.last_folder.as_ref() {
            dialog = dialog.set_directory(folder);
        }
        if let Some(path) = dialog.pick_file() {
            self.open_image(path, ctx);
        }
    }

    fn open_folder_dialog(&mut self, ctx: &egui::Context) {
        let mut dialog = rfd::FileDialog::new();
        if let Some(folder) = self.settings.last_folder.as_ref() {
            dialog = dialog.set_directory(folder);
        }
        if let Some(folder) = dialog.pick_folder() {
            let images = find_images(&folder);
            if let Some(first) = images.first() {
                self.open_image(first.clone(), ctx);
            } else {
                self.status = "No supported images found in this folder".into();
            }
        }
    }

    fn open_image(&mut self, path: PathBuf, ctx: &egui::Context) {
        let result = load_image_frames(&path, self.rotation);
        match result {
            Ok((frames, size)) => {
                if frames.is_empty() {
                    self.status = "The image contains no displayable frames".into();
                    return;
                }
                let texture = ctx.load_texture(
                    path.file_name().and_then(|n| n.to_str()).unwrap_or("image"),
                    frames[0].clone(),
                    egui::TextureOptions::LINEAR,
                );
                self.current_path = Some(path.clone());
                self.image_size = Some(size);
                self.texture = Some(texture);
                self.gif_frames = frames;
                self.gif_index = 0;
                self.last_gif_tick = Instant::now();
                self.zoom = 1.0;
                self.folder_images = find_images(path.parent().unwrap_or(Path::new(".")))
                    .into_iter()
                    .map(|path| GalleryItem { path, thumbnail: None })
                    .collect();
                self.settings.last_folder = path.parent().map(Path::to_path_buf);
                self.status = path.display().to_string();
                self.save_settings();
            }
            Err(error) => {
                self.status = format!("Unable to decode image: {error:#}");
            }
        }
    }

    fn move_image(&mut self, offset: isize, ctx: &egui::Context) {
        if self.folder_images.is_empty() { return; }
        let current = self.current_path.as_ref()
            .and_then(|p| self.folder_images.iter().position(|item| &item.path == p))
            .unwrap_or(0);
        let next = (current as isize + offset).rem_euclid(self.folder_images.len() as isize) as usize;
        self.open_image(self.folder_images[next].path.clone(), ctx);
    }

    fn rotate(&mut self, clockwise: bool, ctx: &egui::Context) {
        self.rotation = if clockwise { (self.rotation + 90) % 360 } else { (self.rotation + 270) % 360 };
        if let Some(path) = self.current_path.clone() {
            self.open_image(path, ctx);
        }
    }

    fn toggle_fullscreen(&mut self, ctx: &egui::Context) {
        self.fullscreen = !self.fullscreen;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
    }

    fn save_settings(&self) {
        let settings = Settings {
            dark_mode: self.dark_mode,
            show_sidebar: self.show_sidebar,
            last_folder: self.settings.last_folder.clone(),
        };
        if let Some(path) = settings_path() {
            if let Some(parent) = path.parent() { let _ = fs::create_dir_all(parent); }
            if let Ok(json) = serde_json::to_vec_pretty(&settings) {
                let _ = fs::write(path, json);
            }
        }
    }

    fn ensure_thumbnails(&mut self, ctx: &egui::Context) {
        for item in &mut self.folder_images {
            if item.thumbnail.is_none() {
                if let Ok(reader) = ImageReader::open(&item.path) {
                    if let Ok(image) = reader.decode() {
                        let thumb = image.thumbnail(THUMBNAIL_SIZE, THUMBNAIL_SIZE).to_rgba8();
                        let size = [thumb.width() as usize, thumb.height() as usize];
                        let color = egui::ColorImage::from_rgba_unmultiplied(size, thumb.as_raw());
                        item.thumbnail = Some(ctx.load_texture(
                            item.path.to_string_lossy(), color, egui::TextureOptions::LINEAR
                        ));
                    }
                }
            }
        }
    }

    fn tick_gif(&mut self, ctx: &egui::Context) {
        if self.gif_frames.len() <= 1 { return; }
        if self.last_gif_tick.elapsed() >= Duration::from_millis(100) {
            self.gif_index = (self.gif_index + 1) % self.gif_frames.len();
            if let (Some(texture), Some(frame)) = (&mut self.texture, self.gif_frames.get(self.gif_index)) {
                texture.set(frame.clone(), egui::TextureOptions::LINEAR);
            }
            self.last_gif_tick = Instant::now();
        }
        ctx.request_repaint_after(Duration::from_millis(20));
    }
}

impl eframe::App for OpenStillView {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tick_gif(ctx);

        if ctx.input(|i| i.key_pressed(egui::Key::O) && i.modifiers.ctrl) { self.open_dialog(ctx); }
        if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) { self.move_image(1, ctx); }
        if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) { self.move_image(-1, ctx); }
        if ctx.input(|i| i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals)) { self.zoom = (self.zoom * 1.15).min(MAX_ZOOM); }
        if ctx.input(|i| i.key_pressed(egui::Key::Minus)) { self.zoom = (self.zoom / 1.15).max(MIN_ZOOM); }
        if ctx.input(|i| i.key_pressed(egui::Key::Num0)) { self.zoom = 1.0; }
        if ctx.input(|i| i.key_pressed(egui::Key::F11)) { self.toggle_fullscreen(ctx); }
        if ctx.input(|i| i.key_pressed(egui::Key::R)) { self.rotate(true, ctx); }

        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("OpenStillView");
                ui.separator();
                if ui.button("Open image").clicked() { self.open_dialog(ctx); }
                if ui.button("Open folder").clicked() { self.open_folder_dialog(ctx); }
                ui.separator();
                if ui.button("◀").clicked() { self.move_image(-1, ctx); }
                if ui.button("▶").clicked() { self.move_image(1, ctx); }
                if ui.button("Rotate ↶").clicked() { self.rotate(false, ctx); }
                if ui.button("Rotate ↷").clicked() { self.rotate(true, ctx); }
                ui.separator();
                if ui.button("−").clicked() { self.zoom = (self.zoom / 1.15).max(MIN_ZOOM); }
                ui.label(format!("{:.0}%", self.zoom * 100.0));
                if ui.button("+").clicked() { self.zoom = (self.zoom * 1.15).min(MAX_ZOOM); }
                if ui.button("Fit").clicked() { self.zoom = 1.0; }
                if ui.button(if self.fullscreen { "Exit full screen" } else { "Full screen" }).clicked() { self.toggle_fullscreen(ctx); }
            });
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some([w, h]) = self.image_size { ui.label(format!("{w} × {h}")); ui.separator(); }
                ui.label(&self.status);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(if self.dark_mode { "☀ Light" } else { "☾ Dark" }).clicked() {
                        self.dark_mode = !self.dark_mode;
                        ctx.set_visuals(if self.dark_mode { egui::Visuals::dark() } else { egui::Visuals::light() });
                        self.save_settings();
                    }
                    if ui.button(if self.show_sidebar { "Hide thumbnails" } else { "Show thumbnails" }).clicked() {
                        self.show_sidebar = !self.show_sidebar;
                        self.save_settings();
                    }
                });
            });
        });

        if self.show_sidebar && !self.folder_images.is_empty() {
            self.ensure_thumbnails(ctx);
            let rows: Vec<(PathBuf, Option<egui::TextureHandle>)> = self.folder_images.iter()
                .map(|item| (item.path.clone(), item.thumbnail.clone()))
                .collect();
            let current_path = self.current_path.clone();
            egui::SidePanel::left("thumbnail_sidebar").resizable(true).default_width(160.0).width_range(112.0..=260.0).show(ctx, |ui| {
                ui.heading("This folder");
                ui.label(format!("{} images", rows.len()));
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (path, thumbnail) in &rows {
                        let selected = current_path.as_ref() == Some(path);
                        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("Image");
                        ui.horizontal(|ui| {
                            if let Some(texture) = thumbnail {
                                if ui.add(egui::ImageButton::new(egui::Image::new(texture).fit_to_exact_size(egui::vec2(64.0, 64.0)))).clicked() {
                                    self.open_image(path.clone(), ctx);
                                }
                            } else if ui.button("Preview").clicked() {
                                self.open_image(path.clone(), ctx);
                            }
                            if ui.selectable_label(selected, name).clicked() {
                                self.open_image(path.clone(), ctx);
                            }
                        });
                        ui.separator();
                    }
                });
            });
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(texture) = &self.texture {
                let available = ui.available_size();
                let source = texture.size_vec2();
                let scale = (available.x / source.x).min(available.y / source.y).min(1.0);
                let display_size = source * scale * self.zoom;
                egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                    ui.centered_and_justified(|ui| {
                        ui.add(egui::Image::new(texture).fit_to_exact_size(display_size));
                    });
                });
            } else {
                ui.centered_and_justified(|ui| {
                    ui.vertical_centered(|ui| {
                        ui.heading("OpenStillView");
                        ui.label("A lightweight image viewer for Windows.");
                        if ui.button("Open an image").clicked() { self.open_dialog(ctx); }
                        if ui.button("Browse a folder").clicked() { self.open_folder_dialog(ctx); }
                    });
                });
            }
        });

        let dropped = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()));
        if let Some(path) = dropped { self.open_image(path, ctx); }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_settings();
    }
}

fn load_image_frames(path: &Path, rotation: u16) -> anyhow::Result<(Vec<egui::ColorImage>, [usize; 2])> {
    let is_gif = path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("gif"));
    let frames = if is_gif {
        let decoder = image::codecs::gif::GifDecoder::new(BufReader::new(fs::File::open(path)?))?;
        decoder.into_frames().collect_frames()?
    } else {
        let image = ImageReader::open(path)?.with_guessed_format()?.decode()?;
        let rotated = rotate_image(image, rotation);
        let rgba = rotated.to_rgba8();
        let size = [rgba.width() as usize, rgba.height() as usize];
        return Ok((vec![egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw())], size));
    };

    let mut output = Vec::with_capacity(frames.len());
    let mut dimensions = [0, 0];
    for frame in frames {
        let image = DynamicImage::ImageRgba8(frame.into_buffer());
        let rotated = rotate_image(image, rotation).to_rgba8();
        dimensions = [rotated.width() as usize, rotated.height() as usize];
        output.push(egui::ColorImage::from_rgba_unmultiplied(dimensions, rotated.as_raw()));
    }
    Ok((output, dimensions))
}

fn rotate_image(image: DynamicImage, degrees: u16) -> DynamicImage {
    match degrees {
        90 => image.rotate90(),
        180 => image.rotate180(),
        270 => image.rotate270(),
        _ => image,
    }
}

fn find_images(folder: &Path) -> Vec<PathBuf> {
    let mut images: Vec<PathBuf> = fs::read_dir(folder).ok().into_iter().flatten()
        .filter_map(Result::ok).map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().and_then(|e| e.to_str())
            .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str())))
        .collect();
    images.sort_by_key(|path| path.file_name().map(|n| n.to_os_string()));
    images
}

fn settings_path() -> Option<PathBuf> {
    ProjectDirs::from("org", "OpenStillView", "OpenStillView").map(|dirs| dirs.config_dir().join("settings.json"))
}

fn load_settings() -> Settings {
    settings_path().and_then(|path| fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("OpenStillView")
            .with_inner_size([1180.0, 780.0]).with_min_inner_size([720.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native("OpenStillView", options, Box::new(|cc| Ok(Box::new(OpenStillView::new(cc)))))
}
