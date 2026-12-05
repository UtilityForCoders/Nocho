//! Cabecera con pestañas y páginas de la isla que no son el reproductor (Compartir, el
//! temporizador y la música sin nada sonando), compartiendo geometría para dibujo y clics.
//!
//! La cabecera va arriba en todas las páginas: a la izquierda, un control segmentado con
//! Música, Compartir y Temporizador (la activa con su nombre, las demás solo con el ícono);
//! a la derecha, lo propio de la página (la salida de audio o el interruptor de recepción) y
//! los indicadores de batería y actualización. El contenido empieza en `CONTENT_Y`.
use crate::island::{self, Hit, LabelArea, NoticeIcon, EDGE};
use crate::text::LabelStyle;
use tiny_skia::{PathBuilder, Pixmap};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Music,
    Share,
    Timer,
}

impl Page {
    const ALL: [Page; 3] = [Page::Music, Page::Share, Page::Timer];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShareAction {
    Files = 1,
    Clipboard = 2,
    Device,
    Inbox,
    Receiving,
    /// Corta el envío en curso.
    Cancel,
    /// Vuelve a intentar el último envío que falló.
    Retry,
    /// Cierra el aviso del envío que falló.
    Dismiss,
}

/// Atajos de la música sin nada sonando.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quick {
    Timer,
    Water,
    Share,
}

/// Botones de la página del temporizador.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimerAction {
    Minutes(u32),
    /// La duración elegida en Configuración.
    Custom,
    Stopwatch,
    Pomodoro,
    Stop,
}

#[derive(Default)]
pub struct ShareState {
    pub receiving: bool,
    pub device_name: String,
    /// El equipo elegido respondió hace poco a la búsqueda en la red.
    pub online: bool,
    pub busy: bool,
    pub status: String,
    pub unread: usize,
    /// Hay un envío en curso.
    pub sending: bool,
    /// Fracción enviada; `None` mientras el otro equipo no acepta.
    pub progress: Option<f32>,
    /// Cuántos archivos lleva el envío en curso.
    pub items: usize,
    /// Por qué falló el último envío, si falló.
    pub failed: Option<String>,
    /// Archivos que se están arrastrando sobre la isla: (cantidad, bytes).
    pub drag: Option<(usize, u64)>,
}

/// La cuenta en marcha, ya escrita: ("12:34", "Foco 2 de 4").
pub struct TimerView {
    pub clock: String,
    pub caption: String,
}

/// Lo que cambia qué botones hay: se arma en cada movimiento del mouse, así que es liviano.
#[derive(Clone, Copy, Default)]
pub struct Layout {
    pub page: Page,
    /// En la música, no suena nada.
    pub empty_music: bool,
    /// Ancho lógico de los indicadores de la cabecera (ver `island::indicators_width`).
    pub indicators_w: f32,
    /// Se puede elegir la salida de audio de la app que suena.
    pub output: bool,
    pub sending: bool,
    pub failed: bool,
    pub dragging: bool,
    pub timer_running: bool,
}

/// Todo lo que se escribe en las páginas.
pub struct View<'a> {
    pub layout: Layout,
    /// Nombre de la salida de audio, para el botón de la cabecera.
    pub output: &'a str,
    pub share: &'a ShareState,
    pub timer: Option<TimerView>,
    /// Agua tomada hoy ("750 de 2000 ml").
    pub water: String,
    /// Duración elegida en Configuración para el temporizador personalizado.
    pub custom_minutes: u32,
}

/// Duraciones rápidas del temporizador, las mismas del menú.
const MINUTES: [u32; 6] = crate::tray::TIMER_MINUTES;

const TAB_Y: f32 = 12.0;
const TAB_H: f32 = 34.0;
/// Margen interior del control segmentado.
const TAB_INSET: f32 = 3.0;
/// Ancho lógico de una pestaña sin nombre (solo el ícono).
const TAB_ICON_W: f32 = 38.0;
/// Donde empieza el contenido de cada página, debajo de la cabecera.
pub const CONTENT_Y: f32 = 58.0;
/// Separación lógica entre elementos.
const GAP: f32 = 8.0;
/// Línea del nivel de volumen, pegada al borde superior de la isla.
const VOLUME_Y: f32 = 5.0;

/// Música sin nada sonando: aviso de qué hacer y una fila de atajos.
const EMPTY_TILES_Y: f32 = CONTENT_Y + 64.0;
const TILE_H: f32 = 44.0;
pub const EMPTY_HEIGHT: f32 = EMPTY_TILES_Y + TILE_H + 12.0;

/// Compartir: destino, zona para soltar (o el envío en curso) y recibidos.
const DEVICE_H: f32 = 48.0;
const ZONE_Y: f32 = CONTENT_Y + DEVICE_H + GAP;
const ZONE_H: f32 = 92.0;
const INBOX_Y: f32 = ZONE_Y + ZONE_H + GAP;
const INBOX_H: f32 = 36.0;
pub const SHARE_HEIGHT: f32 = INBOX_Y + INBOX_H + 12.0;

/// Temporizador: duraciones rápidas arriba y otros modos (o las duraciones, con la cuenta en
/// marcha) abajo.
const CHIPS_Y: f32 = CONTENT_Y + 22.0;
const CHIP_H: f32 = 40.0;
const MODES_Y: f32 = CHIPS_Y + CHIP_H + GAP;
const MODE_H: f32 = 36.0;
pub const TIMER_HEIGHT: f32 = MODES_Y + MODE_H + 12.0;

/// Burbuja: alto de las páginas, abajo de todo, y lo que suman al alto de cada página.
pub const PAGER_H: f32 = 28.0;
pub const PAGER_SPACE: f32 = PAGER_H + 10.0;
/// Separación entre el borde inferior de la burbuja y las páginas.
const PAGER_BOTTOM: f32 = 14.0;
/// Ancho de una página sin nombre (solo el ícono) en la burbuja.
const PAGER_ICON_W: f32 = 32.0;

/// La burbuja no lleva cabecera con pestañas: las páginas van abajo y arriba solo un título.
fn bubble() -> bool {
    island::style() == crate::settings::IslandStyle::Bubble
}

/// Ancho lógico de la isla abierta en el diseño actual.
fn width() -> f32 {
    island::width()
}

/// Alto lógico de una página que no es el reproductor (en la música, sin nada sonando). En la
/// burbuja suma las páginas de abajo.
pub fn page_height(page: Page) -> f32 {
    let base = match page {
        Page::Music => EMPTY_HEIGHT,
        Page::Share => SHARE_HEIGHT,
        Page::Timer => TIMER_HEIGHT,
    };
    if bubble() {
        base + PAGER_SPACE
    } else {
        base
    }
}

