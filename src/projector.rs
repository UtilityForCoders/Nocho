//! Proyector de la letra con la isla escondida: una píldora negra unida a lo que queda en el
//! borde, con el verso que se canta. En la tarjeta cuelga de la línea, que se ensancha y lleva
//! el avance arriba; en el notch y la burbuja el verso va dentro de su píldora de reposo, entre
//! la carátula y las barras.
//!
//! Cada verso nuevo sube unos píxeles y aparece mientras el anterior sube y se apaga, siempre
//! dentro de la píldora, que se ajusta a su largo con el mismo resorte de la isla. Un verso
//! largo va en una sola línea que avanza con lo cantado. En las partes sin voz muestra cuánto
//! falta para el próximo verso, y con el mouse cerca se aclara para dejar ver lo de abajo.
//!
//! Es una ventana aparte y layered: solo recibe clics donde está pintada la píldora. Debajo
//! de ella la isla escondida es apenas una línea, así que un clic en la píldora le avisa a la
//! isla (`WM_PROJECTOR_CLICK`) para que se abra, igual que un clic en la línea.

use std::time::Instant;

use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Transform};
use windows::core::{w, Result};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, D2D1_ANTIALIAS_MODE_ALIASED,
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_SINGLE_THREADED,
    D2D1_FEATURE_LEVEL_DEFAULT, D2D1_GAMMA_2_2, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_RENDER_TARGET_USAGE_NONE,
    D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_METRICS, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DeferWindowPos, DestroyWindow, GetWindowRect,
    RegisterClassExW, ShowWindow, UpdateLayeredWindow, HDWP, HWND_TOPMOST, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WNDCLASSEXW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::island::{
    draw_cover, draw_notice_icon, draw_static_bars, fill_circle, fill_rounded_rect, notch_path,
    rounded_rect_path, stroke_path, NoticeIcon, BUBBLE_REST_GAP, NOTCH_EAR, STATIC_BARS_W,
};
use crate::settings::IslandStyle;
use crate::spring::Spring;
use crate::text::{make_format, sung_rects, UNSUNG_ALPHA};
use crate::Surface;

// Medidas en píxeles lógicos.
/// Ancho máximo a la vista del verso; uno más largo avanza con lo cantado.
const MAX_TEXT_W: f32 = 360.0;
/// Ancho mínimo de la píldora: tapa siempre la línea de reposo (88) y sus orejas.
const MIN_W: f32 = 120.0;
/// Alto de la píldora (sin la franja del avance de la tarjeta).
const PILL_H: f32 = 34.0;
/// Franja del avance arriba de la píldora de la tarjeta: es la línea de reposo, ensanchada.
const BAND_H: f32 = 3.0;
/// Margen a los lados del texto sin carátula.
const PAD_X: f32 = 18.0;
/// Lado de la carátula en el notch y la burbuja.
const COVER: f32 = 22.0;
/// Margen a los lados para las orejas del notch y el rebote del resorte.
const MARGIN: f32 = 16.0;
/// Espacio que suman la carátula y las barras a los lados del verso.
const EXTRA_W: f32 = 80.0;
const FONT: f32 = 14.0;
/// Cuánto sube cada verso al entrar y al salir: poco, para no salirse de la píldora.
const RISE: f32 = 6.0;
/// Cuánto tarda el cambio de verso: la primera mitad sale el anterior, la segunda entra el nuevo.
const FADE_SECS: f32 = 0.3;
/// Degradado que borra los bordes de un verso largo mientras avanza.
const EDGE_FADE: f32 = 22.0;
/// Con el mouse cerca la píldora queda así de visible.
const NEAR_ALPHA: f32 = 0.2;
/// Distancia a la píldora que cuenta como "cerca".
const NEAR_DISTANCE: f32 = 24.0;

/// Lo que muestra la píldora.
#[derive(Clone, Copy)]
pub enum Content<'a> {
    /// Un verso (o la cuenta del temporizador). `sung`: hasta dónde va cantado.
    Verse { text: &'a str, sung: Option<f32> },
    /// Parte sin voz: segundos que faltan para el próximo verso y cuánto pasó de ella (0 a 1).
    Instrumental { seconds: u32, elapsed: f32 },
}

/// Un cuadro del proyector.
pub struct Frame<'a> {
    pub content: Option<Content<'a>>,
    /// Centro horizontal y borde superior de la ventana de la isla (píxeles de pantalla).
    pub cx: i32,
    pub top: i32,
    pub translucent: bool,
    pub blur_radius: u32,
    pub cover: Option<&'a Pixmap>,
    /// Color de la carátula: el avance, las barras y lo ya cantado.
    pub accent: [u8; 3],
    pub progress: Option<f32>,
    pub playing: bool,
    /// El mouse está cerca: se aclara para dejar ver lo de abajo.
    pub near: bool,
}

/// Verso maquetado en una sola línea (medidas en píxeles físicos).
struct Verse {
    text: String,
    layout: IDWriteTextLayout,
    w: f32,
    h: f32,
    /// Es la cuenta de una parte sin voz: cambia cada segundo sin animar el cambio.
    instrumental: bool,
}

