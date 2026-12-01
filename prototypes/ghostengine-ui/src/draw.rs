//! Primitives de dessin GhostEngine et zones cliquables.

use crate::backend::Action;
use ghostengine::*;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};

pub const W: u32 = 1600;
pub const H: u32 = 900;

pub fn rgb(v: u32) -> Color {
    Color::rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
pub fn rgba(v: u32, a: u8) -> Color {
    let mut c = rgb(v);
    c.a = a;
    c
}
fn rect(x: i32, y: i32, w: u32, h: u32) -> Rect {
    Rect::new(x.max(0) as u32, y.max(0) as u32, w, h)
}

#[derive(Clone, Copy)]
pub enum Weight {
    Regular,
    Medium,
    Bold,
}

pub struct Canvas {
    pub fb: Framebuffer,
    fonts: [FontFace; 3],
    bird: Texture,
    pub hits: Vec<(Rect, Action)>,
    covers: HashMap<PathBuf, Option<Texture>>,
    pending_covers: HashSet<PathBuf>,
    cover_requests: Sender<PathBuf>,
    cover_results: Receiver<(PathBuf, Option<Vec<u8>>)>,
    background_cache: HashMap<(usize, bool), Vec<Color>>,
    present_texture: Option<Texture>,
    measure_cache: RefCell<HashMap<(String, u32, usize), f32>>,
    pub english: bool,
    scale: f32,
    scale_x: f32,
    scale_y: f32,
}

impl Canvas {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        // Les lectures de jaquettes ne doivent jamais bloquer le thread UI.
        let (cover_requests, request_rx) = mpsc::channel::<PathBuf>();
        let (result_tx, cover_results) = mpsc::channel::<(PathBuf, Option<Vec<u8>>)>();
        std::thread::Builder::new()
            .name("peaceemu-cover-io".into())
            .spawn(move || {
                while let Ok(path) = request_rx.recv() {
                    let bytes = std::fs::read(&path).ok();
                    if result_tx.send((path, bytes)).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            fb: Framebuffer::new(W, H, Color::BLACK)?,
            fonts: [
                FontFace::from_bytes(include_bytes!("../assets/Inter-Regular.otf"))?,
                FontFace::from_bytes(include_bytes!("../assets/Inter-Medium.otf"))?,
                FontFace::from_bytes(include_bytes!("../assets/Inter-Bold.otf"))?,
            ],
            bird: decode_texture(include_bytes!("../assets/bird.png"))
                .map_err(|e| format!("logo : {e}"))?,
            hits: vec![],
            covers: HashMap::new(),
            pending_covers: HashSet::new(),
            cover_requests,
            cover_results,
            background_cache: HashMap::new(),
            present_texture: None,
            measure_cache: RefCell::new(HashMap::new()),
            english: false,
            scale: 1.0,
            scale_x: 1.0,
            scale_y: 1.0,
        })
    }
    /// Redimensionne le framebuffer à la taille physique réelle. Les axes
    /// disposent de facteurs indépendants : les mises en page occupent ainsi
    /// tout l'espace en 16:9, 16:10, 4:3 ou ultrawide, sans bandes noires.
    pub fn resize_to(&mut self, width: u32, height: u32) -> Result<(), FramebufferError> {
        if width == 0 || height == 0 {
            return Ok(());
        }
        if self.fb.width() != width || self.fb.height() != height {
            self.fb = Framebuffer::new(width, height, Color::BLACK)?;
            self.background_cache.clear();
            self.present_texture = None;
        }
        self.scale_x = width as f32 / W as f32;
        self.scale_y = height as f32 / H as f32;
        // La typographie garde une échelle uniforme pour rester nette et lisible.
        self.scale = self.scale_x.min(self.scale_y);
        Ok(())
    }

    /// Convertit les coordonnées physiques de la fenêtre en coordonnées UI.
    pub fn to_logical(&self, x: f32, y: f32) -> (i32, i32) {
        (
            (x / self.scale_x.max(f32::EPSILON)).round() as i32,
            (y / self.scale_y.max(f32::EPSILON)).round() as i32,
        )
    }

    fn scaled_rect(&self, x: i32, y: i32, w: u32, h: u32) -> Rect {
        Rect::new(
            (x as f32 * self.scale_x).round().max(0.0) as u32,
            (y as f32 * self.scale_y).round().max(0.0) as u32,
            (w as f32 * self.scale_x).round().max(1.0) as u32,
            (h as f32 * self.scale_y).round().max(1.0) as u32,
        )
    }

    pub fn hit(&mut self, x: i32, y: i32, w: u32, h: u32, action: Action) {
        self.hits.push((rect(x, y, w, h), action));
    }
    pub fn hit_at(&self, x: i32, y: i32) -> Option<Action> {
        self.hits
            .iter()
            .rev()
            .find(|(r, _)| {
                x >= r.x as i32
                    && y >= r.y as i32
                    && x < (r.x + r.width) as i32
                    && y < (r.y + r.height) as i32
            })
            .map(|h| h.1)
    }
    pub fn bx(&mut self, x: i32, y: i32, w: u32, h: u32, radius: u32, color: Color) {
        let area = self.scaled_rect(x, y, w, h);
        let radius = (radius as f32 * self.scale).round() as u32;
        if color.a == 255 {
            // Les surfaces opaques utilisent le remplissage scanline rapide.
            fill_rounded_rect(&mut self.fb, area, radius, color);
        } else {
            // Les couleurs translucides conservent le compositing alpha et l'AA.
            fill_rounded_rect_aa(&mut self.fb, area, radius, color);
        }
    }
    pub fn width(&self, text: &str, size: f32, weight: Weight) -> f32 {
        let key = (text.to_owned(), size.to_bits(), weight as usize);
        if let Some(width) = self.measure_cache.borrow().get(&key).copied() {
            return width;
        }
        let width = self.fonts[weight as usize].measure(text, size).width;
        let mut cache = self.measure_cache.borrow_mut();
        if cache.len() >= 4096 {
            cache.clear();
        }
        cache.insert(key, width);
        width
    }
    /// Texte tronqué avec une ellipse au-delà de `max` pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        x: i32,
        y: i32,
        text: &str,
        size: f32,
        weight: Weight,
        color: Color,
        max: u32,
    ) {
        let text = crate::i18n::translate(self.english, text);
        let mut shown: String = text.chars().take(300).collect();
        if self.width(&shown, size, weight) > max as f32 {
            // La recherche dichotomique évite de remesurer jusqu'à 300 préfixes
            // pour chaque libellé tronqué pendant le rendu d'une page.
            let boundaries: Vec<usize> = shown
                .char_indices()
                .map(|(index, _)| index)
                .chain(std::iter::once(shown.len()))
                .collect();
            let mut low = 0usize;
            let mut high = boundaries.len().saturating_sub(1);
            while low < high {
                let middle = low + (high - low).div_ceil(2);
                let candidate = format!("{}…", &shown[..boundaries[middle]]);
                if self.width(&candidate, size, weight) <= max as f32 {
                    low = middle;
                } else {
                    high = middle - 1;
                }
            }
            shown.truncate(boundaries[low]);
            shown.push('…');
        }
        draw_text(
            &mut self.fb,
            &self.fonts[weight as usize],
            &shown,
            Point::new(
                (x as f32 * self.scale_x).round() as i32,
                (y as f32 * self.scale_y).round() as i32,
            ),
            size * self.scale,
            color,
        );
    }
    pub fn logo(&mut self, x: i32, y: i32, w: u32) {
        let h = w * self.bird.height() / self.bird.width();
        let area = self.scaled_rect(x, y, w, h);
        let clip = Rect::new(0, 0, self.fb.width(), self.fb.height());
        draw_texture_clipped(
            &mut self.fb,
            &self.bird,
            area,
            TextureFilter::Bilinear,
            clip,
        );
    }
    pub fn gradient_stops(
        &mut self,
        area: (i32, i32, u32, u32),
        stops: &[(f32, Color)],
        horizontal: bool,
    ) {
        let (x, y, w, h) = area;
        let area = self.scaled_rect(x, y, w, h);
        let x = area.x as i32;
        let y = area.y as i32;
        let w = area.width;
        let h = area.height;
        let gradient_stops = stops
            .iter()
            .map(|&(position, color)| GradientStop { position, color })
            .collect();
        if let Ok(gradient) = Gradient::new(gradient_stops) {
            let (end_x, end_y) = if horizontal {
                ((x + w as i32) as f32, y as f32)
            } else {
                (x as f32, (y + h as i32) as f32)
            };
            fill_rect_linear_gradient_parallel(
                &mut self.fb,
                rect(x, y, w, h),
                Vector::new(x as f32, y as f32),
                Vector::new(end_x, end_y),
                &gradient,
            );
        }
    }

    pub fn gradient(&mut self, area: (i32, i32, u32, u32), from: u32, to: u32) {
        let (x, y, w, h) = area;
        let area = self.scaled_rect(x, y, w, h);
        let x = area.x as i32;
        let y = area.y as i32;
        let w = area.width;
        let h = area.height;
        let stops = vec![
            GradientStop {
                position: 0.0,
                color: rgb(from),
            },
            GradientStop {
                position: 1.0,
                color: rgb(to),
            },
        ];
        if let Ok(g) = Gradient::new(stops) {
            fill_rect_linear_gradient_parallel(
                &mut self.fb,
                rect(x, y, w, h),
                Vector::new(x as f32, y as f32),
                Vector::new((x + w as i32) as f32, (y + h as i32) as f32),
                &g,
            );
        }
    }

    /// Fond sombre avec halo et dégradé d'accent, calculé une seule fois
    /// pour la combinaison de thème/couleur courante.
    pub fn accent_background_cached(&mut self, dark: bool, accent: [u8; 3]) {
        let [r, g, b] = accent;
        let key =
            ((r as usize) << 17) | ((g as usize) << 9) | ((b as usize) << 1) | usize::from(dark);
        if let Some(pixels) = self.background_cache.get(&(key, dark)) {
            let _ = self.fb.copy_pixels_from(pixels);
            return;
        }

        // Une seule entrée évite d'accumuler plusieurs framebuffers complets
        // lorsque l'utilisateur fait glisser le sélecteur de couleur.
        self.background_cache.clear();
        self.fb
            .clear(if dark { rgb(0x05090f) } else { rgb(0xf4f7f5) });
        let (screen_w, screen_h) = (self.fb.width(), self.fb.height());
        let base = if dark {
            [0x0e3a4a, 0x05090f]
        } else {
            [0xe7f0ed, 0xf4f7f5]
        };
        if let Ok(gradient) = Gradient::new(vec![
            GradientStop {
                position: 0.0,
                color: rgb(base[0]),
            },
            GradientStop {
                position: 1.0,
                color: rgb(base[1]),
            },
        ]) {
            fill_rect_linear_gradient_parallel(
                &mut self.fb,
                Rect::new(0, 0, screen_w, screen_h),
                Vector::new(0.0, 0.0),
                Vector::new(0.0, screen_h as f32),
                &gradient,
            );
        }

        let top = Color::rgba(r, g, b, if dark { 42 } else { 30 });
        let transparent = Color::rgba(r, g, b, 0);
        if let Ok(gradient) = Gradient::new(vec![
            GradientStop {
                position: 0.0,
                color: top,
            },
            GradientStop {
                position: 1.0,
                color: transparent,
            },
        ]) {
            fill_rect_linear_gradient_parallel(
                &mut self.fb,
                Rect::new(0, 0, screen_w, (640.0 * self.scale).round() as u32),
                Vector::new(0.0, 0.0),
                Vector::new(0.0, 640.0 * self.scale),
                &gradient,
            );
        }

        let glow = |fb: &mut Framebuffer, cx: i32, cy: i32, radius: f32, alpha: u8| {
            let color = Color::rgba(r, g, b, alpha);
            if let Ok(gradient) = Gradient::new(vec![
                GradientStop {
                    position: 0.0,
                    color,
                },
                GradientStop {
                    position: 1.0,
                    color: Color::rgba(r, g, b, 0),
                },
            ]) {
                fill_rect_radial_gradient_parallel(
                    fb,
                    Rect::new(0, 0, screen_w, screen_h),
                    Vector::new(
                        cx as f32 * self.scale_x,
                        cy as f32 * self.scale_y,
                    ),
                    radius * self.scale,
                    &gradient,
                );
            }
        };
        glow(
            &mut self.fb,
            W as i32 / 3,
            0,
            640.0,
            if dark { 40 } else { 26 },
        );
        glow(
            &mut self.fb,
            W as i32 - 120,
            60,
            420.0,
            if dark { 18 } else { 12 },
        );

        self.background_cache
            .insert((key, dark), self.fb.pixels().to_vec());
    }

    /// Récupère au plus une jaquette terminée par callback pour borner le coût UI.
    pub fn poll_cover_reads(&mut self) -> bool {
        match self.cover_results.try_recv() {
            Ok((path, bytes)) => {
                self.pending_covers.remove(&path);
                let texture = bytes.and_then(|bytes| decode_texture(&bytes).ok());
                self.covers.insert(path, texture);
                true
            }
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => false,
        }
    }

    pub fn has_pending_covers(&self) -> bool {
        !self.pending_covers.is_empty()
    }
    /// Jaquette de l'utilisateur si elle existe, sinon carte colorée avec initiales.
    pub fn cover(&mut self, area: (i32, i32, u32, u32), image: Option<&Path>, title: &str) {
        let (x, y, w, h) = area;
        if let Some(path) = image {
            if let Some(Some(texture)) = self.covers.get(path) {
                let area = self.scaled_rect(x, y, w, h);
                let clip = Rect::new(0, 0, self.fb.width(), self.fb.height());
                draw_texture_clipped(
                    &mut self.fb,
                    texture,
                    area,
                    TextureFilter::Bilinear,
                    clip,
                );
                return;
            }
            if !self.covers.contains_key(path) {
                let key = path.to_path_buf();
                if self.pending_covers.insert(key.clone())
                    && self.cover_requests.send(key.clone()).is_err()
                {
                    self.pending_covers.remove(&key);
                    self.covers.insert(key, None);
                }
            }
        }
        const COLORS: [u32; 8] = [
            0x1b6ca8, 0x2f9e77, 0x7a4fb5, 0xc4683c, 0x3a8fb7, 0xb54f78, 0x77862f, 0x4f63b5,
        ];
        let seed = title
            .bytes()
            .fold(0usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize));
        self.bx(x, y, w, h, 12, rgb(COLORS[seed % 8]));
        let initials: String = title
            .split_whitespace()
            .filter_map(|word| word.chars().next())
            .take(3)
            .collect::<String>()
            .to_uppercase();
        let size = (h as f32 * 0.28).min(72.0);
        let tw = self.width(&initials, size, Weight::Bold);
        self.text(
            x + ((w as f32 - tw) / 2.0) as i32,
            y + h as i32 / 2 + (size / 3.0) as i32,
            &initials,
            size,
            Weight::Bold,
            rgba(0xffffff, 210),
            w,
        );
    }
    /// Prépare la texture uniquement pour les fenêtres redimensionnées.
    /// À la taille native, la présentation copie directement le framebuffer.
    pub fn sync_present_texture(&mut self) -> Result<(), TextureError> {
        self.present_texture = Some(Texture::try_from_pixels(
            self.fb.width(),
            self.fb.height(),
            self.fb.pixels(),
        )?);
        Ok(())
    }

    pub fn present(&self, out: &mut Framebuffer, destination: Rect) {
        let _profile_scope = ghostengine::ProfileScope::new(
            "ui::copy_to_host_framebuffer",
            file!(),
            line!(),
            module_path!(),
        );
        if out.width() == self.fb.width() && out.height() == self.fb.height() {
            // Chemin courant sans texture intermédiaire, allocation ni filtrage.
            let _ = out.copy_pixels_from(self.fb.pixels());
            return;
        }
        if let Some(texture) = &self.present_texture {
            let clip = Rect::new(0, 0, out.width(), out.height());
            draw_texture_clipped(out, texture, destination, TextureFilter::Nearest, clip);
        }
    }
}