/// Centro vertical lógico de la cabecera; ahí van también la batería y la actualización.
pub const fn header_center_y() -> f32 {
    TAB_Y + TAB_H / 2.0
}

/// Ancho lógico de la pestaña de `tab` cuando está activa (con su nombre).
fn tab_width(tab: Page) -> f32 {
    match tab {
        Page::Music => 90.0,
        Page::Share => 110.0,
        Page::Timer => 132.0,
    }
}

/// Rectángulo lógico de cada pestaña en el control segmentado. En la burbuja las páginas van
/// centradas abajo, según el alto `height` de la isla.
fn tab_rect(page: Page, tab: Page, height: f32) -> [f32; 4] {
    if bubble() {
        let widths = Page::ALL.map(|p| {
            if p == page {
                tab_width(p) - 6.0
            } else {
                PAGER_ICON_W
            }
        });
        let total: f32 = widths.iter().sum::<f32>() + 4.0 * (widths.len() - 1) as f32;
        let mut x = (width() - total) / 2.0;
        let y = height - PAGER_BOTTOM - PAGER_H;
        for (current, w) in Page::ALL.into_iter().zip(widths) {
            if current == tab {
                return [x, y, w, PAGER_H];
            }
            x += w + 4.0;
        }
        unreachable!()
    }
    let mut x = EDGE + TAB_INSET;
    for current in Page::ALL {
        let w = if current == page {
            tab_width(current)
        } else {
            TAB_ICON_W
        };
        if current == tab {
            return [x, TAB_Y + TAB_INSET, w, TAB_H - 2.0 * TAB_INSET];
        }
        x += w + 2.0;
    }
    unreachable!()
}

/// Fondo del control segmentado.
fn tabs_rect(page: Page) -> [f32; 4] {
    let [x, _, w, _] = tab_rect(page, Page::Timer, 0.0);
    [EDGE, TAB_Y, x + w + TAB_INSET - EDGE, TAB_H]
}

/// Centro lógico de la pestaña `tab` con `page` activa, relativo a la esquina de la isla.
#[cfg(test)]
pub fn tab_center(page: Page, tab: Page) -> (f32, f32) {
    let [x, y, w, h] = tab_rect(page, tab, 0.0);
    (x + w / 2.0, y + h / 2.0)
}

/// Borde derecho lógico de lo que va en la cabecera, antes de los indicadores.
fn header_right(layout: &Layout) -> f32 {
    // En la burbuja los indicadores van abajo, junto a las páginas.
    let indicators = if bubble() { 0.0 } else { layout.indicators_w };
    width() - EDGE - indicators
}

/// Botón de la salida de audio, en la cabecera de la música.
fn output_rect(layout: &Layout) -> [f32; 4] {
    let right = header_right(layout);
    let [tx, _, tw, _] = tabs_rect(layout.page);
    let left = tx + tw + 10.0;
    let w = (right - left).clamp(0.0, 168.0);
    [right - w, TAB_Y + 2.0, w, TAB_H - 4.0]
}

/// Esquina inferior izquierda del botón de la salida de audio, en píxeles físicos de la ventana:
/// su menú se abre justo debajo.
pub fn output_anchor(bounds: (f32, f32, f32, f32, f32), scale: f32, layout: &Layout) -> (f32, f32) {
    let (left, top, _, _, _) = bounds;
    let [x, y, _, h] = output_rect(layout);
    (left + x * scale, top + (y + h + 6.0) * scale)
}

/// Interruptor de recepción, en la cabecera de Compartir.
fn receiving_rect(layout: &Layout) -> [f32; 4] {
    let w = 96.0;
    [header_right(layout) - w, TAB_Y + 2.0, w, TAB_H - 4.0]
}

fn row(y: f32, h: f32) -> [f32; 4] {
    [EDGE, y, width() - 2.0 * EDGE, h]
}

/// Parte `[x, y, w, h]` en `n` columnas iguales separadas por `GAP`.
fn columns(rect: [f32; 4], n: usize) -> impl Iterator<Item = [f32; 4]> {
    let [x, y, w, h] = rect;
    let cw = (w - GAP * (n as f32 - 1.0)) / n as f32;
    (0..n).map(move |i| [x + i as f32 * (cw + GAP), y, cw, h])
}

/// Botones de la zona central de Compartir mientras hay un envío en curso o uno falló.
fn zone_buttons(layout: &Layout) -> Vec<(Hit, [f32; 4])> {
    let [x, y, w, h] = row(ZONE_Y, ZONE_H);
    let right = x + w - 12.0;
    let cy = y + h / 2.0;
    if layout.sending {
        vec![(
            Hit::Share(ShareAction::Cancel),
            [right - 96.0, cy - 20.0, 96.0, 40.0],
        )]
    } else if layout.failed {
        vec![
            (
                Hit::Share(ShareAction::Retry),
                [right - 104.0, cy - 20.0, 104.0, 40.0],
            ),
            (
                Hit::Share(ShareAction::Dismiss),
                [right - 104.0 - GAP - 40.0, cy - 20.0, 40.0, 40.0],
            ),
        ]
    } else {
        let buttons = [x + 12.0, y + 40.0, w - 24.0, 40.0];
        columns(buttons, 2)
            .zip([ShareAction::Files, ShareAction::Clipboard])
            .map(|(rect, action)| (Hit::Share(action), rect))
            .collect()
    }
}