pub struct Projector {
    hwnd: HWND,
    surface: Surface,
    target: ID2D1DCRenderTarget,
    dwrite: IDWriteFactory,
    format: IDWriteTextFormat,
    scale: f32,
    /// Verso mostrado (se mantiene mientras se desvanece al terminar la letra).
    verse: Option<Verse>,
    /// Verso anterior y hasta dónde había avanzado, mientras sale.
    previous: Option<(Verse, f32)>,
    /// Cuánto avanzó el verso actual (verso largo), en píxeles físicos.
    offset: f32,
    since: Instant,
    /// 0 = escondido, 1 = a la vista.
    presence: Spring,
    /// 1 = normal; `NEAR_ALPHA` con el mouse cerca.
    dim: Spring,
    /// Ancho de la píldora (píxeles físicos), con resorte para ajustarse a cada verso.
    width: Spring,
    shown: bool,
    last_frame: Instant,
    backdrop: crate::backdrop::LazyBackdrop,
    blur_radius: u32,
    drawn: Option<([f32; 11], bool)>,
    position: Option<(i32, i32)>,
    /// Píldora en pantalla (x, y, ancho, alto), para saber si el mouse está cerca.
    rect: Option<(f32, f32, f32, f32)>,
    #[cfg(test)]
    frames_drawn: u64,
}

