use std::{
    fs,
    path::{Path, PathBuf},
};

use eframe::egui;
use image::ImageReader;

const SUPPORTED_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "webp"];

struct OpenStillView {
    current_path: Option<PathBuf>,
    folder_images: Vec<PathBuf>,
    texture: Option<egui::TextureHandle>,
    image_size: Option<[usize; 2]>,
    status: String,
    zoom: f32,
}

impl Default for OpenStillView {
    fn default() -> Self {
        Self {
            current_path: None,
            folder_images: Vec::new(),
            texture: None,
            image_size: None,
            status: "Open an image to get started".to_owned(),
            zoom: 1.0,
        }
    }
}

impl OpenStillView {
    fn open_dialog(&mut self, ctx: &egui::Context) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Images", SUPPORTED_EXTENSIONS)
            .pick_file()
        {
            self.open_image(path, ctx);
        }
    }

    fn open_image(&mut self, path: PathBuf, ctx: &egui::Context) {
        match load_color_image(&path) {
            Ok(image) => {
                let size = image.size;
                let texture = ctx.load_texture(
                    path.file_name().and_then(|name| name.to_str()).unwrap_or("image"),
                    image,
                    egui::TextureOptions::LINEAR,
                );

                self.current_path = Some(path.clone());
                self.image_size = Some(size);
                self.texture = Some(texture);
                self.zoom = 1.0;
                self.folder_images = find_images_in_folder(&path);
                self.status = path.display().to_string();
            }
            Err(error) => {
                self.status = format!("Could not open image: {error:#}");
            }
        }
    }

    fn move_image(&mut self, offset: isize, ctx: &egui::Context) {
        if self.folder_images.is_empty() {
            return;
        }

        let current = self.current_path.as_ref()
            .and_then(|path| self.folder_images.iter().position(|item| item == path))
            .unwrap_or(0);
        let next = (current as isize + offset).rem_euclid(self.folder_images.len() as isize) as usize;
        self.open_image(self.folder_images[next].clone(), ctx);
    }
}

impl eframe::App for OpenStillView {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.key_pressed(egui::Key::O) && i.modifiers.ctrl) {
            self.open_dialog(ctx);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
            self.move_image(1, ctx);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
            self.move_image(-1, ctx);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals)) {
            self.zoom = (self.zoom * 1.15).min(8.0);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Minus)) {
            self.zoom = (self.zoom / 1.15).max(0.1);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Num0)) {
            self.zoom = 1.0;
        }

        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Open image  (Ctrl+O)").clicked() {
                    self.open_dialog(ctx);
                }
                ui.separator();
                if ui.button("← Previous").clicked() {
                    self.move_image(-1, ctx);
                }
                if ui.button("Next →").clicked() {
                    self.move_image(1, ctx);
                }
                ui.separator();
                if ui.button("−").clicked() {
                    self.zoom = (self.zoom / 1.15).max(0.1);
                }
                ui.label(format!("{:.0}%", self.zoom * 100.0));
                if ui.button("+").clicked() {
                    self.zoom = (self.zoom * 1.15).min(8.0);
                }
                if ui.button("Reset").clicked() {
                    self.zoom = 1.0;
                }
            });
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some([width, height]) = self.image_size {
                    ui.label(format!("{width} × {height}"));
                    ui.separator();
                }
                ui.label(&self.status);
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(texture) = &self.texture {
                let available = ui.available_size();
                let source = texture.size_vec2();
                let fit_scale = (available.x / source.x).min(available.y / source.y).min(1.0);
                let display_size = source * fit_scale * self.zoom;
                egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.centered_and_justified(|ui| {
                            ui.add(egui::Image::new(texture).fit_to_exact_size(display_size));
                        });
                    });
            } else {
                ui.centered_and_justified(|ui| {
                    ui.vertical_centered(|ui| {
                        ui.heading("OpenStillView");
                        ui.label("A simple, lightweight image viewer.");
                        if ui.button("Open an image").clicked() {
                            self.open_dialog(ctx);
                        }
                    });
                });
            }
        });

        ctx.input(|input| {
            if let Some(file) = input.raw.dropped_files.first() {
                if let Some(path) = file.path.clone() {
                    self.open_image(path, ctx);
                }
            }
        });
    }
}

fn load_color_image(path: &Path) -> anyhow::Result<egui::ColorImage> {
    let image = ImageReader::open(path)?.with_guessed_format()?.decode()?;
    let rgba = image.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Ok(egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

fn find_images_in_folder(path: &Path) -> Vec<PathBuf> {
    let Some(folder) = path.parent() else {
        return vec![path.to_path_buf()];
    };

    let mut images: Vec<PathBuf> = fs::read_dir(folder)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|candidate| {
            candidate.is_file()
                && candidate.extension().and_then(|ext| ext.to_str())
                    .is_some_and(|ext| SUPPORTED_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        })
        .collect();

    images.sort_by_key(|candidate| candidate.file_name().map(|name| name.to_os_string()));
    images
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("OpenStillView")
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([640.0, 420.0]),
        ..Default::default()
    };

    eframe::run_native(
        "OpenStillView",
        options,
        Box::new(|_creation_context| Ok(Box::<OpenStillView>::default())),
    )
}