fn regions(height: f32, layout: &Layout) -> Vec<(Hit, [f32; 4])> {
    let mut regions: Vec<(Hit, [f32; 4])> = Page::ALL
        .iter()
        .map(|&tab| (Hit::Tab(tab), tab_rect(layout.page, tab, height)))
        .collect();
    match layout.page {
        Page::Music => {
            // En la burbuja la salida de audio se elige con el clic derecho.
            if layout.output && !bubble() {
                regions.push((Hit::Output, output_rect(layout)));
            }
            if layout.empty_music {
                let tiles = row(EMPTY_TILES_Y, TILE_H);
                let quick = quick_tiles();
                regions.extend(
                    columns(tiles, quick.len())
                        .zip(quick.iter().copied())
                        .map(|(rect, quick)| (Hit::Quick(quick), rect)),
                );
            }
        }
        Page::Share => {
            regions.push((Hit::Share(ShareAction::Receiving), receiving_rect(layout)));
            if !layout.dragging {
                regions.push((Hit::Share(ShareAction::Device), row(CONTENT_Y, DEVICE_H)));
                regions.extend(zone_buttons(layout));
                regions.push((Hit::Share(ShareAction::Inbox), row(INBOX_Y, INBOX_H)));
            }
        }
        Page::Timer => {
            let chips_y = if layout.timer_running {
                MODES_Y
            } else {
                CHIPS_Y
            };
            let chip_h = if layout.timer_running { MODE_H } else { CHIP_H };
            regions.extend(
                columns(row(chips_y, chip_h), MINUTES.len())
                    .zip(MINUTES)
                    .map(|(rect, minutes)| (Hit::Timer(TimerAction::Minutes(minutes)), rect)),
            );
            if layout.timer_running {
                regions.push((
                    Hit::Timer(TimerAction::Stop),
                    [width() - EDGE - 112.0, CONTENT_Y + 10.0, 112.0, 40.0],
                ));
            } else {
                regions.extend(
                    columns(row(MODES_Y, MODE_H), 3)
                        .zip([
                            TimerAction::Custom,
                            TimerAction::Stopwatch,
                            TimerAction::Pomodoro,
                        ])
                        .map(|(rect, action)| (Hit::Timer(action), rect)),
                );
            }
        }
    }
    regions
}

pub fn hit_test(
    bounds: (f32, f32, f32, f32, f32),
    scale: f32,
    layout: &Layout,
    x: f32,
    y: f32,
) -> Option<Hit> {
    let (left, top, _, height, _) = bounds;
    let (x, y) = ((x - left) / scale, (y - top) / scale);
    regions(height / scale, layout)
        .into_iter()
        .find(|(_, [rx, ry, w, h])| x >= *rx && x <= rx + w && y >= *ry && y <= ry + h)
        .map(|(hit, _)| hit)
}

/// Pinta en píxeles físicos a partir de medidas lógicas relativas a la esquina de la isla.
struct Canvas<'a> {
    pixmap: &'a mut Pixmap,
    left: f32,
    top: f32,
    scale: f32,
    alpha: f32,
    labels: Vec<LabelArea>,
}

impl Canvas<'_> {
    fn paint(&self, [r, g, b]: [u8; 3], opacity: f32) -> tiny_skia::Paint<'static> {
        let mut paint = tiny_skia::Paint {
            anti_alias: true,
            ..Default::default()
        };
        paint.set_color_rgba8(r, g, b, (opacity * self.alpha).clamp(0.0, 255.0) as u8);
        paint
    }

    fn fill(&mut self, rgb: [u8; 3], opacity: f32, [x, y, w, h]: [f32; 4], radius: f32) {
        let paint = self.paint(rgb, opacity);
        let s = self.scale;
        island::fill_rounded_rect(
            self.pixmap,
            &paint,
            self.left + x * s,
            self.top + y * s,
            w * s,
            h * s,
            radius * s,
        );
    }

    fn stroke_rect(
        &mut self,
        rgb: [u8; 3],
        opacity: f32,
        [x, y, w, h]: [f32; 4],
        radius: f32,
        width: f32,
        dash: Option<[f32; 2]>,
    ) {
        let paint = self.paint(rgb, opacity);
        let s = self.scale;
        let inset = width * s / 2.0;
        let Some(path) = island::rounded_rect_path(
            self.left + x * s + inset,
            self.top + y * s + inset,
            (w * s - 2.0 * inset).max(1.0),
            (h * s - 2.0 * inset).max(1.0),
            (radius * s - inset).max(0.0),
        ) else {
            return;
        };
        let stroke = tiny_skia::Stroke {
            width: (width * s).max(1.0),
            dash: dash.and_then(|[on, off]| tiny_skia::StrokeDash::new(vec![on * s, off * s], 0.0)),
            ..Default::default()
        };
        self.pixmap.stroke_path(
            &path,
            &paint,
            &stroke,
            tiny_skia::Transform::identity(),
            None,
        );
    }

    fn outline(&mut self, rgb: [u8; 3], opacity: f32, rect: [f32; 4], radius: f32) {
        self.stroke_rect(rgb, opacity, rect, radius, 1.0, None);
    }

    fn icon(&mut self, icon: NoticeIcon, rgb: [u8; 3], cx: f32, cy: f32, size: f32) {
        let paint = self.paint(rgb, 255.0);
        let s = self.scale;
        island::draw_notice_icon(
            self.pixmap,
            &paint,
            icon,
            self.left + cx * s,
            self.top + cy * s,
            s * size,
        );
    }

    /// Flecha hacia abajo (selector) o hacia la derecha (abre algo).
    fn chevron(&mut self, rgb: [u8; 3], cx: f32, cy: f32, right: bool) {
        let paint = self.paint(rgb, 200.0);
        let s = self.scale;
        let (x, y) = (self.left + cx * s, self.top + cy * s);
        let mut pb = PathBuilder::new();
        if right {
            pb.move_to(x - 2.2 * s, y - 4.5 * s);
            pb.line_to(x + 2.3 * s, y);
            pb.line_to(x - 2.2 * s, y + 4.5 * s);
        } else {
            pb.move_to(x - 4.5 * s, y - 2.2 * s);
            pb.line_to(x, y + 2.3 * s);
            pb.line_to(x + 4.5 * s, y - 2.2 * s);
        }
        island::stroke(self.pixmap, &paint, pb, 1.6 * s);
    }

    /// Cruz para cerrar.
    fn cross(&mut self, rgb: [u8; 3], cx: f32, cy: f32) {
        let paint = self.paint(rgb, 230.0);
        let s = self.scale;
        let (x, y) = (self.left + cx * s, self.top + cy * s);
        let d = 4.5 * s;
        let mut pb = PathBuilder::new();
        pb.move_to(x - d, y - d);
        pb.line_to(x + d, y + d);
        pb.move_to(x + d, y - d);
        pb.line_to(x - d, y + d);
        island::stroke(self.pixmap, &paint, pb, 1.8 * s);
    }

    /// Anillo de progreso: pista tenue y avance desde arriba en el sentido del reloj.
    fn ring(&mut self, rgb: [u8; 3], cx: f32, cy: f32, r: f32, fraction: Option<f32>) {
        let s = self.scale;
        let (x, y, r) = (self.left + cx * s, self.top + cy * s, r * s);
        let track = self.paint([255, 255, 255], 36.0);
        if let Some(circle) = PathBuilder::from_circle(x, y, r) {
            island::stroke_path(self.pixmap, &track, &circle, 3.5 * s);
        }
        // Sin avance (esperando que acepten), un cuarto de vuelta fijo indica espera.
        let fraction = fraction.unwrap_or(0.25).clamp(0.0, 1.0);
        let steps = (48.0 * fraction).ceil().max(1.0) as usize;
        let mut pb = PathBuilder::new();
        for i in 0..=steps {
            let a = -std::f32::consts::FRAC_PI_2
                + std::f32::consts::TAU * fraction * i as f32 / steps as f32;
            let (px, py) = (x + r * a.cos(), y + r * a.sin());
            if i == 0 {
                pb.move_to(px, py);
            } else {
                pb.line_to(px, py);
            }
        }
        let paint = self.paint(rgb, 255.0);
        island::stroke(self.pixmap, &paint, pb, 3.5 * s);
    }

    /// Interruptor encendido o apagado.
    fn switch(&mut self, accent: [u8; 3], on: bool, [x, y, w, h]: [f32; 4]) {
        if on {
            self.fill(accent, 255.0, [x, y, w, h], h / 2.0);
            self.fill(
                [14, 15, 18],
                255.0,
                [x + w - h + 3.0, y + 3.0, h - 6.0, h - 6.0],
                h,
            );
        } else {
            self.fill([255, 255, 255], 30.0, [x, y, w, h], h / 2.0);
            self.outline([255, 255, 255], 70.0, [x, y, w, h], h / 2.0);
            self.fill(
                [200, 200, 206],
                255.0,
                [x + 3.0, y + 3.0, h - 6.0, h - 6.0],
                h,
            );
        }
    }

    /// Texto en una caja lógica; `scroll` lo desplaza si no cabe.
    fn label(
        &mut self,
        text: impl Into<String>,
        [x, y, w, h]: [f32; 4],
        style: LabelStyle,
        alpha: f32,
        scroll: bool,
    ) {
        let s = self.scale;
        self.labels.push(LabelArea {
            text: text.into(),
            x: self.left + x * s,
            y: self.top + y * s,
            w: (w * s).max(0.0),
            h: h * s,
            alpha: self.alpha * alpha,
            style,
            scroll,
            centered: false,
        });
    }

    /// Texto centrado en una caja lógica.
    fn label_centered(
        &mut self,
        text: impl Into<String>,
        rect: [f32; 4],
        style: LabelStyle,
        alpha: f32,
    ) {
        self.label(text, rect, style, alpha, false);
        if let Some(label) = self.labels.last_mut() {
            label.centered = true;
        }
    }

    /// Botón con relleno: el principal en el color de la isla, el resto en blanco tenue.
    fn button(&mut self, rect: [f32; 4], accent: [u8; 3], primary: bool, hover: bool) {
        if primary {
            self.fill(accent, if hover { 255.0 } else { 232.0 }, rect, 12.0);
        } else {
            self.fill(WHITE, if hover { 34.0 } else { 18.0 }, rect, 12.0);
            self.outline(WHITE, 30.0, rect, 12.0);
        }
    }

    /// Botón con ícono y texto, centrados juntos (el ancho del texto se estima).
    #[allow(clippy::too_many_arguments)]
    fn icon_button(
        &mut self,
        rect: [f32; 4],
        accent: [u8; 3],
        primary: bool,
        hover: bool,
        icon: Option<NoticeIcon>,
        text: &str,
    ) {
        self.button(rect, accent, primary, hover);
        let [x, y, w, h] = rect;
        let style = if primary {
            LabelStyle::OnAccent
        } else {
            LabelStyle::Strong
        };
        let Some(icon) = icon else {
            self.label_centered(
                text,
                [x + 8.0, y + (h - 18.0) / 2.0, w - 16.0, 18.0],
                style,
                1.0,
            );
            return;
        };
        let text_w = (text.chars().count() as f32 * 7.0).min(w - 40.0);
        let icon_w = 24.0;
        let start = x + ((w - text_w - icon_w) / 2.0).max(8.0);
        let tone = if primary { [10, 18, 28] } else { WHITE };
        self.icon(icon, tone, start + 9.0, y + h / 2.0, 0.72);
        self.label(
            text,
            [
                start + icon_w,
                y + (h - 18.0) / 2.0,
                x + w - start - icon_w - 6.0,
                18.0,
            ],
            style,
            1.0,
            false,
        );
    }
}