impl Projector {
    /// La isla a la que se avisa cuando se hace clic en la píldora.
    pub fn send_clicks_to(&self, island: HWND) {
        unsafe {
            windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
                self.hwnd,
                windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                island.0 as isize,
            );
        }
    }

    pub fn new(scale: f32) -> Result<Self> {
        unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = w!("NochoLetra");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(projector_proc),
                hInstance: instance.into(),
                lpszClassName: class,
                ..Default::default()
            };
            RegisterClassExW(&wc);
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class,
                w!("Letra de Nocho"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance.into()),
                None,
            )?;

            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            })?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let format = verse_format(&dwrite, scale)?;
            let (w, h) = window_size(scale);
            Ok(Self {
                hwnd,
                surface: Surface::new(w, h)?,
                target,
                dwrite,
                format,
                scale,
                verse: None,
                previous: None,
                offset: 0.0,
                since: Instant::now(),
                presence: Spring::new(0.0, 260.0, 22.0),
                dim: Spring::new(1.0, 260.0, 26.0),
                width: Spring::new(0.0, 260.0, 24.0),
                shown: false,
                last_frame: Instant::now(),
                backdrop: crate::backdrop::LazyBackdrop::default(),
                blur_radius: 16,
                drawn: None,
                position: None,
                rect: None,
                #[cfg(test)]
                frames_drawn: 0,
            })
        }
    }

    /// Cuánto se ve (0 = escondido, 1 = a la vista).
    #[cfg(test)]
    pub fn presence(&self) -> f32 {
        self.presence.value
    }

    /// Tapa lo que queda de la isla en el borde: la isla dibuja ahí solo la zona del mouse.
    /// Con el mouse cerca (aclarada) la isla vuelve a verse debajo.
    pub fn covers(&self) -> bool {
        self.shown && self.presence.value > 0.6 && self.dim.value > 0.6
    }

    /// El punto (píxeles de pantalla) está sobre la píldora o cerca de ella.
    pub fn is_near(&self, x: i32, y: i32) -> bool {
        let Some((rx, ry, rw, rh)) = self.rect.filter(|_| self.shown) else {
            return false;
        };
        let d = NEAR_DISTANCE * self.scale;
        let (x, y) = (x as f32, y as f32);
        x >= rx - d && x <= rx + rw + d && y >= ry - d && y <= ry + rh + d
    }

    /// Oculta de inmediato, incluso si se detiene el temporizador por pantalla completa.
    pub fn hide(&mut self) {
        if let Some(backdrop) = self.backdrop.as_mut() {
            backdrop.hide();
        }
        if self.shown {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.shown = false;
        }
        self.presence.reset(0.0);
        self.verse = None;
        self.previous = None;
        self.drawn = None;
        self.rect = None;
        self.last_frame = Instant::now();
    }

    pub fn defer_move(&self, batch: HDWP, dx: i32) -> Result<HDWP> {
        if !self.shown {
            return Ok(batch);
        }
        let mut rect = RECT::default();
        let batch = unsafe {
            GetWindowRect(self.hwnd, &mut rect)?;
            DeferWindowPos(
                batch,
                self.hwnd,
                None,
                rect.left + dx,
                rect.top,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            )?
        };
        if let Some(backdrop) = self.backdrop.as_ref() {
            backdrop.defer_move(batch, dx)
        } else {
            Ok(batch)
        }
    }

    pub fn moved_by(&mut self, dx: i32) {
        if self.shown {
            if let Some((x, _)) = self.position.as_mut() {
                *x += dx;
            }
            if let Some(rect) = self.rect.as_mut() {
                rect.0 += dx as f32;
            }
            if let Some(backdrop) = self.backdrop.as_mut() {
                backdrop.moved_by(dx);
            }
        }
    }

    pub fn bottom(&self) -> Option<i32> {
        let (_, y, _, h) = self.rect.filter(|_| self.shown)?;
        Some((y + h).ceil() as i32)
    }

    /// Cambió el DPI: letra y ventana se rehacen a la nueva escala.
    pub fn set_scale(&mut self, scale: f32) {
        if scale == self.scale {
            return;
        }
        let (w, h) = window_size(scale);
        if let (Ok(format), Ok(surface)) = (verse_format(&self.dwrite, scale), Surface::new(w, h)) {
            self.format = format;
            self.surface = surface;
            self.scale = scale;
            // El verso se vuelve a maquetar con la letra nueva en el siguiente cuadro.
            self.verse = None;
            self.previous = None;
            self.drawn = None;
        }
    }

    /// Dibuja la píldora con `frame.content` (o la esconde con `None`). Devuelve `true` mientras
    /// se mueve (resortes o cambio de verso): hay que seguir dibujando cuadros.
    pub fn render(&mut self, frame: &Frame) -> bool {
        self.blur_radius = frame.blur_radius;
        let dt = self.last_frame.elapsed().as_secs_f32().min(0.05);
        self.last_frame = Instant::now();

        let (text, instrumental) = match frame.content {
            Some(Content::Verse { text, .. }) => (Some(text.to_string()), false),
            Some(Content::Instrumental { seconds, .. }) => (Some(clock(seconds)), true),
            None => (None, false),
        };
        if let Some(text) = text {
            if self.verse.as_ref().is_none_or(|v| v.text != text) {
                let appearing = self.presence.value < 0.05;
                if let Some(verse) = self.layout(&text, instrumental) {
                    // La cuenta de una parte sin voz cambia cada segundo: sin animar.
                    let ticking =
                        instrumental && self.verse.as_ref().is_some_and(|v| v.instrumental);
                    if !appearing && !ticking {
                        self.previous = self.verse.take().map(|v| (v, self.offset));
                        self.since = Instant::now();
                    }
                    if appearing {
                        self.previous = None;
                        self.since = Instant::now() - std::time::Duration::from_secs(1);
                    }
                    self.offset = 0.0;
                    let w = self.pill_width(&verse, frame.cover.is_some());
                    if appearing {
                        // Al aparecer ya tiene su tamaño: solo se desvanece.
                        self.width.reset(w);
                    } else {
                        self.width.set_target(w);
                    }
                    self.verse = Some(verse);
                    self.drawn = None;
                }
            } else if let Some(verse) = &self.verse {
                // La carátula puede llegar después del verso: cambia el ancho.
                let w = self.pill_width(verse, frame.cover.is_some());
                self.width.set_target(w);
            }
        }
        self.presence
            .set_target(if frame.content.is_some() { 1.0 } else { 0.0 });
        self.dim
            .set_target(if frame.near { NEAR_ALPHA } else { 1.0 });
        let mut moving = self.presence.step(dt);
        moving |= self.dim.step(dt);
        moving |= self.width.step(dt);
        let fade = (self.since.elapsed().as_secs_f32() / FADE_SECS).min(1.0);
        moving |= fade < 1.0;
        if fade >= 1.0 {
            self.previous = None;
        }

        let visible = self.presence.value > 0.01;
        if !visible {
            if let Some(backdrop) = self.backdrop.as_mut() {
                backdrop.hide();
            }
            if self.shown {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
                self.shown = false;
            }
            return moving;
        }
        self.draw(fade, frame);
        if !self.shown {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                // `WS_EX_TOPMOST` solo ordena al crearla: otra barra fija arriba (GlassBar,
                // por ejemplo) que se mostró después la tapaba. Al aparecer, vuelve al frente.
                let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
            self.shown = true;
        }
        if let Some(backdrop) = self.backdrop.as_mut() {
            backdrop.place_behind(self.hwnd);
        }
        moving
    }

    fn layout(&self, text: &str, instrumental: bool) -> Option<Verse> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let layout = self
                .dwrite
                .CreateTextLayout(&wide, &self.format, 8192.0, f32::MAX)
                .ok()?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m).ok()?;
            Some(Verse {
                text: text.to_string(),
                layout,
                w: m.widthIncludingTrailingWhitespace.max(m.width),
                h: m.height,
                instrumental,
            })
        }
    }

    /// Espacio a la izquierda y a la derecha del texto (píxeles físicos).
    fn sides(&self, cover: bool) -> (f32, f32) {
        let s = self.scale;
        match crate::island::style() {
            IslandStyle::Card => (PAD_X * s, PAD_X * s),
            _ if cover => ((8.0 + COVER + 10.0) * s, (10.0 + STATIC_BARS_W + 14.0) * s),
            _ => (PAD_X * s, (10.0 + STATIC_BARS_W + 14.0) * s),
        }
    }

    /// Ancho de lo que va en el medio: el verso (hasta `MAX_TEXT_W`) o, sin voz, el ícono, los
    /// puntos y la cuenta.
    fn content_width(&self, verse: &Verse) -> f32 {
        let s = self.scale;
        if verse.instrumental {
            (16.0 + 8.0 + 28.0 + 10.0) * s + verse.w
        } else {
            verse.w.min(MAX_TEXT_W * s)
        }
    }

    fn pill_width(&self, verse: &Verse, cover: bool) -> f32 {
        let (left, right) = self.sides(cover);
        (left + self.content_width(verse) + right).max(MIN_W * self.scale)
    }

    fn draw(&mut self, fade: f32, frame: &Frame) {
        let s = self.scale;
        let style = crate::island::style();
        let (sw, sh) = (self.surface.width as f32, self.surface.height as f32);
        let band = if style == IslandStyle::Card {
            BAND_H * s
        } else {
            0.0
        };
        let w = self.width.value.clamp(1.0, sw - 2.0 * MARGIN * s);
        let h = (PILL_H * s + band).min(sh);
        let x = (sw - w) / 2.0;
        let y = if style == IslandStyle::Bubble {
            BUBBLE_REST_GAP * s
        } else {
            0.0
        };
        let r = if style == IslandStyle::Bubble {
            h / 2.0
        } else {
            16.0 * s
        };
        let translucent = frame.translucent && !style.opaque();
        let window_x = frame.cx - self.surface.width as i32 / 2;

        let translucent = if translucent {
            self.backdrop.get_or_create().is_some_and(|backdrop| {
                backdrop.show(
                    self.hwnd,
                    (window_x, frame.top, self.surface.width, self.surface.height),
                    // Las esquinas de arriba del desenfoque quedan por encima de la pantalla:
                    // la píldora va pegada al borde con esas esquinas rectas.
                    (x, y - r, w, h + r, r),
                    (self.blur_radius as f32 * s).round() as u32,
                    self.presence.value,
                )
            })
        } else {
            self.backdrop.clear();
            false
        };

        let cover = frame.cover.filter(|_| style != IslandStyle::Card);
        let (left, right) = self.sides(cover.is_some());
        // Lo que se ve del texto: entre la carátula y las barras.
        let area = (x + left, (w - left - right).max(0.0));
        // Un verso largo avanza para que lo cantado quede a la vista.
        let sung = match frame.content {
            Some(Content::Verse { sung, .. }) => sung,
            _ => None,
        };
        if let Some(verse) = self.verse.as_ref().filter(|v| !v.instrumental) {
            let overflow = verse.w - area.1;
            self.offset = if overflow > 0.0 {
                let edge = sung.map_or(0.0, |pos| sung_rects(&verse.layout, pos, verse.w)[1].right);
                (edge - area.1 * 0.6).clamp(0.0, overflow)
            } else {
                0.0
            };
        }
        let instrumental = match frame.content {
            Some(Content::Instrumental { elapsed, .. }) => Some(elapsed),
            _ => None,
        };
        let progress_px = frame
            .progress
            .map_or(-1.0, |p| (p.clamp(0.0, 1.0) * w).round());

        let position = (window_x, frame.top);
        let alpha = self.presence.value.clamp(0.0, 1.0) * self.dim.value.clamp(0.0, 1.0);
        let key = (
            [
                w.round(),
                fade,
                sung.unwrap_or(-1.0),
                alpha,
                self.offset.round(),
                progress_px,
                instrumental.map_or(-1.0, |e| (e * 3.0).floor()),
                f32::from(u8::from(frame.playing)),
                frame
                    .cover
                    .map_or(0.0, |c| c.data().as_ptr() as usize as f32),
                f32::from(u8::from(style == IslandStyle::Bubble)) + 2.0 * band,
                frame.accent.iter().map(|&c| f32::from(c)).sum(),
            ],
            translucent,
        );
        self.rect = Some(((position.0 as f32) + x, (position.1 as f32) + y, w, h));
        if self.drawn == Some(key) {
            // Mover una imagen ya dibujada no necesita copiar el DIB ni rasterizar texto.
            if self.position == Some(position) {
                return;
            }
            if unsafe {
                windows::Win32::UI::WindowsAndMessaging::SetWindowPos(
                    self.hwnd,
                    None,
                    position.0,
                    position.1,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                )
            }
            .is_ok()
            {
                self.position = Some(position);
                return;
            }
        }

        let pixmap = &mut self.surface.pixmap;
        pixmap.fill(Color::TRANSPARENT);
        let mut paint = Paint {
            anti_alias: true,
            ..Default::default()
        };
        if translucent {
            paint.set_color_rgba8(20, 20, 24, 100);
        } else {
            paint.set_color_rgba8(0, 0, 0, 255);
        }
        // La tarjeta y el notch van pegados al borde, con las orejas que los funden con él; la
        // burbuja flota.
        let shape = if style == IslandStyle::Bubble {
            rounded_rect_path(x, y, w, h, r)
        } else {
            notch_path(x, y, w, h, r, NOTCH_EAR.0 * s)
        };
        if let Some(path) = &shape {
            pixmap.fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
        }
        if style == IslandStyle::Bubble || translucent {
            paint.set_color_rgba8(255, 255, 255, 30);
            if let Some(border) = rounded_rect_path(x + 0.5, y + 0.5, w - 1.0, h - 1.0, r - 0.5) {
                stroke_path(pixmap, &paint, &border, 1.0);
            }
        }
        let [ar, ag, ab] = frame.accent;
        let cy = y + band + (h - band) / 2.0;
        match style {
            IslandStyle::Card => {
                // La línea de reposo, ensanchada: el avance arriba de todo.
                paint.set_color_rgba8(255, 255, 255, 40);
                fill_rounded_rect(pixmap, &paint, x, y, w, band, 0.0);
                if let Some(p) = frame.progress {
                    paint.set_color_rgba8(ar, ag, ab, 255);
                    fill_rounded_rect(pixmap, &paint, x, y, w * p.clamp(0.0, 1.0), band, 0.0);
                }
            }
            IslandStyle::Notch | IslandStyle::Bubble => {
                let side = COVER * s;
                let cover_x = x + 8.0 * s;
                if cover.is_some() {
                    let radius = if style == IslandStyle::Bubble {
                        side / 2.0
                    } else {
                        6.0 * s
                    };
                    draw_cover(pixmap, cover, cover_x, cy - side / 2.0, side, radius, 1.0);
                }
                let bars_x = x + w - (14.0 + STATIC_BARS_W) * s;
                draw_static_bars(pixmap, bars_x, cy, s, frame.accent, frame.playing);
                if let Some(p) = frame.progress {
                    let p = p.clamp(0.0, 1.0);
                    if style == IslandStyle::Bubble && cover.is_some() {
                        // Un anillo alrededor de la carátula redonda.
                        ring(
                            pixmap,
                            cover_x + side / 2.0,
                            cy,
                            side / 2.0 + 2.0 * s,
                            p,
                            s,
                            frame.accent,
                        );
                    } else {
                        // Un hilo en el borde inferior del notch.
                        let (lx, lw) = (x + r, (w - 2.0 * r).max(0.0));
                        let ly = y + h - 2.5 * s;
                        paint.set_color_rgba8(255, 255, 255, 36);
                        fill_rounded_rect(pixmap, &paint, lx, ly, lw, 2.0 * s, s);
                        paint.set_color_rgba8(ar, ag, ab, 255);
                        fill_rounded_rect(pixmap, &paint, lx, ly, lw * p, 2.0 * s, s);
                    }
                }
            }
        }
        if let Some(elapsed) = instrumental {
            // Ícono y tres puntos que se van llenando hasta que vuelve la voz.
            paint.set_color_rgba8(ar, ag, ab, 255);
            let ix = area.0 + 8.0 * s;
            draw_notice_icon(pixmap, &paint, NoticeIcon::Music, ix, cy, 0.5 * s);
            for i in 0..3 {
                let lit = (elapsed.clamp(0.0, 1.0) * 3.0 - i as f32).clamp(0.0, 1.0);
                paint.set_color_rgba8(255, 255, 255, (64.0 + 191.0 * lit) as u8);
                fill_circle(
                    pixmap,
                    &paint,
                    ix + (16.0 + 3.0 + i as f32 * 11.0) * s,
                    cy,
                    3.0 * s,
                );
            }
        }
        self.surface.copy_to_dib();

        let sung_color = vivid(frame.accent);
        let mut text_drawn = self.verse.is_none();
        if let Some(verse) = &self.verse {
            let full = RECT {
                left: 0,
                top: 0,
                right: self.surface.width as i32,
                bottom: self.surface.height as i32,
            };
            unsafe {
                if self.target.BindDC(self.surface.dc, &full).is_ok() {
                    self.target.BeginDraw();
                    // Todo el texto queda dentro de la píldora: el cambio de verso no la cruza.
                    let clip = D2D_RECT_F {
                        left: area.0,
                        top: y + band,
                        right: area.0 + area.1,
                        bottom: y + h,
                    };
                    self.target
                        .PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED);
                    let rise = RISE * s;
                    let (text_left, text_w) = if verse.instrumental {
                        (area.0 + (16.0 + 8.0 + 28.0 + 10.0) * s, verse.w)
                    } else {
                        (area.0, area.1)
                    };
                    let mut ok = true;
                    // Primero sale el anterior y después entra el nuevo: nunca se pisan.
                    if let Some((old, old_offset)) = &self.previous {
                        let t = ease((fade * 2.0).min(1.0));
                        ok &= self.draw_verse(
                            old,
                            (text_left, text_w),
                            cy - rise * t,
                            *old_offset,
                            1.0 - t,
                            Some(f32::MAX),
                            sung_color,
                        );
                    }
                    let (start_y, alpha) = if self.previous.is_some() {
                        let t = ease((fade * 2.0 - 1.0).max(0.0));
                        (rise * (1.0 - t), t)
                    } else {
                        (0.0, 1.0)
                    };
                    let sung = if verse.instrumental { None } else { sung };
                    ok &= self.draw_verse(
                        verse,
                        (text_left, text_w),
                        cy + start_y,
                        self.offset,
                        alpha,
                        sung,
                        sung_color,
                    );
                    self.target.PopAxisAlignedClip();
                    // Un verso largo se desvanece en los bordes por donde sigue.
                    if !translucent && !verse.instrumental && verse.w > area.1 {
                        let left_fade = self.offset > 0.5;
                        let right_fade = self.offset < verse.w - area.1 - 0.5;
                        self.edge_fades(&clip, left_fade, right_fade);
                    }
                    text_drawn = ok && self.target.EndDraw(None, None).is_ok();
                }
            }
        }

        let pos = POINT {
            x: position.0,
            y: position.1,
        };
        let size = SIZE {
            cx: self.surface.width as i32,
            cy: self.surface.height as i32,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (alpha * 255.0) as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            let sent = UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&pos),
                Some(&size),
                Some(self.surface.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
            .is_ok();
            self.drawn = (sent && text_drawn).then_some(key);
            if sent {
                self.position = Some(position);
                #[cfg(test)]
                {
                    self.frames_drawn += 1;
                }
            }
        }
    }

    /// Dibuja un verso centrado en `area` (o desde su borde izquierdo si no cabe, corrido
    /// `offset`), con su centro vertical en `cy`. Lo cantado (`sung`) va con `sung_color`.
    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_verse(
        &self,
        verse: &Verse,
        area: (f32, f32),
        cy: f32,
        offset: f32,
        alpha: f32,
        sung: Option<f32>,
        sung_color: [u8; 3],
    ) -> bool {
        if alpha <= 0.0 {
            return true;
        }
        let x = if verse.w <= area.1 {
            area.0 + (area.1 - verse.w) / 2.0
        } else {
            area.0 - offset
        };
        let origin = windows_numerics::Vector2 {
            X: x,
            Y: cy - verse.h / 2.0,
        };
        let unsung = if verse.instrumental {
            D2D1_COLOR_F {
                r: 0.66,
                g: 0.66,
                b: 0.68,
                a: alpha,
            }
        } else {
            D2D1_COLOR_F {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: if sung.is_some() {
                    alpha * UNSUNG_ALPHA
                } else {
                    alpha
                },
            }
        };
        let Ok(brush) = self.target.CreateSolidColorBrush(&unsung, None) else {
            return false;
        };
        self.target
            .DrawTextLayout(origin, &verse.layout, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
        if let Some(pos) = sung.filter(|&p| p > 0.0) {
            let [r, g, b] = sung_color;
            brush.SetColor(&D2D1_COLOR_F {
                r: f32::from(r) / 255.0,
                g: f32::from(g) / 255.0,
                b: f32::from(b) / 255.0,
                a: alpha,
            });
            let pos = pos.min(verse.text.encode_utf16().count() as f32);
            let rect = sung_rects(&verse.layout, pos, verse.w)[1];
            if rect.right > rect.left && rect.bottom > rect.top {
                let clip = D2D_RECT_F {
                    left: origin.X + rect.left,
                    top: origin.Y + rect.top,
                    right: origin.X + rect.right,
                    bottom: origin.Y + rect.bottom,
                };
                self.target
                    .PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED);
                self.target.DrawTextLayout(
                    origin,
                    &verse.layout,
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
                self.target.PopAxisAlignedClip();
            }
        }
        true
    }

    /// Degradados del color de la píldora sobre los bordes del texto, para que un verso largo
    /// no quede cortado en seco.
    unsafe fn edge_fades(&self, clip: &D2D_RECT_F, left: bool, right: bool) {
        let fade = EDGE_FADE * self.scale;
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: D2D1_COLOR_F {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                },
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: D2D1_COLOR_F {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 0.0,
                },
            },
        ];
        let Ok(collection) = self.target.CreateGradientStopCollection(
            &stops,
            D2D1_GAMMA_2_2,
            D2D1_EXTEND_MODE_CLAMP,
        ) else {
            return;
        };
        for (shown, from, to) in [
            (left, clip.left, clip.left + fade),
            (right, clip.right, clip.right - fade),
        ] {
            if !shown {
                continue;
            }
            let properties = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: windows_numerics::Vector2 { X: from, Y: 0.0 },
                endPoint: windows_numerics::Vector2 { X: to, Y: 0.0 },
            };
            if let Ok(brush) = self
                .target
                .CreateLinearGradientBrush(&properties, None, &collection)
            {
                let rect = D2D_RECT_F {
                    left: from.min(to),
                    top: clip.top,
                    right: from.max(to),
                    bottom: clip.bottom,
                };
                self.target.FillRectangle(&rect, &brush);
            }
        }
    }
}