const WHITE: [u8; 3] = [255, 255, 255];
/// Verde de "en línea" y ámbar de los problemas; se distinguen también por el texto.
const GREEN: [u8; 3] = [70, 209, 138];
const AMBER: [u8; 3] = [255, 180, 84];

/// "12 MB", "340 KB".
fn size_text(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    if bytes as f64 >= MB {
        format!("{:.0} MB", (bytes as f64 / MB).max(1.0))
    } else {
        format!("{} KB", bytes.div_ceil(1024).max(1))
    }
}

fn files_text(count: usize) -> String {
    if count == 1 {
        "1 archivo".into()
    } else {
        format!("{count} archivos")
    }
}

pub fn draw(
    pixmap: &mut Pixmap,
    bounds: (f32, f32, f32, f32, f32),
    scale: f32,
    alpha: f32,
    hovered: Option<Hit>,
    view: &View,
    color: crate::settings::IslandColor,
) -> Vec<LabelArea> {
    let (left, top, _, height, _) = bounds;
    let height = height / scale;
    let layout = &view.layout;
    let accent = color.light();
    let mut c = Canvas {
        pixmap,
        left,
        top,
        scale,
        alpha,
        labels: Vec::new(),
    };
    let hover = |hit: Hit| hovered == Some(hit);

    // Control segmentado: la pestaña activa con relleno y su nombre. En la burbuja son las
    // páginas de abajo, sin fondo, y arriba va el nombre de la página.
    let bubble = bubble();
    let tab_r = if bubble { PAGER_H / 2.0 } else { 9.0 };
    if bubble {
        let title = match layout.page {
            Page::Music if !layout.empty_music => None,
            Page::Music => Some("Música"),
            Page::Share => Some("Compartir"),
            Page::Timer => Some("Temporizador"),
        };
        if let Some(title) = title {
            c.label(
                title,
                [EDGE + 6.0, TAB_Y + (TAB_H - 22.0) / 2.0, 200.0, 22.0],
                LabelStyle::Heading,
                1.0,
                false,
            );
        }
    } else {
        c.fill(WHITE, 16.0, tabs_rect(layout.page), 12.0);
    }
    for tab in Page::ALL {
        let rect @ [x, y, w, h] = tab_rect(layout.page, tab, height);
        let active = tab == layout.page;
        if active {
            c.fill(WHITE, if bubble { 30.0 } else { 38.0 }, rect, tab_r);
        } else if hover(Hit::Tab(tab)) {
            c.fill(WHITE, 18.0, rect, tab_r);
        }
        let (icon, name) = match tab {
            Page::Music => (NoticeIcon::Music, "Música"),
            Page::Share => (NoticeIcon::Share, "Compartir"),
            Page::Timer => (NoticeIcon::Timer, "Temporizador"),
        };
        if active {
            c.icon(icon, WHITE, x + 18.0, y + h / 2.0, 0.66);
            c.label(
                name,
                [x + 32.0, y + (h - 18.0) / 2.0, w - 34.0, 18.0],
                LabelStyle::Strong,
                1.0,
                false,
            );
        } else {
            c.icon(icon, [190, 190, 198], x + w / 2.0, y + h / 2.0, 0.66);
        }
    }

    match layout.page {
        Page::Music => {
            if layout.output && !bubble {
                let rect @ [x, y, w, h] = output_rect(layout);
                if w > 60.0 {
                    c.fill(
                        WHITE,
                        if hover(Hit::Output) { 26.0 } else { 0.0 },
                        rect,
                        10.0,
                    );
                    c.outline(WHITE, 34.0, rect, 10.0);
                    c.icon(NoticeIcon::Audio, WHITE, x + 16.0, y + h / 2.0, 0.6);
                    c.label(
                        view.output,
                        [x + 30.0, y + (h - 18.0) / 2.0, w - 56.0, 18.0],
                        LabelStyle::Body,
                        1.0,
                        true,
                    );
                    c.chevron([170, 170, 178], x + w - 14.0, y + h / 2.0, false);
                }
            }
            if layout.empty_music {
                draw_empty_music(&mut c, view, accent, hovered);
            }
        }
        Page::Share => draw_share(&mut c, view, accent, hovered),
        Page::Timer => draw_timer(&mut c, view, accent, hovered),
    }
    c.labels
}

/// Atajos de la música sin nada sonando. La burbuja es más angosta y ya tiene el temporizador
/// en las páginas de abajo: quedan dos, con lugar para sus textos.
fn quick_tiles() -> &'static [Quick] {
    if bubble() {
        &[Quick::Water, Quick::Share]
    } else {
        &[Quick::Timer, Quick::Water, Quick::Share]
    }
}

fn draw_empty_music(c: &mut Canvas, view: &View, accent: [u8; 3], hovered: Option<Hit>) {
    let box_rect = [EDGE, CONTENT_Y, 52.0, 52.0];
    c.fill(WHITE, 16.0, box_rect, 13.0);
    c.icon(
        NoticeIcon::Music,
        [142, 142, 152],
        EDGE + 26.0,
        CONTENT_Y + 26.0,
        0.95,
    );
    let text_x = EDGE + 52.0 + 14.0;
    let text_w = width() - EDGE - text_x;
    c.label(
        "Nada sonando",
        [text_x, CONTENT_Y + 6.0, text_w, 20.0],
        LabelStyle::Heading,
        1.0,
        false,
    );
    c.label(
        "Pon música en cualquier app y aparecerá aquí",
        [text_x, CONTENT_Y + 28.0, text_w, 18.0],
        LabelStyle::Caption,
        1.0,
        true,
    );
    let tiles = row(EMPTY_TILES_Y, TILE_H);
    let quick = quick_tiles();
    for (rect, quick) in columns(tiles, quick.len()).zip(quick.iter().copied()) {
        let [x, y, w, h] = rect;
        let hover = hovered == Some(Hit::Quick(quick));
        c.fill(WHITE, if hover { 30.0 } else { 14.0 }, rect, 14.0);
        c.outline(WHITE, 22.0, rect, 14.0);
        let (icon, title, caption) = match quick {
            Quick::Timer => (
                NoticeIcon::Timer,
                "Temporizador",
                view.timer.as_ref().map(|t| t.clock.clone()),
            ),
            Quick::Water => (NoticeIcon::Water, "Agua", Some(view.water.clone())),
            Quick::Share => (
                NoticeIcon::Share,
                "Compartir",
                match view.share.unread {
                    0 => None,
                    1 => Some("1 nuevo".into()),
                    n => Some(format!("{n} nuevos")),
                },
            ),
        };
        c.icon(icon, accent, x + 20.0, y + h / 2.0, 0.72);
        let tx = x + 36.0;
        let tw = w - 40.0;
        match caption {
            Some(caption) => {
                c.label(
                    title,
                    [tx, y + 5.0, tw, 18.0],
                    LabelStyle::Strong,
                    1.0,
                    false,
                );
                c.label(
                    caption,
                    [tx, y + 22.0, tw, 16.0],
                    LabelStyle::Caption,
                    1.0,
                    true,
                );
            }
            None => c.label(
                title,
                [tx, y + (h - 18.0) / 2.0, tw, 18.0],
                LabelStyle::Strong,
                1.0,
                false,
            ),
        }
    }
}