impl Drop for Projector {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// Color de lo cantado: el de la carátula llevado a su brillo máximo, para que se lea sobre el
/// negro aunque la carátula sea oscura; una carátula gris o negra da blanco.
fn vivid(accent: [u8; 3]) -> [u8; 3] {
    let max = accent.into_iter().max().unwrap_or(0);
    if max < 8 {
        return [255; 3];
    }
    accent.map(|c| {
        let full = u16::from(c) * 255 / u16::from(max);
        (255 - (255 - full) * 80 / 100) as u8
    })
}

/// Suaviza el cambio de verso: rápido al principio y frenando al final.
fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Cuenta de una parte sin voz: "0:08".
fn clock(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Anillo del avance alrededor de la carátula redonda de la burbuja, desde arriba y en el
/// sentido del reloj.
fn ring(
    pixmap: &mut Pixmap,
    cx: f32,
    cy: f32,
    radius: f32,
    progress: f32,
    s: f32,
    accent: [u8; 3],
) {
    let mut paint = Paint {
        anti_alias: true,
        ..Default::default()
    };
    let arc = |to: f32| {
        let steps = ((48.0 * to).ceil() as usize).max(1);
        let mut pb = PathBuilder::new();
        for i in 0..=steps {
            let a =
                -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * to * i as f32 / steps as f32;
            let (px, py) = (cx + radius * a.cos(), cy + radius * a.sin());
            if i == 0 {
                pb.move_to(px, py);
            } else {
                pb.line_to(px, py);
            }
        }
        pb.finish()
    };
    paint.set_color_rgba8(255, 255, 255, 40);
    if let Some(path) = arc(1.0) {
        stroke_path(pixmap, &paint, &path, 2.0 * s);
    }
    if progress > 0.0 {
        let [r, g, b] = accent;
        paint.set_color_rgba8(r, g, b, 255);
        if let Some(path) = arc(progress) {
            stroke_path(pixmap, &paint, &path, 2.0 * s);
        }
    }
}

/// Tamaño de la ventana en píxeles físicos.
fn window_size(scale: f32) -> (u32, u32) {
    (
        ((MAX_TEXT_W + EXTRA_W + 2.0 * (PAD_X + MARGIN)) * scale).ceil() as u32,
        ((PILL_H + BAND_H + BUBBLE_REST_GAP + 4.0) * scale).ceil() as u32,
    )
}

/// Letra del verso: semibold y en una sola línea (un verso largo avanza con lo cantado).
fn verse_format(dwrite: &IDWriteFactory, scale: f32) -> Result<IDWriteTextFormat> {
    let format = make_format(dwrite, DWRITE_FONT_WEIGHT_SEMI_BOLD, FONT * scale)?;
    unsafe {
        format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
    }
    Ok(format)
}

/// La ventana no recibe el mouse ni el teclado: todo va a `DefWindowProcW`.
/// Clic en la píldora: se avisa a la isla guardada con `Projector::send_clicks_to`.
pub const WM_PROJECTOR_CLICK: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 22;

extern "system" fn projector_proc(
    hwnd: HWND,
    msg: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, PostMessageW, GWLP_USERDATA, WM_LBUTTONUP,
    };
    if msg == WM_LBUTTONUP {
        let island = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) };
        if island != 0 {
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(island as *mut core::ffi::c_void)),
                    WM_PROJECTOR_CLICK,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};

    fn frame<'a>(content: Option<Content<'a>>, cx: i32, top: i32, translucent: bool) -> Frame<'a> {
        Frame {
            content,
            cx,
            top,
            translucent,
            blur_radius: 16,
            cover: None,
            accent: [240, 160, 112],
            progress: Some(0.4),
            playing: true,
            near: false,
        }
    }

    fn verse(text: &str, sung: Option<f32>) -> Option<Content<'_>> {
        Some(Content::Verse { text, sung })
    }

    #[test]
    #[ignore = "requiere DWM; comprueba el renderizado del proyector fuera de pantalla"]
    fn reutiliza_cuadros_y_actualiza_texto_posicion_y_estilo() {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        }
        let mut projector = Projector::new(1.0).unwrap();
        let first = verse("Una letra de prueba", None);
        projector.render(&frame(first, -32000, -32000, true));
        projector.presence.reset(1.0);
        projector.since = Instant::now() - Duration::from_secs(1);
        projector.render(&frame(first, -32000, -32000, true));
        let frames = projector.frames_drawn;
        assert!(frames > 0);
        for _ in 0..200 {
            projector.render(&frame(first, -32000, -32000, true));
        }
        assert_eq!(
            projector.frames_drawn, frames,
            "un verso estable no se debe rasterizar de nuevo"
        );
        projector.render(&frame(first, -31900, -31980, true));
        assert_eq!(
            projector.frames_drawn, frames,
            "mover la píldora conserva el texto"
        );
        let mut rect = RECT::default();
        unsafe {
            GetWindowRect(projector.hwnd, &mut rect).unwrap();
        }
        assert_eq!(rect.left, -31900 - projector.surface.width as i32 / 2);
        assert_eq!(rect.top, -31980);
        projector.render(&frame(
            verse("Una letra de prueba", Some(3.5)),
            -31900,
            -31980,
            true,
        ));
        assert!(
            projector.frames_drawn > frames,
            "el resaltado debe actualizarse"
        );

        // Cambio de verso: el anterior sale dentro de la píldora y se suelta al terminar.
        let frames = projector.frames_drawn;
        let second = verse("Otra letra distinta", Some(3.5));
        assert!(projector.render(&frame(second, -31900, -31980, true)));
        assert!(
            projector.previous.is_some(),
            "el verso anterior debe seguir saliendo"
        );
        assert!(
            projector.frames_drawn > frames,
            "cambiar el verso invalida la imagen"
        );
        projector.since = Instant::now() - Duration::from_secs(1);
        projector.render(&frame(second, -31900, -31980, true));
        assert!(
            projector.previous.is_none(),
            "al terminar el cambio se suelta el anterior"
        );

        // La cuenta de una parte sin voz cambia sin animar el cambio.
        projector.render(&frame(
            Some(Content::Instrumental {
                seconds: 9,
                elapsed: 0.2,
            }),
            -31900,
            -31980,
            false,
        ));
        projector.since = Instant::now() - Duration::from_secs(1);
        projector.render(&frame(
            Some(Content::Instrumental {
                seconds: 8,
                elapsed: 0.3,
            }),
            -31900,
            -31980,
            false,
        ));
        assert!(
            projector.previous.is_none(),
            "la cuenta no se anima cada segundo"
        );

        // Con el mouse cerca se aclara y deja de tapar la isla.
        assert!(projector.covers());
        let mut near = frame(second, -31900, -31980, false);
        near.near = true;
        for _ in 0..60 {
            projector.last_frame = Instant::now() - Duration::from_millis(16);
            projector.render(&near);
        }
        assert!(
            !projector.covers(),
            "aclarada, la isla de abajo vuelve a verse"
        );

        projector.set_scale(1.25);
        assert!(
            projector.drawn.is_none(),
            "un cambio de DPI invalida el cuadro"
        );
        projector.hide();
    }

    /// Dibuja la píldora de la letra en cada diseño y estado y la guarda como BMP en la carpeta
    /// de `NOCHO_CAPTURAS` (se ignora por defecto: sirve para revisar el diseño a ojo).
    #[test]
    #[ignore]
    fn capturar_letra() {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        }
        let dir = std::path::PathBuf::from(
            std::env::var("NOCHO_CAPTURAS").unwrap_or_else(|_| "capturas".into()),
        );
        std::fs::create_dir_all(&dir).unwrap();
        let mut cover = Pixmap::new(64, 64).unwrap();
        cover.fill(Color::from_rgba8(217, 130, 91, 255));
        let long = "We were dancing all night long under the city lights until the morning came";
        let cases: [(&str, Content, Option<Content>, f32); 5] = [
            (
                "verso",
                Content::Verse {
                    text: "Can you feel it, make it real",
                    sung: Some(16.0),
                },
                None,
                1.0,
            ),
            (
                "cambio",
                Content::Verse {
                    text: "Can you touch it, make it stay",
                    sung: Some(0.0),
                },
                Some(Content::Verse {
                    text: "Can you feel it, make it real",
                    sung: Some(30.0),
                }),
                0.7,
            ),
            (
                "instrumental",
                Content::Instrumental {
                    seconds: 8,
                    elapsed: 0.5,
                },
                None,
                1.0,
            ),
            (
                "largo",
                Content::Verse {
                    text: long,
                    sung: Some(52.0),
                },
                None,
                1.0,
            ),
            (
                "cerca",
                Content::Verse {
                    text: "Can you feel it, make it real",
                    sung: Some(16.0),
                },
                None,
                1.0,
            ),
        ];
        for style in IslandStyle::ALL {
            crate::island::set_style(style);
            for (name, content, before, fade) in cases {
                let mut projector = Projector::new(1.5).unwrap();
                let mut f = frame(before.or(Some(content)), -32000, -32000, false);
                f.cover = Some(&cover);
                projector.render(&f);
                projector.presence.reset(1.0);
                f.content = Some(content);
                projector.render(&f);
                projector.since = Instant::now() - Duration::from_secs_f32(FADE_SECS * fade);
                if name == "cerca" {
                    projector.dim.reset(NEAR_ALPHA);
                }
                projector.drawn = None;
                projector.render(&f);
                let (w, h) = (projector.surface.width, projector.surface.height);
                let dib = projector.surface.dib().to_vec();
                let alpha = projector.presence.value * projector.dim.value;
                let mut file = Vec::new();
                let size = 54 + w * h * 4;
                file.extend(b"BM");
                file.extend(size.to_le_bytes());
                file.extend([0u8; 4]);
                file.extend(54u32.to_le_bytes());
                file.extend(40u32.to_le_bytes());
                file.extend((w as i32).to_le_bytes());
                file.extend((h as i32).to_le_bytes());
                file.extend(1u16.to_le_bytes());
                file.extend(32u16.to_le_bytes());
                file.extend([0u8; 24]);
                for y in (0..h as usize).rev() {
                    for px in dib[y * w as usize * 4..(y + 1) * w as usize * 4].chunks(4) {
                        // Sobre un fondo claro, como una ventana debajo.
                        let a = px[3] as f32 / 255.0 * alpha;
                        for &c in &px[..3] {
                            file.push((c as f32 * alpha + 200.0 * (1.0 - a)) as u8);
                        }
                        file.push(255);
                    }
                }
                let prefix = style.name().to_lowercase();
                std::fs::write(dir.join(format!("letra-{prefix}-{name}.bmp")), file).unwrap();
                projector.hide();
            }
        }
        crate::island::set_style(IslandStyle::Card);
    }
}