fn draw_share(c: &mut Canvas, view: &View, accent: [u8; 3], hovered: Option<Hit>) {
    let state = view.share;
    let layout = &view.layout;
    let hover = |hit: Hit| hovered == Some(hit);

    // Interruptor de recepción en la cabecera.
    let rect @ [x, y, w, h] = receiving_rect(layout);
    let receiving = Hit::Share(ShareAction::Receiving);
    if hover(receiving) {
        c.fill(WHITE, 20.0, rect, 10.0);
    }
    c.label(
        "Recibir",
        [x + 8.0, y + (h - 18.0) / 2.0, w - 56.0, 18.0],
        LabelStyle::Body,
        1.0,
        false,
    );
    c.switch(
        accent,
        state.receiving,
        [x + w - 46.0, y + (h - 22.0) / 2.0, 40.0, 22.0],
    );

    if let Some((count, bytes)) = state.drag {
        // Arrastrando: toda la página es la zona para soltar.
        let area = row(CONTENT_Y, SHARE_HEIGHT - CONTENT_Y - 12.0);
        let [x, y, w, h] = area;
        c.fill(accent, 30.0, area, 18.0);
        c.stroke_rect(accent, 255.0, area, 18.0, 2.0, None);
        let cy = y + h / 2.0;
        c.icon(NoticeIcon::Download, accent, x + w / 2.0, cy - 30.0, 1.1);
        let title = if state.device_name.is_empty() {
            "Suelta para enviar".to_string()
        } else {
            format!("Suelta para enviar a {}", state.device_name)
        };
        c.label_centered(
            title,
            [x + 16.0, cy - 6.0, w - 32.0, 22.0],
            LabelStyle::Heading,
            1.0,
        );
        let caption = if bytes > 0 {
            format!("{} · {}", files_text(count), size_text(bytes))
        } else {
            files_text(count)
        };
        c.label_centered(
            caption,
            [x + 16.0, cy + 18.0, w - 32.0, 16.0],
            LabelStyle::Caption,
            1.0,
        );
        return;
    }

    // Destino.
    let rect @ [x, y, w, h] = row(CONTENT_Y, DEVICE_H);
    let device = Hit::Share(ShareAction::Device);
    c.fill(WHITE, if hover(device) { 28.0 } else { 14.0 }, rect, 14.0);
    c.outline(WHITE, 22.0, rect, 14.0);
    c.fill(WHITE, 20.0, [x + 8.0, y + 8.0, 32.0, 32.0], 10.0);
    c.icon(NoticeIcon::Laptop, WHITE, x + 24.0, y + h / 2.0, 0.72);
    let tx = x + 52.0;
    let status_w = 92.0;
    let tw = w - (tx - x) - status_w - 24.0;
    if state.device_name.is_empty() {
        c.label(
            "Vincula un equipo",
            [tx, y + 7.0, tw, 18.0],
            LabelStyle::Strong,
            1.0,
            false,
        );
        c.label(
            "Para enviarle archivos",
            [tx, y + 25.0, tw, 16.0],
            LabelStyle::Caption,
            1.0,
            false,
        );
    } else {
        c.label(
            "Enviar a",
            [tx, y + 7.0, tw, 16.0],
            LabelStyle::Caption,
            1.0,
            false,
        );
        c.label(
            state.device_name.clone(),
            [tx, y + 23.0, tw, 18.0],
            LabelStyle::Strong,
            1.0,
            true,
        );
        let (dot, text) = if state.online {
            (GREEN, "En línea")
        } else {
            ([150, 150, 158], "Sin ver")
        };
        let sx = x + w - status_w - 20.0;
        c.fill(dot, 255.0, [sx, y + h / 2.0 - 4.0, 8.0, 8.0], 4.0);
        c.label(
            text,
            [sx + 14.0, y + (h - 16.0) / 2.0, status_w - 14.0, 16.0],
            LabelStyle::Caption,
            1.0,
            false,
        );
    }
    c.chevron([170, 170, 178], x + w - 14.0, y + h / 2.0, false);

    // Zona central: soltar archivos, el envío en curso o el que falló.
    let zone @ [x, y, w, h] = row(ZONE_Y, ZONE_H);
    let buttons = zone_buttons(layout);
    if layout.sending {
        c.fill(WHITE, 14.0, zone, 18.0);
        let cy = y + h / 2.0;
        c.ring(accent, x + 30.0, cy, 14.0, state.progress);
        let [bx, ..] = buttons[0].1;
        let tw = bx - (x + 56.0) - 8.0;
        let title = if state.device_name.is_empty() {
            format!("Enviando {}", files_text(state.items))
        } else {
            format!(
                "Enviando {} a {}",
                files_text(state.items),
                state.device_name
            )
        };
        c.label(
            title,
            [x + 56.0, cy - 19.0, tw, 18.0],
            LabelStyle::Strong,
            1.0,
            true,
        );
        let caption = match state.progress {
            Some(fraction) => format!("{} %", (fraction * 100.0).floor() as u32),
            None if !state.status.is_empty() => state.status.clone(),
            None => "Esperando que el otro equipo acepte…".into(),
        };
        c.label(
            caption,
            [x + 56.0, cy + 1.0, tw, 16.0],
            LabelStyle::Caption,
            1.0,
            true,
        );
        let (hit, rect) = buttons[0];
        c.icon_button(rect, accent, false, hover(hit), None, "Cancelar");
    } else if let Some(error) = state.failed.as_ref().filter(|_| layout.failed) {
        c.fill(AMBER, 22.0, zone, 18.0);
        c.outline(AMBER, 90.0, zone, 18.0);
        let cy = y + h / 2.0;
        c.icon(NoticeIcon::Failed, AMBER, x + 26.0, cy, 0.9);
        let [dx, ..] = buttons[1].1;
        let tw = dx - (x + 48.0) - 8.0;
        let title = if state.device_name.is_empty() {
            "No se pudo enviar".to_string()
        } else {
            format!("{} no responde", state.device_name)
        };
        c.label(
            title,
            [x + 48.0, cy - 19.0, tw, 18.0],
            LabelStyle::Strong,
            1.0,
            true,
        );
        c.label(
            error.clone(),
            [x + 48.0, cy + 1.0, tw, 16.0],
            LabelStyle::Caption,
            1.0,
            true,
        );
        let (retry, rect) = buttons[0];
        c.icon_button(rect, accent, true, hover(retry), None, "Reintentar");
        let (dismiss, rect @ [dx, dy, dw, dh]) = buttons[1];
        c.button(rect, accent, false, hover(dismiss));
        c.cross(WHITE, dx + dw / 2.0, dy + dh / 2.0);
    } else {
        c.stroke_rect(WHITE, 60.0, zone, 18.0, 1.5, Some([6.0, 5.0]));
        // Lo último que pasó (envío completado, un aviso) ocupa el lugar de la indicación.
        let (icon, text) = if state.status.is_empty() {
            (
                NoticeIcon::Download,
                "Arrastra archivos sobre la isla, o".to_string(),
            )
        } else {
            (NoticeIcon::Share, state.status.clone())
        };
        c.icon(icon, [200, 200, 208], x + 24.0, y + 20.0, 0.7);
        c.label(
            text,
            [x + 40.0, y + 11.0, w - 56.0, 18.0],
            LabelStyle::Body,
            0.9,
            true,
        );
        for (hit, rect) in buttons {
            let (icon, text, primary) = match hit {
                Hit::Share(ShareAction::Files) => (NoticeIcon::File, "Elegir archivos", true),
                _ => (NoticeIcon::Clipboard, "Enviar portapapeles", false),
            };
            c.icon_button(rect, accent, primary, hover(hit), Some(icon), text);
        }
    }

    // Recibidos.
    let rect @ [x, y, w, h] = row(INBOX_Y, INBOX_H);
    let inbox = Hit::Share(ShareAction::Inbox);
    if hover(inbox) {
        c.fill(WHITE, 22.0, rect, 12.0);
    }
    c.icon(NoticeIcon::Inbox, WHITE, x + 18.0, y + h / 2.0, 0.7);
    let badge_w = if state.unread > 0 { 72.0 } else { 0.0 };
    c.label(
        "Recibidos",
        [x + 36.0, y + (h - 18.0) / 2.0, w - 60.0 - badge_w, 18.0],
        LabelStyle::Body,
        1.0,
        false,
    );
    if state.unread > 0 {
        let text = if state.unread == 1 {
            "1 nuevo".to_string()
        } else {
            format!("{} nuevos", state.unread)
        };
        let bw = 18.0 + text.chars().count() as f32 * 6.2;
        let bx = x + w - 30.0 - bw;
        c.fill(accent, 255.0, [bx, y + (h - 20.0) / 2.0, bw, 20.0], 10.0);
        c.label(
            text,
            [bx + 9.0, y + (h - 18.0) / 2.0, bw - 10.0, 18.0],
            LabelStyle::OnAccent,
            1.0,
            false,
        );
    }
    c.chevron([170, 170, 178], x + w - 14.0, y + h / 2.0, true);
}

fn draw_timer(c: &mut Canvas, view: &View, accent: [u8; 3], hovered: Option<Hit>) {
    let layout = &view.layout;
    let hover = |hit: Hit| hovered == Some(hit);
    let chip_style = |c: &mut Canvas, rect: [f32; 4], hit: Hit, text: String| {
        let [x, y, w, h] = rect;
        c.fill(WHITE, if hover(hit) { 32.0 } else { 14.0 }, rect, 12.0);
        c.outline(WHITE, 22.0, rect, 12.0);
        c.label_centered(
            text,
            [x + 4.0, y + (h - 18.0) / 2.0, w - 8.0, 18.0],
            LabelStyle::Strong,
            1.0,
        );
    };
    if let (true, Some(timer)) = (layout.timer_running, view.timer.as_ref()) {
        c.label(
            timer.clock.clone(),
            [EDGE + 4.0, CONTENT_Y + 2.0, 220.0, 40.0],
            LabelStyle::Display,
            1.0,
            false,
        );
        c.label(
            timer.caption.clone(),
            [
                EDGE + 4.0,
                CONTENT_Y + 44.0,
                width() - 2.0 * EDGE - 130.0,
                16.0,
            ],
            LabelStyle::Caption,
            1.0,
            true,
        );
        let stop = Hit::Timer(TimerAction::Stop);
        let rect = [width() - EDGE - 112.0, CONTENT_Y + 10.0, 112.0, 40.0];
        c.icon_button(rect, accent, false, hover(stop), None, "Detener");
        for (rect, minutes) in columns(row(MODES_Y, MODE_H), MINUTES.len()).zip(MINUTES) {
            chip_style(
                c,
                rect,
                Hit::Timer(TimerAction::Minutes(minutes)),
                format!("{minutes} min"),
            );
        }
        return;
    }
    c.label(
        "Cuenta regresiva",
        [EDGE + 4.0, CONTENT_Y, 200.0, 16.0],
        LabelStyle::Caption,
        1.0,
        false,
    );
    for (rect, minutes) in columns(row(CHIPS_Y, CHIP_H), MINUTES.len()).zip(MINUTES) {
        chip_style(
            c,
            rect,
            Hit::Timer(TimerAction::Minutes(minutes)),
            format!("{minutes} min"),
        );
    }
    let modes = [
        (
            TimerAction::Custom,
            format!("Otra · {} min", view.custom_minutes),
        ),
        (TimerAction::Stopwatch, "Cronómetro".to_string()),
        (TimerAction::Pomodoro, "Pomodoro".to_string()),
    ];
    for (rect, (action, text)) in columns(row(MODES_Y, MODE_H), 3).zip(modes) {
        let hit = Hit::Timer(action);
        let icon = match action {
            TimerAction::Pomodoro => Some(NoticeIcon::Timer),
            _ => None,
        };
        c.icon_button(rect, accent, false, hover(hit), icon, &text);
    }
}

/// Nivel de volumen en una línea fina junto al borde superior de la isla, mientras se cambia.
pub fn draw_volume(
    pixmap: &mut Pixmap,
    bounds: (f32, f32, f32, f32, f32),
    scale: f32,
    alpha: f32,
    level: f32,
    color: crate::settings::IslandColor,
) {
    let (left, top, width, _, _) = bounds;
    let mut canvas = Canvas {
        pixmap,
        left,
        top,
        scale,
        alpha,
        labels: Vec::new(),
    };
    let pad = 24.0;
    let w = width / scale - 2.0 * pad;
    canvas.fill(WHITE, 55.0, [pad, VOLUME_Y, w, 3.0], 1.5);
    canvas.fill(
        color.light(),
        255.0,
        [pad, VOLUME_Y, w * level.clamp(0.0, 1.0), 3.0],
        1.5,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::island::ISLAND_W;

    fn layouts() -> Vec<(Layout, f32)> {
        let base = Layout::default();
        vec![
            (
                Layout {
                    output: true,
                    ..base
                },
                island::EXPANDED_COMPACT.1,
            ),
            (
                Layout {
                    empty_music: true,
                    indicators_w: 56.0,
                    ..base
                },
                EMPTY_HEIGHT,
            ),
            (
                Layout {
                    page: Page::Share,
                    ..base
                },
                SHARE_HEIGHT,
            ),
            (
                Layout {
                    page: Page::Share,
                    sending: true,
                    ..base
                },
                SHARE_HEIGHT,
            ),
            (
                Layout {
                    page: Page::Share,
                    failed: true,
                    indicators_w: 30.0,
                    ..base
                },
                SHARE_HEIGHT,
            ),
            (
                Layout {
                    page: Page::Timer,
                    ..base
                },
                TIMER_HEIGHT,
            ),
            (
                Layout {
                    page: Page::Timer,
                    timer_running: true,
                    ..base
                },
                TIMER_HEIGHT,
            ),
        ]
    }

    #[test]
    fn botones_y_acciones_coinciden_a_distintos_dpi() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for (layout, height) in layouts() {
                let regions = regions(height, &layout);
                for (index, (hit, [x, y, w, h])) in regions.iter().enumerate() {
                    assert!(
                        *x >= EDGE - 0.01 && x + w <= ISLAND_W - EDGE + 0.01,
                        "{hit:?}"
                    );
                    assert!(*y >= 8.0 && y + h <= height - 8.0, "{hit:?}");
                    for (other, [ox, oy, ow, oh]) in &regions[index + 1..] {
                        assert!(
                            x + w <= *ox || ox + ow <= *x || y + h <= *oy || oy + oh <= *y,
                            "{hit:?} pisa {other:?}"
                        );
                    }
                }
                let bounds = (80.0, 8.0, ISLAND_W * scale, height * scale, 26.0 * scale);
                for (hit, [x, y, w, h]) in regions {
                    assert!(
                        hit_test(
                            bounds,
                            scale,
                            &layout,
                            bounds.0 + (x + w / 2.0) * scale,
                            bounds.1 + (y + h / 2.0) * scale
                        ) == Some(hit)
                    );
                }
            }
        }
    }

    #[test]
    fn en_la_musica_el_reproductor_queda_libre() {
        let layout = Layout {
            output: true,
            ..Layout::default()
        };
        let bounds = (0.0, 0.0, ISLAND_W, island::EXPANDED_COMPACT.1, 26.0);
        // Debajo de la cabecera todo es del reproductor.
        for y in [CONTENT_Y + 10.0, island::BUTTONS_Y] {
            for x in [40.0, ISLAND_W / 2.0, ISLAND_W - 40.0] {
                assert!(hit_test(bounds, 1.0, &layout, x, y).is_none());
            }
        }
        let (mx, my) = tab_center(Page::Music, Page::Timer);
        assert!(hit_test(bounds, 1.0, &layout, mx, my) == Some(Hit::Tab(Page::Timer)));
    }

    #[test]
    fn el_volumen_se_ve_arriba() {
        let mut image = Pixmap::new(1100, 400).unwrap();
        let bounds = (0.0, 0.0, ISLAND_W, SHARE_HEIGHT, 24.0);
        draw_volume(
            &mut image,
            bounds,
            1.0,
            1.0,
            0.5,
            crate::settings::IslandColor::default(),
        );
        let y = (VOLUME_Y + 1.5) as u32;
        assert_eq!(image.pixel(30, y).unwrap().alpha(), 255);
        assert_eq!(
            image.pixel((ISLAND_W - 30.0) as u32, y).unwrap().alpha(),
            55
        );
        assert_eq!(image.pixel(10, y).unwrap().alpha(), 0);
    }

    fn texts(view: &View) -> Vec<String> {
        let mut image = Pixmap::new(560, 320).unwrap();
        let height = match view.layout.page {
            Page::Share => SHARE_HEIGHT,
            Page::Timer => TIMER_HEIGHT,
            Page::Music => EMPTY_HEIGHT,
        };
        let labels = draw(
            &mut image,
            (0.0, 0.0, ISLAND_W, height, 26.0),
            1.0,
            1.0,
            None,
            view,
            crate::settings::IslandColor::default(),
        );
        for label in &labels {
            assert!(
                label.x >= 0.0 && label.x + label.w <= ISLAND_W + 0.5,
                "{}",
                label.text
            );
            assert!(
                label.y >= 0.0 && label.y + label.h <= height,
                "{}",
                label.text
            );
        }
        labels.into_iter().map(|label| label.text).collect()
    }

    #[test]
    fn compartir_muestra_destino_acciones_y_recibidos() {
        let share = ShareState {
            receiving: true,
            unread: 2,
            device_name: "Portátil".into(),
            online: true,
            ..Default::default()
        };
        let view = View {
            layout: Layout {
                page: Page::Share,
                ..Layout::default()
            },
            output: "",
            share: &share,
            timer: None,
            water: String::new(),
            custom_minutes: 20,
        };
        let texts = texts(&view);
        for text in [
            "Compartir",
            "Recibir",
            "Enviar a",
            "Portátil",
            "En línea",
            "Elegir archivos",
            "Enviar portapapeles",
            "Recibidos",
            "2 nuevos",
        ] {
            assert!(texts.iter().any(|t| t == text), "falta {text}");
        }
        // Las pestañas inactivas son solo íconos.
        assert!(!texts.iter().any(|t| t == "Música" || t == "Temporizador"));
    }

    #[test]
    fn compartir_muestra_envio_falla_y_arrastre() {
        let sending = ShareState {
            device_name: "Portátil".into(),
            sending: true,
            items: 3,
            progress: Some(0.64),
            ..Default::default()
        };
        let mut view = View {
            layout: Layout {
                page: Page::Share,
                sending: true,
                ..Layout::default()
            },
            output: "",
            share: &sending,
            timer: None,
            water: String::new(),
            custom_minutes: 20,
        };
        let shown = texts(&view);
        assert!(shown.iter().any(|t| t == "Enviando 3 archivos a Portátil"));
        assert!(shown.iter().any(|t| t == "64 %"));
        assert!(shown.iter().any(|t| t == "Cancelar"));

        let failed = ShareState {
            device_name: "Portátil".into(),
            failed: Some("Sin respuesta".into()),
            ..Default::default()
        };
        view.share = &failed;
        view.layout.sending = false;
        view.layout.failed = true;
        let shown = texts(&view);
        assert!(shown.iter().any(|t| t == "Portátil no responde"));
        assert!(shown.iter().any(|t| t == "Reintentar"));

        let dragging = ShareState {
            device_name: "Portátil".into(),
            drag: Some((3, 12 * 1024 * 1024)),
            ..Default::default()
        };
        view.share = &dragging;
        view.layout.failed = false;
        view.layout.dragging = true;
        let shown = texts(&view);
        assert!(shown.iter().any(|t| t == "Suelta para enviar a Portátil"));
        assert!(shown.iter().any(|t| t == "3 archivos · 12 MB"));
    }

    #[test]
    fn sin_musica_ofrece_atajos() {
        let share = ShareState::default();
        let view = View {
            layout: Layout {
                empty_music: true,
                ..Layout::default()
            },
            output: "",
            share: &share,
            timer: None,
            water: "750 de 2000 ml".into(),
            custom_minutes: 20,
        };
        let shown = texts(&view);
        for text in ["Nada sonando", "Temporizador", "Agua", "750 de 2000 ml"] {
            assert!(shown.iter().any(|t| t == text), "falta {text}");
        }
    }

    #[test]
    fn el_temporizador_muestra_duraciones_y_la_cuenta() {
        let share = ShareState::default();
        let mut view = View {
            layout: Layout {
                page: Page::Timer,
                ..Layout::default()
            },
            output: "",
            share: &share,
            timer: None,
            water: String::new(),
            custom_minutes: 20,
        };
        let shown = texts(&view);
        for text in ["5 min", "60 min", "Otra · 20 min", "Cronómetro", "Pomodoro"] {
            assert!(shown.iter().any(|t| t == text), "falta {text}");
        }
        view.layout.timer_running = true;
        view.timer = Some(TimerView {
            clock: "12:34".into(),
            caption: "Temporizador".into(),
        });
        let shown = texts(&view);
        assert!(shown.iter().any(|t| t == "12:34"));
        assert!(shown.iter().any(|t| t == "Detener"));
    }
}
