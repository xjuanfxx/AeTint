//! Pantalla de inicio (splash) propia. Cada splash de AE es un PNG entero: a la izquierda un panel liso con el
//! logo ("Adobe" / "After Effects"), a la derecha la ilustración fundida con el panel, y las esquinas redondeadas
//! transparentes. AeTint pone la imagen del usuario solo en la parte de la ilustración (con el mismo fundido),
//! pinta el panel y el logo con la paleta y conserva la transparencia de las esquinas.
//!
//! Se escribe en los tres PNG de AfterFXLib.dll ("AE_SPLASH", "AE_SPLASH_AT_3TO2X" y "AE_SPLASH_AT_2X") en su
//! sitio, sin cambiar el tamaño del archivo: se comprime y el hueco que sobra se rellena con un bloque PNG que
//! los lectores ignoran (si no cabe a todo color, a 256 colores). "Restaurar" lo deshace con el resto del archivo.
//!
//! Premiere (PNG sueltos), Media Encoder (recursos del .exe) y Photoshop (dentro de sus archivos de iconos) tienen el
//! mismo splash, con las mismas medidas. Ahí los huecos son pequeños (275 KB en Media Encoder: una foto salía a manchas),
//! así que la imagen va entera y sin pérdida en un sitio nuevo (ver `rebuild`).

use crate::color::{self, Rgb};
use crate::pe::Resource;
use crate::remap::Pal;
use image::{imageops::FilterType, DynamicImage, Rgba, RgbaImage};

pub const NAMES: &[&str] = &["AE_SPLASH", "AE_SPLASH_AT_3TO2X", "AE_SPLASH_AT_2X"];

/// Ancho y alto de un PNG (cabecera IHDR).
fn png_size(b: &[u8]) -> Option<(u32, u32)> {
    if b.len() < 24 || &b[..8] != b"\x89PNG\r\n\x1a\n" || &b[12..16] != b"IHDR" {
        return None;
    }
    Some((u32::from_be_bytes(b[16..20].try_into().ok()?), u32::from_be_bytes(b[20..24].try_into().ok()?)))
}

/// Recorta y escala la imagen para cubrir w × h. El recorte se centra en `focus` (0..1 en cada eje, dentro de la
/// imagen); sin punto elegido, en la zona con más interés para esa proporción (`auto_focus`).
pub fn cover(img: &DynamicImage, w: u32, h: u32, focus: Option<(f32, f32)>) -> RgbaImage {
    let (iw, ih) = (img.width() as f64, img.height() as f64);
    let s = (w as f64 / iw).max(h as f64 / ih);
    let (cw, ch) = ((w as f64 / s).round().max(1.0) as u32, (h as f64 / s).round().max(1.0) as u32);
    let (fx, fy) = focus.unwrap_or_else(|| auto_focus(img, w as f32 / h as f32));
    let place = |f: f32, full: f64, part: u32| -> u32 { ((f as f64 * full - part as f64 / 2.0).round().max(0.0) as u32).min((full as u32).saturating_sub(part)) };
    let (x, y) = (place(fx, iw, cw), place(fy, ih, ch));
    img.crop_imm(x, y, cw.min(iw as u32), ch.min(ih as u32)).resize_exact(w, h, FilterType::Lanczos3).to_rgba8()
}

/// Mapa de interés de la imagen en pequeño: bordes (cambios de luz), contraste local y color. Lo que más destaca
/// suele ser el sujeto (una cara, un personaje, un objeto) frente a cielos, fondos lisos o desenfocados.
fn interest(img: &DynamicImage) -> (Vec<f32>, u32, u32) {
    let small = img.thumbnail(192, 192).to_rgb8();
    let (w, h) = small.dimensions();
    let lum: Vec<f32> = small.pixels().map(|p| 0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32).collect();
    let mut e = vec![0f32; (w * h) as usize];
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let i = (y * w + x) as usize;
            let gx = lum[i + 1] - lum[i - 1];
            let gy = lum[i + w as usize] - lum[i - w as usize];
            let p = small.get_pixel(x, y);
            let (mx, mn) = (p[0].max(p[1]).max(p[2]) as f32, p[0].min(p[1]).min(p[2]) as f32);
            let sat = if mx > 0.0 { (mx - mn) / mx } else { 0.0 };
            e[i] = (gx * gx + gy * gy).sqrt() + 40.0 * sat;
        }
    }
    (e, w, h)
}

/// Punto donde centrar un recorte de proporción `aspect` (ancho / alto): la ventana que abarca más interés, con
/// una ligera preferencia por el centro. Devuelve (x, y) entre 0 y 1.
pub fn auto_focus(img: &DynamicImage, aspect: f32) -> (f32, f32) {
    let (e, w, h) = interest(img);
    if w < 4 || h < 4 {
        return (0.5, 0.5);
    }
    let ia = w as f32 / h as f32;
    // la ventana ocupa todo un eje y se desliza por el otro
    let horizontal = ia > aspect;
    let (len, span) = if horizontal { (w, ((h as f32 * aspect).round() as u32).clamp(1, w)) } else { (h, ((w as f32 / aspect).round() as u32).clamp(1, h)) };
    if span >= len {
        return (0.5, 0.5);
    }
    // interés por columna (o fila) y sumas acumuladas
    let mut line = vec![0f32; len as usize];
    for y in 0..h {
        for x in 0..w {
            line[(if horizontal { x } else { y }) as usize] += e[(y * w + x) as usize];
        }
    }
    let mut acc = vec![0f32; len as usize + 1];
    for i in 0..len as usize {
        acc[i + 1] = acc[i] + line[i];
    }
    let total = acc[len as usize].max(1.0);
    let (mut best, mut best_at) = (f32::MIN, (len - span) / 2);
    for at in 0..=(len - span) {
        let sum = (acc[(at + span) as usize] - acc[at as usize]) / total;
        let off = ((at as f32 + span as f32 / 2.0) / len as f32 - 0.5).abs();
        let score = sum - 0.08 * off;
        if score > best {
            (best, best_at) = (score, at);
        }
    }
    let c = (best_at as f32 + span as f32 / 2.0) / len as f32;
    if horizontal { (c, 0.5) } else { (0.5, c) }
}

fn diff(a: &Rgba<u8>, b: &Rgba<u8>) -> u32 {
    (0..3).map(|i| (a[i] as i32 - b[i] as i32).unsigned_abs()).sum()
}

/// Rectángulo de la ilustración (x0, y0, x1, y1, inclusive): lo que deja de ser el panel liso, buscando desde
/// un cuarto del ancho. En 2025+ llega a los bordes; en 2024 es un recuadro redondeado con márgenes.
/// Se salta una franja del borde de la tarjeta (1 %): en 2023 la tarjeta lleva un filo gris de 1 px que, si
/// contara, haría creer que la ilustración llega hasta las orillas.
fn art_box(orig: &RgbaImage, panel: &Rgba<u8>) -> (u32, u32, u32, u32) {
    let (w, h) = orig.dimensions();
    let band = (w / 100).max(2);
    // una columna (o fila) es ilustración si más de un tercio deja de ser el panel: el texto del logo ocupa poco
    let col = |x: u32| {
        let ys: Vec<u32> = (band..h - band).step_by(3).collect();
        ys.iter().filter(|&&y| diff(orig.get_pixel(x, y), panel) > 24).count() as f32 / ys.len() as f32
    };
    let x0 = ((w / 4)..w - band).find(|&x| col(x) > 0.34).unwrap_or((w as f32 * 0.43) as u32);
    let x1 = (x0..w - band).rev().find(|&x| col(x) > 0.34).unwrap_or(w - 1);
    let row = |y: u32| {
        let xs: Vec<u32> = (x0..=x1).step_by(3).collect();
        xs.iter().filter(|&&x| diff(orig.get_pixel(x, y), panel) > 24).count() as f32 / xs.len() as f32
    };
    let y0 = (band..h - band).find(|&y| row(y) > 0.34).unwrap_or(0);
    let y1 = (y0..h - band).rev().find(|&y| row(y) > 0.34).unwrap_or(h - 1);
    (x0, y0, x1, y1)
}

/// Cobertura (0..1) de un rectángulo redondeado en (x, y), con borde suavizado.
fn rounded(x: f32, y: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let cx = x.clamp(x0 + r, x1 - r);
    let cy = y.clamp(y0 + r, y1 - r);
    let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
    (r + 0.5 - d).clamp(0.0, 1.0)
}

/// Esquinas redondeadas en una miniatura (el renderizador por software no recorta con radio).
pub fn round_corners(img: &mut RgbaImage, r: f32) {
    let (w, h) = (img.width() as f32, img.height() as f32);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let a = rounded(x as f32 + 0.5, y as f32 + 0.5, 0.0, 0.0, w, h, r);
        p[3] = (p[3] as f32 * a).round() as u8;
    }
}

pub fn to8(c: [f32; 3]) -> [f32; 3] {
    c.map(|v| (v * 255.0).clamp(0.0, 255.0))
}

/// Cobertura (0..1) de un píxel del panel (cuánto hay de letra y cuánto de panel) y si la letra es de color.
fn coverage(c: &Rgba<u8>, panel: &Rgba<u8>) -> (f32, bool) {
    let reach = (0..3).map(|i| (panel[i] as f32).max(255.0 - panel[i] as f32)).fold(1.0f32, f32::max);
    let a = ((0..3).map(|i| (c[i] as f32 - panel[i] as f32).abs()).fold(0.0f32, f32::max) / reach).clamp(0.0, 1.0);
    // la saturación del color de la letra, no la del píxel: en el borde suavizado la letra está mezclada con el
    // panel y parece menos saturada; si se mirara el píxel, el filo de una letra de color pasaba al color del texto
    let fg: [f32; 3] = [0, 1, 2].map(|i| (panel[i] as f32 + (c[i] as f32 - panel[i] as f32) / a.max(0.08)).clamp(0.0, 255.0));
    let (mx, mn) = (fg[0].max(fg[1]).max(fg[2]), fg[0].min(fg[1]).min(fg[2]));
    (a, mx > 0.0 && (mx - mn) / mx > 0.35)
}

/// Lo que Adobe escribe en el panel (el nombre, los iconos), listo para ponerlo sobre cualquier fondo.
struct Marks {
    panel: Rgba<u8>,
    icons: Vec<Icon>,
    /// cobertura del interior de las letras de color y de las neutras: el rojo o el gris de Adobe no llegan a 1, y
    /// sin ajustarla las letras salían a medio camino entre su color y el panel
    peak: (f32, f32),
}

impl Marks {
    fn find(orig: &RgbaImage, panel: Rgba<u8>, right: u32) -> Marks {
        let icons = icons(orig, &panel, right);
        let mut peak = (0.5f32, 0.5f32);
        for y in 0..orig.height() {
            for x in 0..right.min(orig.width()) {
                let p = orig.get_pixel(x, y);
                if p[3] < 255 || icons.iter().any(|m| m.has(x, y)) {
                    continue;
                }
                let (a, coloured) = coverage(p, &panel);
                let k = if coloured { &mut peak.0 } else { &mut peak.1 };
                *k = k.max(a);
            }
        }
        Marks { panel, icons, peak }
    }

    /// Color y opacidad de lo escrito en (x, y): lo saturado ("Adobe") con el acento, lo neutro ("After Effects")
    /// con el color de texto, y los iconos con la caja del acento y el dibujo recortado en el color del panel.
    fn at(&self, o: &Rgba<u8>, x: u32, y: u32, pal: &Pal) -> ([f32; 3], f32) {
        if let Some(m) = self.icons.iter().find(|m| m.has(x, y)) {
            let (fg, bg) = (to8(pal.accent), to8(pal.panel));
            let least = o[0].min(o[1]).min(o[2]) as f32;
            if m.on_rim(x, y) {
                return (fg, 1.0 - m.drawn(least / self.panel[0].max(1) as f32));
            }
            let t = m.drawn((least - m.dark) / (m.light - m.dark).max(1.0));
            return ([0, 1, 2].map(|i| fg[i] + (bg[i] - fg[i]) * t), 1.0);
        }
        let (a, coloured) = coverage(o, &self.panel);
        if coloured {
            (to8(pal.accent), (a / self.peak.0).min(1.0))
        } else {
            (to8(pal.text), (a / self.peak.1).min(1.0))
        }
    }
}

/// Icono del panel (la caja "Ae", el de Creative Cloud): su recuadro y el canal más bajo de la caja (`dark`) y del
/// dibujo de dentro (`light`). Ese canal crece en proporción al dibujo, así que da su suavizado exacto.
struct Icon {
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
    dark: f32,
    light: f32,
    /// caja de varios colores (Creative Cloud): sus tonos claros no son dibujo, se descuentan
    mixed: bool,
}

impl Icon {
    fn drawn(&self, t: f32) -> f32 {
        (if self.mixed { (t - 0.45) / 0.5 } else { t }).clamp(0.0, 1.0)
    }

    fn has(&self, x: u32, y: u32) -> bool {
        x + 1 >= self.x0 && x <= self.x1 + 1 && y + 1 >= self.y0 && y <= self.y1 + 1
    }

    /// El filo de la caja y sus esquinas redondeadas (ahí lo claro es el panel, no el dibujo).
    fn on_rim(&self, x: u32, y: u32) -> bool {
        let m = ((self.x1 - self.x0) as f32 * 0.09).max(1.0) as u32;
        x < self.x0 + m || x + m > self.x1 || y < self.y0 + m || y + m > self.y1
    }
}

fn saturation(c: &Rgba<u8>) -> f32 {
    let (mx, mn) = (c[0].max(c[1]).max(c[2]) as f32, c[0].min(c[1]).min(c[2]) as f32);
    if mx > 0.0 { (mx - mn) / mx } else { 0.0 }
}

/// Busca los iconos: manchas saturadas que llenan casi todo su recuadro, sobre el panel claro de 2024 y anteriores.
fn icons(orig: &RgbaImage, panel: &Rgba<u8>, right: u32) -> Vec<Icon> {
    if panel[0].min(panel[1]).min(panel[2]) < 160 {
        return Vec::new();
    }
    let (w, h) = orig.dimensions();
    let right = right.min(w);
    let on = |x: u32, y: u32| {
        let p = orig.get_pixel(x, y);
        p[3] == 255 && diff(p, panel) > 60 && saturation(p) > 0.35
    };
    let mut seen = vec![false; (w * h) as usize];
    let mut out = Vec::new();
    for sy in 0..h {
        for sx in 0..right {
            if seen[(sy * w + sx) as usize] || !on(sx, sy) {
                continue;
            }
            let (mut x0, mut y0, mut x1, mut y1, mut n) = (sx, sy, sx, sy, 0u32);
            let mut stack = vec![(sx, sy)];
            seen[(sy * w + sx) as usize] = true;
            while let Some((x, y)) = stack.pop() {
                n += 1;
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
                for (nx, ny) in [(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)] {
                    if nx < right && ny < h && !seen[(ny * w + nx) as usize] && on(nx, ny) {
                        seen[(ny * w + nx) as usize] = true;
                        stack.push((nx, ny));
                    }
                }
            }
            let (bw, bh) = (x1 - x0 + 1, y1 - y0 + 1);
            let min = (w as f32 * 0.02) as u32;
            let square = bw.max(bh) as f32 / bw.min(bh) as f32 <= 1.3;
            if bw >= min && bh >= min && square && n as f32 >= 0.8 * (bw * bh) as f32 {
                let mut ic = Icon { x0, y0, x1, y1, dark: 0.0, light: 0.0, mixed: false };
                let mut v: Vec<u8> = Vec::new();
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        if !ic.on_rim(x, y) {
                            let p = orig.get_pixel(x, y);
                            v.push(p[0].min(p[1]).min(p[2]));
                        }
                    }
                }
                v.sort_unstable();
                ic.dark = v[v.len() / 3] as f32;
                ic.light = v[v.len() * 98 / 100] as f32;
                let mid = v.iter().filter(|&&k| (0.06..0.5).contains(&((k as f32 - ic.dark) / (ic.light - ic.dark).max(1.0)))).count();
                ic.mixed = mid * 5 > v.len();
                out.push(ic);
            }
        }
    }
    out
}

/// Curva suave (smootherstep): sin pendiente en los extremos, así no se ve dónde empieza ni dónde acaba el fundido.
pub fn smoother(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Ruido de ±0.5 niveles por píxel (hash entero), contra las bandas del degradado.
fn dither(x: u32, y: u32) -> f32 {
    let mut v = x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77);
    v ^= v >> 15;
    v = v.wrapping_mul(0x2C1B_3C6D);
    v ^= v >> 12;
    (v & 0xFFFF) as f32 / 65535.0 - 0.5
}

/// Columnas donde empieza y acaba el fundido: desde el hueco que queda a la derecha del logo (con un margen) hasta
/// bien dentro de la ilustración, para que la imagen se funda con el panel en un tramo largo.
fn fade_span(orig: &RgbaImage, panel: &Rgba<u8>, x0: u32) -> (u32, u32) {
    let (w, h) = orig.dimensions();
    // solo píxeles opacos: las esquinas redondeadas transparentes no cuentan
    let any = |x: u32| (0..h).step_by(2).any(|y| { let p = orig.get_pixel(x, y); p[3] == 255 && diff(p, panel) > 12 });
    // la cola del fundido original de Adobe, luego el hueco vacío, y lo que quede a la izquierda es el logo
    let mut x = x0;
    while x > 0 && any(x - 1) {
        x -= 1;
    }
    let tail = x;
    while x > 0 && !any(x - 1) {
        x -= 1;
    }
    let text_right = x;
    let wf = w as f32;
    if tail < w / 4 {
        // no se distingue el hueco (panel con textura): un fundido prudente que no llegue al logo
        return (x0.saturating_sub((wf * 0.05) as u32), (x0 + (wf * 0.12) as u32).min(w - 1));
    }
    let start = (text_right + (wf * 0.03) as u32).max(x0.saturating_sub((wf * 0.14) as u32)).min(tail.min(x0));
    let end = (x0 + (wf * 0.16) as u32).min(w - 1).max(start + 1);
    (start, end)
}

/// Cómo se coloca la imagen en la tarjeta.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Style {
    /// ocupa el lado derecho y se funde con el panel
    Fade,
    /// en un recuadro redondeado (en 2024 y anteriores, el de Adobe)
    Frame,
    /// llena toda la tarjeta, velada por la izquierda para que se lea el texto
    Full,
    /// corte en diagonal con dos franjas del acento
    Slant,
    /// corte en arco con dos anillos del acento
    Curve,
    /// la imagen entera y, sobre ella, una placa de cristal líquido con el texto
    Glass,
    /// un marco con copias que se repiten y se desvanecen hacia atrás
    Echo,
    /// tiras inclinadas a distinta altura
    Slats,
    /// se deshace en cuadros
    Pixels,
    /// aparece entre puntos de imprenta
    Halftone,
    /// un montón de fotos
    Photos,
    /// un marco de neón
    Neon,
    /// un televisor de tubo
    Crt,
    /// cortes que se corren
    Glitch,
    /// estelas de velocidad
    Speed,
    /// un borde líquido
    Wave,
    /// hojas horizontales
    Louvers,
    /// un panal que se deshace
    Hexagons,
    /// cápsulas de distinta altura
    Capsules,
    /// una ventana en arco
    Arch,
    /// un folleto doblado
    Fold,
    /// tramado de ordenador clásico
    Dither,
    /// papel rasgado
    Torn,
    /// una tira de película
    Film,
    /// cristal tallado
    Prism,
    /// media tarjeta esmerilada
    Frosted,
}

impl Style {
    pub const ALL: [(Style, &'static str); 26] = [(Style::Fade, "fade"), (Style::Frame, "frame"), (Style::Full, "full"), (Style::Slant, "slant"), (Style::Curve, "curve"), (Style::Glass, "glass"), (Style::Echo, "echo"), (Style::Slats, "slats"), (Style::Pixels, "pixels"), (Style::Halftone, "halftone"), (Style::Photos, "photos"), (Style::Neon, "neon"), (Style::Crt, "crt"), (Style::Glitch, "glitch"), (Style::Speed, "speed"), (Style::Wave, "wave"), (Style::Louvers, "louvers"), (Style::Hexagons, "hexagons"), (Style::Capsules, "capsules"), (Style::Arch, "arch"), (Style::Fold, "fold"), (Style::Dither, "dither"), (Style::Torn, "torn"), (Style::Film, "film"), (Style::Prism, "prism"), (Style::Frosted, "frosted")];

    pub fn from_id(id: &str) -> Style {
        Style::ALL.iter().find(|s| s.1 == id).map_or(Style::Fade, |s| s.0)
    }

    pub fn id(self) -> &'static str {
        Style::ALL[self.index()].1
    }

    pub fn index(self) -> usize {
        Style::ALL.iter().position(|s| s.0 == self).unwrap_or(0)
    }
}

/// Distancia con signo a un rectángulo redondeado de centro `c`, medio lado `half` y radio `r` (negativa dentro).
pub fn sd_box(p: (f32, f32), c: (f32, f32), half: (f32, f32), r: f32) -> f32 {
    let (qx, qy) = ((p.0 - c.0).abs() - half.0 + r, (p.1 - c.1).abs() - half.1 + r);
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
}

/// Color de la imagen en (x, y), en píxeles, interpolado.
pub fn sample(img: &RgbaImage, x: f32, y: f32) -> [f32; 3] {
    let (w, h) = (img.width() as i32, img.height() as i32);
    let (x, y) = (x - 0.5, y - 0.5);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let at = |dx: i32, dy: i32| img.get_pixel((x.floor() as i32 + dx).clamp(0, w - 1) as u32, (y.floor() as i32 + dy).clamp(0, h - 1) as u32);
    let (a, b, c, d) = (at(0, 0), at(1, 0), at(0, 1), at(1, 1));
    [0, 1, 2].map(|i| (a[i] as f32 * (1.0 - fx) + b[i] as f32 * fx) * (1.0 - fy) + (c[i] as f32 * (1.0 - fx) + d[i] as f32 * fx) * fy)
}

pub fn over(under: [f32; 3], fg: [f32; 3], a: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| under[i] + (fg[i] - under[i]) * a)
}

/// Número pseudoaleatorio (0..1) fijo para cada casilla.
pub fn cell(x: i32, y: i32) -> f32 {
    let mut v = (x as u32).wrapping_mul(0x27D4_EB2D) ^ (y as u32).wrapping_mul(0x1656_67B1);
    v ^= v >> 15;
    v = v.wrapping_mul(0x85EB_CA6B);
    v ^= v >> 13;
    (v & 0xFFFF) as f32 / 65535.0
}

/// Luminancia máxima detrás del texto blanco que AE escribe al arrancar (el contraste no baja de 4.5).
const BEHIND_TEXT: f32 = 0.155;

/// Atenúa un color (0..255) solo si es tan claro que taparía ese texto. Conserva el tono: baja la luz, no lo mezcla
/// con el panel. Lo oscuro queda igual, y lo claro se acerca al máximo sin cortes
/// (`most`: luminancia máxima; `knee`: cuanto mayor, más tarde empieza a bajar).
pub fn legible(c: [f32; 3], most: f32, knee: i32) -> [f32; 3] {
    let l = color::luminance(c.map(|v| (v / 255.0).clamp(0.0, 1.0)));
    let gain = (1.0 + (l / most).powi(knee)).powf(-1.0 / knee as f32);
    // la luminancia va con la luz real; el color está en sRGB
    c.map(|v| v * gain.powf(1.0 / 2.4))
}

/// Lo que asoma por donde escribe AE, atenuado si es claro.
pub fn behind(x: f32, c: [f32; 3]) -> [f32; 3] {
    over(legible(c, BEHIND_TEXT, 3), c, smoother((x - WRITES) / 0.06))
}

/// AE escribe a la izquierda, hasta aquí (en anchos de tarjeta).
pub const WRITES: f32 = 0.42;

/// Pintor de un diseño: color y cuánto tapa el panel, para un punto de la tarjeta. Las medidas van en anchos de
/// tarjeta: x de 0 a 1, y de 0 a `tall` (≈ 0.667). AE escribe a la izquierda, hasta x = 0.42.
/// `from`: donde pueden empezar los cuadros y los puntos sin tocar el logo.
pub type Painter<'a> = Box<dyn Fn(f32, f32) -> ([f32; 3], f32) + 'a>;

fn painter<'a>(style: Style, user: &'a DynamicImage, focus: Option<(f32, f32)>, pal: &'a Pal, cw: f32, tall: f32, from: f32) -> Option<Painter<'a>> {
    let flat = to8(pal.panel);
    let deep = to8(pal.base);
    let accent = to8(pal.accent);
    // el segundo color es el propio acento, hacia el panel o hacia el texto: un tono girado desentonaba con el tema
    let dim = to8(color::mix(pal.accent, pal.panel, 0.48));
    let glow = to8(color::mix(pal.accent, pal.text, 0.60));
    let white = [255.0; 3];
    let cov = move |d: f32| (0.5 - d * cw).clamp(0.0, 1.0);
    // la imagen recortada para un hueco de esas medidas
    let art = |w: f32, h: f32| cover(user, (w * cw).round().max(1.0) as u32, (h * cw).round().max(1.0) as u32, focus);
    let mid = tall / 2.0;
    Some(match style {
        Style::Glass => {
            let sharp = art(1.0, tall);
            // apenas suavizado: es vidrio transparente, no esmerilado
            let blur = image::imageops::fast_blur(&sharp, 0.0014 * cw);
            let bevel = 0.060;
            // la placa: las letras de Adobe empiezan en x = 0.043
            let (l, r, m, rad) = (0.015, 0.462, 0.015, 0.06);
            let (c, half) = (((l + r) / 2.0, mid), ((r - l) / 2.0, mid - m));
            // la misma atenuación en toda la placa: así conserva el contraste de la imagen
            let gain = {
                let mut lum: Vec<f32> = Vec::new();
                for y in (0..blur.height()).step_by(5) {
                    for x in ((l * cw) as u32..(r * cw) as u32).step_by(5) {
                        let p = blur.get_pixel(x, y);
                        lum.push(color::luminance([0, 1, 2].map(|i| p[i] as f32 / 255.0)));
                    }
                }
                lum.sort_by(f32::total_cmp);
                (0.19 / lum[lum.len() * 90 / 100].max(1e-4)).powf(1.0 / 2.4).min(1.0)
            };
            Box::new(move |x, y| {
                let d = sd_box((x, y), c, half, rad);
                let out = sample(&sharp, x * cw, y * cw);
                // sombra suave que despega la placa del fondo
                let sd = sd_box((x, y - 0.010), c, half, rad);
                let ground = out.map(|v| v * (1.0 - 0.30 * (-(sd.max(0.0) / 0.024)).exp()));
                let a = cov(d);
                if a <= 0.0 {
                    return (ground, 1.0);
                }
                let e = 0.0015;
                let (nx, ny) = (sd_box((x + e, y), c, half, rad) - d, sd_box((x, y + e), c, half, rad) - d);
                let len = (nx * nx + ny * ny).sqrt().max(1e-6);
                let (nx, ny) = (nx / len, ny / len);
                // el canto es curvo: cuanto más cerca del filo, más dobla lo que hay detrás (y cada color, distinto)
                let k = (-d / bevel).clamp(0.0, 1.0);
                // comprime la imagen hacia el filo sin llegar a voltearla: 2 · doblez / bisel < 1
                let bend = (1.0 - k).powi(2);
                let inner = smoother(k);
                let look = |spread: f32, ch: usize| {
                    let s = bend * 0.026 * spread;
                    let (px, py) = ((x - nx * s) * cw, (y - ny * s) * cw);
                    let (a, b) = (sample(&sharp, px, py)[ch], sample(&blur, px, py)[ch]);
                    a + (b - a) * (0.35 + 0.65 * inner)
                };
                let mut g = [look(0.97, 0), look(1.0, 1), look(1.04, 2)];
                let grey = 0.2126 * g[0] + 0.7152 * g[1] + 0.0722 * g[2];
                g = g.map(|v| (grey + (v - grey) * 1.25).clamp(0.0, 255.0) * gain);
                // y los brillos sueltos (un letrero, una lámpara), sin pasar de lo que deja leer el texto
                g = legible(g, 0.18, 6);
                // luz: entra por arriba a la izquierda y sale por la esquina contraria
                let lit = (nx * -0.62 + ny * -0.78).abs().powi(3);
                let edge = (-(-d).max(0.0) * cw / (cw * 0.0016).max(0.9)).exp();
                let sheen = (-(-d).max(0.0) / 0.010).exp();
                g = over(g, white, (edge * (0.34 + 0.62 * lit) + sheen * (0.04 + 0.24 * lit)).min(0.95));
                (over(ground, g, a), 1.0)
            })
        }
        Style::Echo => {
            let (c, half, rad) = ((0.735, mid), (0.232, tall * 0.425), 0.034);
            let art = art(half.0 * 2.0, half.1 * 2.0);
            Box::new(move |x, y| {
                let (mut col, mut t) = (flat, 0.0f32);
                for k in (0..5).rev() {
                    let f = k as f32;
                    let s = 1.0 - 0.115 * f;
                    let ck = (c.0 - 0.040 * f - half.0 * (1.0 - s) * 0.62, c.1);
                    let hk = (half.0 * s, half.1 * s);
                    let d = sd_box((x, y), ck, hk, rad * s);
                    // sombra de cada copia sobre la de detrás
                    let sh = 0.5 * (-(d.max(0.0) / 0.016)).exp() * if k < 4 { 1.0 } else { 0.0 };
                    col = over(col, deep, sh * t);
                    let a = cov(d);
                    if a > 0.0 {
                        let p = sample(&art, ((x - ck.0) / s + half.0) * cw, ((y - ck.1) / s + half.1) * cw);
                        let ghost = [0, 1, 2].map(|i| p[i] * 0.45 + accent[i] * 0.42);
                        let p = if k == 0 { p } else { over(ghost, flat, 0.17 * f) };
                        // filo claro
                        let p = over(p, white, if k == 0 { 0.0 } else { 0.35 * (-(-d).max(0.0) * cw / 1.1).exp() * (1.0 - 0.18 * f) });
                        col = over(col, p, a);
                        t = t.max(a);
                    } else {
                        t = t.max(0.0);
                    }
                }
                (col, t)
            })
        }
        Style::Slats => {
            let art = art(1.0, tall);
            let slope = 0.112;
            Box::new(move |x, y| {
                let (mut col, mut t) = (flat, 0.0f32);
                for (k, up) in [0.070, 0.022, 0.056, 0.012, 0.064].into_iter().enumerate() {
                    let x0 = 0.436 + 0.1185 * k as f32;
                    let (top, bottom) = (up, up + tall - 0.097);
                    // paralelogramo: la base en x0, inclinado hacia la derecha al subir
                    let left = x0 + (bottom - y) * slope;
                    let n = (1.0 + slope * slope).sqrt();
                    let d = ((left - x) / n).max((x - left - 0.106) / n).max(top - y).max(y - bottom);
                    let a = cov(d);
                    if a > 0.0 {
                        col = over(col, sample(&art, x * cw, (y - up + 0.097 - up) * cw), a);
                        t = t.max(a);
                    }
                    // línea del acento bajo cada tira
                    let d = ((left - x) / n).max((x - left - 0.106) / n).max(bottom + 0.008 - y).max(y - bottom - 0.013);
                    let a = cov(d);
                    if a > 0.0 {
                        col = over(col, if k % 2 == 0 { accent } else { dim }, a);
                    }
                }
                (col, t)
            })
        }
        Style::Pixels => {
            let art = art(1.0, tall);
            Box::new(move |x, y| {
                let c = 1.0 / 38.0;
                let (i, j) = ((x / c).floor() as i32, (y / c).floor() as i32);
                let reach = ((i as f32 * c - from) / 0.29).clamp(0.0, 1.0).powf(1.25);
                if cell(i, j) < reach || reach >= 1.0 {
                    (behind(x, sample(&art, x * cw, y * cw)), 1.0)
                } else {
                    (flat, 0.0)
                }
            })
        }
        Style::Halftone => {
            let art = art(1.0, tall);
            Box::new(move |x, y| {
                let c = 0.0155;
                let (u, v) = ((x + y) / c / std::f32::consts::SQRT_2, (x - y) / c / std::f32::consts::SQRT_2);
                let d = ((u - u.round()).powi(2) + (v - v.round()).powi(2)).sqrt();
                // el tamaño del punto sale de dónde está su centro, para que sea un círculo entero
                let cx = (u.round() + v.round()) * c * std::f32::consts::SQRT_2 / 2.0;
                let t = ((cx - from) / 0.30).clamp(0.0, 1.0);
                let a = ((t * 0.80 - d) * c * cw + 0.5).clamp(0.0, 1.0) * if t > 0.0 { 1.0 } else { 0.0 };
                // los puntos pequeños tiran al acento
                let p = behind(x, over(sample(&art, x * cw, y * cw), accent, 0.75 * (1.0 - t).powi(2)));
                (over(flat, p, a), a)
            })
        }
        Style::Photos => {
            let half = 0.224;
            let border = 0.014;
            let art = art((half - border) * 2.0, (half - border) * 2.0);
            let paper = to8(color::mix(pal.text, [1.0; 3], 0.55));
            Box::new(move |x, y| {
                let (mut col, mut t) = (flat, 0.0f32);
                for (k, (deg, dx, dy, tone)) in [(9.0f32, 0.022f32, 0.016f32, accent), (-6.5, -0.004, 0.006, dim), (2.0, 0.0, 0.0, paper)].into_iter().enumerate() {
                    let (sin, cos) = deg.to_radians().sin_cos();
                    let (px, py) = (x - 0.708 - dx, y - mid - dy);
                    let (rx, ry) = (px * cos - py * sin, px * sin + py * cos);
                    let sd = sd_box((rx, ry - 0.010), (0.0, 0.0), (half, half), 0.004);
                    let shade = 0.55 * (1.0 - smoother((sd + 0.012) / 0.042));
                    col = over(col, [6.0, 6.0, 10.0], shade);
                    t = t.max(shade);
                    let a = cov(sd_box((rx, ry), (0.0, 0.0), (half, half), 0.004));
                    if a > 0.0 {
                        let mut p = tone;
                        if k == 2 {
                            let i = half - border;
                            p = over(p, sample(&art, (rx + i) * cw, (ry + i) * cw), cov(sd_box((rx, ry), (0.0, 0.0), (i, i), 0.002)));
                        }
                        col = over(col, p, a);
                        t = t.max(a);
                    }
                }
                (col, t)
            })
        }
        Style::Neon => {
            let (c, half, rad) = ((0.712, mid - 0.006), (0.246, tall * 0.392), 0.042);
            let art = art(half.0 * 2.0, half.1 * 2.0);
            Box::new(move |x, y| {
                let d = sd_box((x, y), c, half, rad);
                let d2 = sd_box((x, y), (c.0 + 0.016, c.1 + 0.018), half, rad);
                // el panel se oscurece alrededor, para que el neón destaque sin tocar el texto
                let near = smoother((x - 0.30) / 0.22);
                let mut col = over(flat, deep, 0.75 * near);
                col = over(col, sample(&art, (x - c.0 + half.0) * cw, (y - c.1 + half.1) * cw), cov(d));
                // cada tubo: halo ancho, halo corto y el núcleo casi blanco
                for (d, tone, wide, k) in [(d2, glow, 0.0016, 0.40f32), (d, accent, 0.0036, 1.0)] {
                    let far = (d.abs() - wide).max(0.0);
                    let halo = (0.50 * (-far / 0.030).exp() + 0.75 * (-far / 0.008).exp()) * k * near;
                    let core = cov(d.abs() - wide);
                    let hot = over(tone, white, 0.72);
                    col = [0, 1, 2].map(|i| 255.0 - (255.0 - col[i]) * (1.0 - (tone[i] / 255.0 * halo).min(0.97)));
                    col = over(col, hot, core);
                }
                (col, near)
            })
        }
        _ => return crate::looks::painter(style, &crate::looks::Card { user, focus, pal, cw, tall, from }),
    })
}

/// La imagen en dos tintas con la paleta: del fondo al acento y del acento al texto, según la luz.
pub fn duotone(img: &DynamicImage, pal: &Pal) -> DynamicImage {
    let mut i = img.to_rgba8();
    let luma = |p: &Rgba<u8>| (p[0] as u32 * 54 + p[1] as u32 * 183 + p[2] as u32 * 19) as usize >> 8;
    let mut hist = [0u32; 256];
    i.pixels().for_each(|p| hist[luma(p)] += 1);
    // se estira el contraste: del 2 % más oscuro al 2 % más claro
    let total: u32 = hist.iter().sum();
    let cut = |rev: bool| {
        let mut n = 0;
        (0..256).map(|k| if rev { 255 - k } else { k }).find(|&k| { n += hist[k]; n > total / 50 }).unwrap_or(0) as f32
    };
    let (lo, hi) = (cut(false), cut(true));
    let map: Vec<[u8; 3]> = (0..256).map(|k| {
        let t = ((k as f32 - lo) / (hi - lo).max(1.0)).clamp(0.0, 1.0);
        color::to_u8(if t < 0.5 { color::mix(pal.base, pal.accent, t * 2.0) } else { color::mix(pal.accent, pal.text, t * 2.0 - 1.0) })
    }).collect();
    i.pixels_mut().for_each(|p| { let c = map[luma(p)]; (p[0], p[1], p[2]) = (c[0], c[1], c[2]); });
    DynamicImage::ImageRgba8(i)
}

/// Franjas del acento junto a un corte: `d` = distancia al corte hacia el panel, `u` = 1 % del ancho.
fn stripes(d: f32, u: f32) -> f32 {
    let band = |from: f32, to: f32| ((d - from + 0.5).clamp(0.0, 1.0) * (to - d + 0.5).clamp(0.0, 1.0)).clamp(0.0, 1.0);
    band(1.1 * u, 1.75 * u).max(band(2.7 * u, 2.95 * u) * 0.55)
}

/// El splash compuesto. Devuelve también qué píxeles tienen imagen: lo demás (panel, letras) se guarda siempre exacto.
fn compose(orig: &RgbaImage, user: &DynamicImage, pal: &Pal, style: Style, focus: Option<(f32, f32)>) -> (RgbaImage, Vec<bool>) {
    let (w, h) = orig.dimensions();
    let wf = w as f32;
    let panel = *orig.get_pixel((wf * 0.03) as u32, (h as f32 * 0.6) as u32);
    let (x0, y0, x1, y1) = art_box(orig, &panel);
    // ¿la ilustración de Adobe llega a los bordes (2025+) o es un recuadro con márgenes (2024 y anteriores)?
    let band = (w / 100).max(2);
    let edge = x1 + band + 3 >= w && y0 <= band + 3 && y1 + band + 3 >= h;
    // la tarjeta opaca (en 2025+ la rodea una sombra transparente)
    let opaque = |x: u32, y: u32| orig.get_pixel(x, y)[3] == 255;
    let top = (0..h / 2).find(|&y| opaque(w * 3 / 4, y)).unwrap_or(0);
    let bottom = (h / 2..h).rev().find(|&y| opaque(w * 3 / 4, y)).unwrap_or(h - 1);
    let left = (0..w / 2).find(|&x| opaque(x, h / 2)).unwrap_or(0);
    let right = (w / 2..w).rev().find(|&x| opaque(x, h / 2)).unwrap_or(w - 1);
    let (cw, ch) = ((right - left + 1) as f32, (bottom - top + 1) as f32);
    let at = |k: f32| left as f32 + cw * k;
    // fundido ancho y suave: empieza en el hueco entre el logo y la ilustración y entra en la imagen
    let (fs, fe) = fade_span(orig, &panel, x0);
    // a la izquierda de aquí están las letras de Adobe; a la derecha, su ilustración (se tapa)
    let written = if edge { fs } else { x0 };
    let marks = Marks::find(orig, panel, written);
    // sobre el cristal, las letras en claro: el acento se perdería contra una imagen de su mismo color
    let ink = if matches!(style, Style::Glass | Style::Frosted) { let c = color::mix(pal.text, [1.0; 3], 0.5); Pal { accent: c, text: c, ..*pal } } else { *pal };
    let flat = to8(pal.panel);
    let accent = to8(pal.accent);

    // el corte diagonal y el arco dejan libre el sitio donde AE escribe al arrancar (hasta el 42 % del ancho)
    let slant = |y: f32| at(0.565 - 0.17 * (y - top as f32) / ch);
    let (arc_x, arc_y, arc_r) = (at(1.04), top as f32 + ch / 2.0, cw * 0.605);
    let frame = if edge {
        let m = (wf * 0.02) as u32;
        (x0.max((wf * 0.42) as u32), top + m, right.saturating_sub(m), bottom.saturating_sub(m))
    } else {
        (x0, y0, x1, y1)
    };
    // dónde acaba el logo (en 2024 y anteriores es más largo)
    let logo = (at(0.03) as u32..written).rev().find(|&x| (top + (ch * 0.03) as u32..top + (ch * 0.3) as u32).any(|y| marks.at(orig.get_pixel(x, y), x, y, pal).1 > 0.4)).unwrap_or(0);
    let from = ((logo as f32 - left as f32) / cw + 0.015).clamp(0.31, WRITES);
    let paint = painter(style, user, focus, pal, cw, ch / cw, from);
    // rectángulo que ocupa la imagen
    let (ax, ay, aw, ah) = match style {
        Style::Fade => (fs, 0, w - fs, h),
        Style::Frame => (frame.0, frame.1, frame.2 - frame.0 + 1, frame.3 - frame.1 + 1),
        Style::Full => (0, 0, w, h),
        Style::Slant => {
            let x = slant(bottom as f32) as u32;
            (x, 0, w - x, h)
        }
        Style::Curve => {
            let x = (arc_x - arc_r) as u32;
            (x, 0, w - x, h)
        }
        // los demás los dibuja su pintor
        _ => (0, 0, 1, 1),
    };
    let art = cover(user, aw, ah, focus);
    // opacidad de la imagen y de las franjas del acento en cada píxel
    let place = |x: f32, y: f32| -> (f32, f32) {
        match style {
            Style::Fade => (smoother((x - fs as f32) / (fe - fs).max(1) as f32), 0.0),
            Style::Frame => (rounded(x, y, frame.0 as f32, frame.1 as f32, frame.2 as f32 + 1.0, frame.3 as f32 + 1.0, wf * 0.027), 0.0),
            Style::Full => (0.16 + 0.84 * smoother(((x - left as f32) / cw - 0.30) / 0.42), 0.0),
            Style::Slant => {
                // distancia perpendicular al corte
                let k = 0.17 * cw / ch;
                let d = (x - slant(y)) / (1.0 + k * k).sqrt();
                ((d + 0.5).clamp(0.0, 1.0), stripes(-d, cw * 0.01))
            }
            Style::Curve => {
                let d = arc_r - ((x - arc_x).powi(2) + (y - arc_y).powi(2)).sqrt();
                ((d + 0.5).clamp(0.0, 1.0), stripes(-d, cw * 0.01))
            }
            _ => (0.0, 0.0),
        }
    };
    // filo de 1 px de la tarjeta en 2024 y anteriores
    let rim = if edge { 0 } else { (w / 500).max(1) };
    let near_rim = |x: u32, y: u32| {
        (1..=rim).any(|k| {
            let out = |xx: i64, yy: i64| xx < 0 || yy < 0 || xx >= w as i64 || yy >= h as i64 || orig.get_pixel(xx as u32, yy as u32)[3] < 255;
            let (x, y, k) = (x as i64, y as i64, k as i64);
            out(x - k, y) || out(x + k, y) || out(x, y - k) || out(x, y + k)
        })
    };
    let mut out = orig.clone();
    let mut soft = vec![false; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let o = orig.get_pixel(x, y);
            let (t, line) = place(x as f32 + 0.5, y as f32 + 0.5);
            let inside = x >= ax && x < ax + aw && y >= ay && y < ay + ah;
            let t = if inside { t } else { 0.0 };
            // los píxeles transparentes (esquinas) con el color del panel: AE escala el splash sin premultiplicar, y
            // el color que tengan se cuela por el borde
            let mut col = flat;
            if o[3] > 0 && t > 0.0 {
                let p = art.get_pixel(x - ax, y - ay);
                // un poco de ruido donde mezcla, para que el degradado no haga escalones
                let n = if t < 1.0 { dither(x, y) } else { 0.0 };
                col = over(flat, [p[0] as f32, p[1] as f32, p[2] as f32], t).map(|v| v + n);
                soft[(y * w + x) as usize] = true;
            }
            let mut t = t;
            if let (Some(paint), true) = (&paint, o[3] > 0) {
                let c;
                (c, t) = paint((x as f32 + 0.5 - left as f32) / cw, (y as f32 + 0.5 - top as f32) / cw);
                if c != flat {
                    let n = dither(x, y);
                    col = c.map(|v| (v + n).clamp(0.0, 255.0));
                    soft[(y * w + x) as usize] = true;
                }
            }
            if line > 0.0 && o[3] > 0 {
                col = over(col, accent, line);
            }
            if x < written && o[3] > 0 {
                // las letras y los iconos, encima de lo que haya, con su suavizado
                let (fg, a) = marks.at(o, x, y, &ink);
                if a > 0.004 {
                    // el filo de la tarjeta se desvanece donde está la imagen
                    let a = if rim > 0 && near_rim(x, y) { a * (1.0 - t) } else { a };
                    col = over(col, fg, a);
                    soft[(y * w + x) as usize] = false;
                }
            } else if rim > 0 && o[3] > 0 && near_rim(x, y) {
                let (fg, a) = marks.at(o, x, y, &ink);
                col = over(col, fg, a * (1.0 - t));
            }
            // la sombra casi transparente de alrededor (2025+): lisa. Su color no se ve, pero con el ruido que traía
            // gastaba buena parte del sitio que necesita la imagen
            if edge && o[3] < 90 {
                col = flat;
                soft[(y * w + x) as usize] = false;
            }
            out.put_pixel(x, y, Rgba([col[0].round() as u8, col[1].round() as u8, col[2].round() as u8, o[3]]));
        }
    }
    (out, soft)
}

/// Predicción Paeth de PNG.
fn paeth(a: i32, b: i32, c: i32) -> i32 {
    let p = a + b - c;
    let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
    if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
}

/// La imagen a todo color con los píxeles `soft` redondeados: se guarda la diferencia con lo que PNG predice a
/// partir de sus vecinos, en pasos de `q`. El error por canal no pasa de q/2 y no se acumula ni hace bandas, y el
/// archivo baja mucho. Las letras y el panel (`soft` = false) quedan idénticos.
fn near_lossless(img: &RgbaImage, soft: &[bool], q: i32) -> RgbaImage {
    if q <= 1 {
        return img.clone();
    }
    let (w, h) = (img.width() as usize, img.height() as usize);
    let mut out = img.clone();
    let px: &mut [u8] = &mut out;
    for y in 0..h {
        for x in 0..w {
            if !soft[y * w + x] {
                continue;
            }
            let i = (y * w + x) * 4;
            // en lo liso (desenfoques, degradados) un paso grande haría escalones, y ahí apenas ocupa: paso fino
            let src: &[u8] = img;
            let step = |j: usize| (0..3).map(|c| (src[i + c] as i32 - src[j + c] as i32).abs()).max().unwrap_or(0);
            let busy = (if x > 0 { step(i - 4) } else { 0 }).max(if y > 0 { step(i - w * 4) } else { 0 });
            let q = if busy <= 3 { (q / 4).max(1) } else { q };
            for c in 0..3 {
                let a = if x > 0 { px[i - 4 + c] as i32 } else { 0 };
                let b = if y > 0 { px[i - w * 4 + c] as i32 } else { 0 };
                let d = if x > 0 && y > 0 { px[i - w * 4 - 4 + c] as i32 } else { 0 };
                let pred = paeth(a, b, d);
                let r = px[i + c] as i32 - pred;
                let r = (r + r.signum() * q / 2) / q * q;
                px[i + c] = (pred + r).clamp(0, 255) as u8;
            }
        }
    }
    out
}

/// El PNG con la mejor calidad que cabe en `size` bytes.
fn encode_fit(img: &RgbaImage, soft: &[bool], size: usize) -> Result<(Vec<u8>, i32), String> {
    const STEPS: [i32; 13] = [1, 2, 3, 4, 5, 6, 8, 10, 12, 16, 20, 28, 40];
    let (mut lo, mut hi) = (0, STEPS.len());
    let mut best = None;
    while lo < hi {
        let mid = (lo + hi) / 2;
        match pad(encode_rgba(&near_lossless(img, soft, STEPS[mid]))?, size) {
            Some(b) => {
                best = Some((b, STEPS[mid]));
                hi = mid;
            }
            None => lo = mid + 1,
        }
    }
    match best {
        Some(b) => Ok(b),
        None => pad(encode_indexed(img)?, size).map(|b| (b, 0)).ok_or_else(|| tr!("the image is too detailed to fit", "la imagen tiene demasiado detalle para caber")),
    }
}

fn encode_rgba(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, img.width(), img.height());
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.set_compression(png::Compression::Default);
        // siempre Paeth: es la predicción con la que redondea near_lossless
        e.set_filter(png::FilterType::Paeth);
        e.set_adaptive_filter(png::AdaptiveFilterType::NonAdaptive);
        let mut w = e.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(img.as_raw()).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// 256 colores (NeuQuant): mucho más pequeño, para cuando la imagen a todo color no cabe.
fn encode_indexed(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let nq = color_quant::NeuQuant::new(10, 256, img.as_raw());
    let pal = nq.color_map_rgba();
    let idx: Vec<u8> = img.as_raw().chunks_exact(4).map(|p| nq.index_of(p) as u8).collect();
    let rgb: Vec<u8> = pal.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2]]).collect();
    let alpha: Vec<u8> = pal.chunks_exact(4).map(|c| c[3]).collect();
    let mut out = Vec::new();
    {
        let mut e = png::Encoder::new(&mut out, img.width(), img.height());
        e.set_color(png::ColorType::Indexed);
        e.set_depth(png::BitDepth::Eight);
        e.set_palette(rgb);
        if alpha.iter().any(|&a| a != 255) {
            e.set_trns(alpha);
        }
        e.set_compression(png::Compression::Best);
        let mut w = e.write_header().map_err(|e| e.to_string())?;
        w.write_image_data(&idx).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xffff_ffffu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

/// Rellena el PNG hasta `len` bytes con un bloque auxiliar privado ("atPd") justo antes de IEND.
fn pad(png_bytes: Vec<u8>, len: usize) -> Option<Vec<u8>> {
    if png_bytes.len() == len {
        return Some(png_bytes);
    }
    if png_bytes.len() + 12 > len {
        return None;
    }
    let iend = png_bytes.len() - 12;
    let n = len - png_bytes.len() - 12;
    let mut chunk = Vec::with_capacity(n + 12);
    chunk.extend_from_slice(&(n as u32).to_be_bytes());
    chunk.extend_from_slice(b"atPd");
    chunk.extend(std::iter::repeat(0u8).take(n));
    let crc = crc32(&chunk[4..]);
    chunk.extend_from_slice(&crc.to_be_bytes());
    let mut out = png_bytes[..iend].to_vec();
    out.extend(chunk);
    out.extend_from_slice(&png_bytes[iend..]);
    Some(out)
}

/// Medidas del splash de 2025 en adelante, a 1×, 1.5× y 2×.
const SIZES: [(u32, u32); 3] = [(766, 516), (1149, 774), (1532, 1032)];

/// Dónde están los splash (posición y tamaño de cada PNG) en un archivo de Premiere, Media Encoder o Photoshop: un
/// PNG suelto, un ejecutable con recursos o un paquete de iconos.
pub fn slots(b: &[u8]) -> Vec<(usize, usize)> {
    if b.starts_with(b"MZ") {
        return exe_slots(b).iter().map(|r| (r.off, r.size)).collect();
    }
    png_slots(b)
}

fn png_slots(b: &[u8]) -> Vec<(usize, usize)> {
    let is_splash = |b: &[u8]| png_size(b).is_some_and(|s| SIZES.contains(&s));
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(n) = b[i..].windows(8).position(|w| w == b"\x89PNG\r\n\x1a\n") {
        i += n;
        if is_splash(&b[i..]) {
            if let Some(len) = png_len(&b[i..]) {
                out.push((i, len));
                i += len;
                continue;
            }
        }
        i += 8;
    }
    out
}

/// Los recursos con el splash de un ejecutable.
fn exe_slots(b: &[u8]) -> Vec<Resource> {
    let Ok(pe) = crate::pe::Pe::parse(b) else { return Vec::new() };
    // los de la versión beta van aparte, con las mismas medidas
    let beta = |r: &Resource| matches!(r.path.get(1), Some(crate::pe::ResKey::Name(n)) if n.contains("BETA"));
    let is_splash = |b: &[u8]| png_size(b).is_some_and(|s| SIZES.contains(&s));
    pe.resources(b).into_iter().filter(|r| !beta(r) && b.get(r.off..r.off + r.size).is_some_and(is_splash)).collect()
}

/// Photoshop escribe los nombres de su equipo sobre un recuadro liso (`SplashBoxFill`, el color de los paneles) que no
/// admite transparencia. La imagen se va fundiendo con ese color hacia el recuadro, y así no se le ve el borde.
pub fn blend_credits(img: &mut RgbaImage, pal: &Pal) {
    // dónde lo pone, en la imagen de 766 × 516
    const BOX: (f32, f32, f32, f32) = (40.0, 282.0, 296.0, 437.0);
    const FADE: f32 = 46.0;
    let k = img.width() as f32 / 766.0;
    let fill = to8(pal.panel);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let (px, py) = ((x as f32 + 0.5) / k, (y as f32 + 0.5) / k);
        let (dx, dy) = ((BOX.0 - px).max(px - BOX.2).max(0.0), (BOX.1 - py).max(py - BOX.3).max(0.0));
        let a = 1.0 - smoother(((dx * dx + dy * dy).sqrt() / FADE).min(1.0));
        // fuera de la tarjeta (la sombra de alrededor) no se toca
        if a > 0.0 && p[3] == 255 {
            let v = over([p[0] as f32, p[1] as f32, p[2] as f32], fill, a);
            let d = if a < 1.0 { dither(x, y) } else { 0.0 };
            for i in 0..3 {
                p[i] = (v[i] + d).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

/// El archivo `b` (original) con el splash nuevo, sin pérdida: un PNG suelto se cambia entero; en un ejecutable las
/// imágenes van en una sección nueva; en un paquete de iconos de Photoshop, al final (hay que decírselo a su índice con
/// `link_index`).
pub fn rebuild(b: &[u8], img: &DynamicImage, pal: &Pal, style: Style, focus: Option<(f32, f32)>) -> Result<Vec<u8>, String> {
    let slots = slots(b);
    let make = |&(off, size): &(usize, usize)| -> Result<Vec<u8>, String> {
        let orig = image::load_from_memory(&b[off..off + size]).map_err(|e| format!("splash: {e}"))?.to_rgba8();
        let mut pic = compose(&orig, img, pal, style, focus).0;
        // un paquete de iconos: es Photoshop
        if off > 0 && !b.starts_with(b"MZ") {
            blend_credits(&mut pic, pal);
        }
        let png = encode_rgba(&pic)?;
        let len = png.len() + 12;
        // con el bloque "atPd", que lo marca como nuestro
        pad(png, len).ok_or_else(|| "splash".to_string())
    };
    let mut made: Vec<Vec<u8>> = std::thread::scope(|sc| {
        let jobs: Vec<_> = slots.iter().map(|s| sc.spawn(|| make(s))).collect();
        jobs.into_iter().map(|j| j.join().unwrap_or_else(|_| Err("splash".into()))).collect::<Result<_, _>>()
    })?;
    if b.starts_with(b"MZ") {
        let data: Vec<_> = exe_slots(b).into_iter().zip(made).collect();
        let mut out = match crate::pe::replace_resources(b, &data) {
            Some(out) => out,
            // un ejecutable con otra forma: en el hueco de siempre
            None => {
                let mut out = b.to_vec();
                apply_at(&mut out, &slots, img, pal, style, focus)?;
                out
            }
        };
        crate::pe::fix_checksum(&mut out);
        return Ok(out);
    }
    let Some(png) = made.pop() else { return Err("splash".into()) };
    if slots[0].0 == 0 {
        return Ok(png);
    }
    let mut out = b.to_vec();
    out.extend(png);
    Ok(out)
}

/// Índice de los paquetes de iconos de Photoshop (IconResources.idx): fichas de 368 bytes con el nombre y, para cada
/// paquete (normal y alta resolución), dónde empieza su PNG y cuánto ocupa.
const ENTRY: usize = 368;
const NAME: &[u8] = b"SplashBackground\0";
/// (posición, tamaño) dentro de la ficha: PSIconsLowRes.dat y PSIconsHighRes.dat
const PACKS: [(usize, usize); 2] = [(112, 240), (144, 272)];

fn index_entry(b: &[u8]) -> Option<usize> {
    let i = b.windows(NAME.len()).position(|w| w == NAME)?;
    (b.starts_with(b"Photoshop Icon Resource Index") && i + ENTRY <= b.len()).then_some(i)
}

pub fn is_index(b: &[u8]) -> bool {
    index_entry(b).is_some()
}

/// ¿El índice ya apunta a nuestro splash? El nuestro va detrás de todos los demás iconos; el de Adobe, por el medio.
pub fn index_moved(b: &[u8]) -> bool {
    let Some(at) = index_entry(b) else { return false };
    let rec = |i: usize| crate::pe::u32le(b, i + PACKS[0].0);
    let last = (at % ENTRY..=b.len() - ENTRY).step_by(ENTRY).filter(|i| *i != at && b[*i].is_ascii_alphabetic()).map(rec)
        // la cabecera del archivo cae en el mismo paso: ahí hay letras, no posiciones
        .filter(|o| *o < 1 << 28).max();
    last.is_some_and(|l| rec(at) > l)
}

/// El índice con el splash al final de cada paquete.
pub fn link_index(b: &[u8], packs: [&[u8]; 2]) -> Option<Vec<u8>> {
    let at = index_entry(b)?;
    let mut out = b.to_vec();
    for (p, (o, n)) in packs.iter().zip(PACKS) {
        let (off, len) = *png_slots(p).last()?;
        out[at + o..at + o + 4].copy_from_slice(&(off as u32).to_le_bytes());
        out[at + n..at + n + 4].copy_from_slice(&(len as u32).to_le_bytes());
    }
    Some(out)
}

/// ¿El mismo índice, salvo dónde está el splash?
pub fn same_index(a: &[u8], b: &[u8]) -> bool {
    let Some(at) = index_entry(b).filter(|_| a.len() == b.len()) else { return false };
    let ours = |i: usize| PACKS.iter().any(|(o, n)| (at + o..at + o + 4).contains(&i) || (at + n..at + n + 4).contains(&i));
    a.iter().zip(b).enumerate().all(|(i, (x, y))| x == y || ours(i))
}

/// Lo que ocupa el PNG que empieza en `b`, hasta el final de su bloque IEND.
fn png_len(b: &[u8]) -> Option<usize> {
    let mut i = 8;
    loop {
        let n = u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize;
        let end = b.get(i + 4..i + 8)? == b"IEND";
        i = i.checked_add(n + 12).filter(|i| *i <= b.len())?;
        if end {
            return Some(i);
        }
    }
}

/// ¿Alguno de los splash de este archivo lo escribió AeTint? (llevan su bloque de relleno)
pub fn is_ours(b: &[u8]) -> bool {
    slots(b).iter().any(|(o, n)| {
        let (b, mut i) = (&b[*o..o + n], 8);
        while let Some(h) = b.get(i..i + 8) {
            if &h[4..] == b"atPd" {
                return true;
            }
            i += u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as usize + 12;
        }
        false
    })
}

/// Escribe la imagen en los tres splash de `b` (una copia de AfterFXLib.dll, con los splash originales).
/// `res`: sus recursos. `pal`: la paleta para el panel y el logo.
pub fn apply(b: &mut [u8], res: &[Resource], img: &DynamicImage, pal: &Pal, style: Style, focus: Option<(f32, f32)>) -> Result<usize, String> {
    let slots: Vec<(usize, usize)> = NAMES.iter().filter_map(|n| res.iter().find(|r| r.is("PNG", n))).map(|r| (r.off, r.size)).collect();
    apply_at(b, &slots, img, pal, style, focus)
}

/// Lo mismo, en los PNG de `slots`.
pub fn apply_at(b: &mut [u8], slots: &[(usize, usize)], img: &DynamicImage, pal: &Pal, style: Style, focus: Option<(f32, f32)>) -> Result<usize, String> {
    let src: &[u8] = b;
    // los tres tamaños a la vez
    let done: Vec<Result<Vec<u8>, String>> = std::thread::scope(|sc| {
        let jobs: Vec<_> = slots
            .iter()
            .map(|&(off, size)| {
                sc.spawn(move || {
                    let slot = &src[off..off + size];
                    png_size(slot).ok_or_else(|| tr!("{} isn't a PNG", "{} no es un PNG", "splash"))?;
                    let orig = image::load_from_memory(slot).map_err(|e| format!("splash: {e}"))?.to_rgba8();
                    let (pic, soft) = compose(&orig, img, pal, style, focus);
                    encode_fit(&pic, &soft, size).map(|x| x.0).map_err(|e| format!("splash: {e}"))
                })
            })
            .collect();
        jobs.into_iter().map(|j| j.join().unwrap_or_else(|_| Err("splash".into()))).collect()
    });
    let mut n = 0;
    for (&(off, size), bytes) in slots.iter().zip(done) {
        b[off..off + size].copy_from_slice(&bytes?);
        n += 1;
    }
    Ok(n)
}

/// El splash de Adobe a 1.5× (para la vista previa), leído de una AfterFXLib.dll.
pub fn original(lib: &[u8]) -> Option<RgbaImage> {
    let res = crate::pe::Pe::parse(lib).ok()?.resources(lib);
    let r = NAMES.iter().rev().skip(1).find_map(|n| res.iter().find(|r| r.is("PNG", n)))?;
    Some(image::load_from_memory(&lib[r.off..r.off + r.size]).ok()?.to_rgba8())
}

/// El splash más grande de un archivo de los otros programas.
pub fn original_at(b: &[u8]) -> Option<RgbaImage> {
    let (o, n) = slots(b).into_iter().max_by_key(|(o, _)| png_size(&b[*o..]))?;
    Some(image::load_from_memory(&b[o..o + n]).ok()?.to_rgba8())
}

/// Cómo quedará el splash, a `w` píxeles de ancho.
pub fn preview(orig: &RgbaImage, img: Option<&DynamicImage>, pal: &Pal, style: Style, focus: Option<(f32, f32)>, w: u32) -> RgbaImage {
    let h = (orig.height() as f32 * w as f32 / orig.width() as f32).round() as u32;
    let small = image::imageops::resize(orig, w, h.max(1), FilterType::Triangle);
    match img {
        Some(i) => compose(&small, i, pal, style, focus).0,
        None => small,
    }
}

/// Solo la tarjeta, sin la sombra transparente que la rodea en 2025+ (para las miniaturas).
pub fn card(img: &RgbaImage) -> RgbaImage {
    let (w, h) = img.dimensions();
    let on = |x: u32, y: u32| img.get_pixel(x, y)[3] > 200;
    let x0 = (0..w / 2).find(|&x| on(x, h / 2)).unwrap_or(0);
    let x1 = (w / 2..w).rev().find(|&x| on(x, h / 2)).unwrap_or(w - 1);
    let y0 = (0..h / 2).find(|&y| on(w / 2, y)).unwrap_or(0);
    let y1 = (h / 2..h).rev().find(|&y| on(w / 2, y)).unwrap_or(h - 1);
    image::imageops::crop_imm(img, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image()
}

/// Fondos dibujados con la paleta, para quien no tiene una imagen a mano.
pub const ARTS: [&str; 3] = ["aurora", "waves", "contour"];
const ART: &str = "art:";

/// La imagen elegida en la configuración: un fondo de AeTint ("art:aurora") o un archivo. None = la de Adobe.
pub fn source(spec: Option<&str>, pal: &Pal) -> Option<Result<DynamicImage, String>> {
    let spec = spec?;
    if let Some(name) = spec.strip_prefix(ART) {
        return ARTS.contains(&name).then(|| Ok(DynamicImage::ImageRgba8(generate(name, pal, 1200, 1000))));
    }
    let p = std::path::Path::new(spec);
    p.is_file().then(|| load(p))
}

/// Gira el tono de un color (en OKLab) y ajusta su claridad.
fn tint(c: Rgb, turn: f32, light: f32) -> Rgb {
    let [l, a, b] = color::to_oklab(c);
    let (sin, cos) = turn.to_radians().sin_cos();
    color::from_oklab([(l * light).clamp(0.0, 1.0), a * cos - b * sin, a * sin + b * cos]).map(|v| v.clamp(0.0, 1.0))
}

pub fn generate(name: &str, pal: &Pal, w: u32, h: u32) -> RgbaImage {
    let deep = color::mix(pal.panel, pal.base, 0.6);
    let lerp = |a: Rgb, b: Rgb, t: f32| -> Rgb { [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t) };
    let (warm, cold) = (tint(pal.accent, 48.0, 1.0), tint(pal.accent, -48.0, 0.95));
    // ondulación suave del plano, para que nada quede como un círculo perfecto
    let warp = |u: f32, v: f32| (u + 0.10 * (v * 4.1 + 0.6).sin() + 0.04 * (v * 9.3 + u * 3.0).sin(), v + 0.09 * (u * 3.7 + 1.9).sin() + 0.04 * (u * 8.1 - v * 4.0).cos());
    let shade: Box<dyn Fn(f32, f32) -> Rgb> = match name {
        // cortinas de luz
        "aurora" => Box::new(move |u, v| {
            let (p, q) = warp(u, v);
            let blob = |cx: f32, cy: f32, rx: f32, ry: f32| (-(((p - cx) / rx).powi(2) + ((q - cy) / ry).powi(2))).exp();
            let mut c = deep;
            c = lerp(c, cold, 0.75 * blob(0.18, 0.86, 0.42, 0.34));
            c = lerp(c, pal.accent, 0.92 * blob(0.62, 0.40, 0.34, 0.30));
            c = lerp(c, warm, 0.80 * blob(0.98, 0.78, 0.36, 0.32));
            c = lerp(c, tint(pal.accent, 12.0, 1.3), 0.45 * blob(0.70, 0.26, 0.16, 0.14));
            lerp(c, deep, 0.55 * blob(0.40, 0.06, 0.40, 0.16))
        }),
        // capas de olas, de atrás (claras) hacia delante (oscuras)
        "waves" => Box::new(move |u, v| {
            let mut c = lerp(lerp(deep, pal.accent, 0.30), warm, 0.25 * (1.0 - v));
            for k in 0..6 {
                let f = k as f32;
                let crest = 0.20 + 0.135 * f + (0.085 - 0.006 * f) * (u * (3.6 + 0.5 * f) + f * 1.7).sin() + 0.022 * (u * 9.0 + f * 2.3).sin();
                let d = v - crest;
                let body = lerp(lerp(pal.accent, cold, f / 6.0), deep, 0.18 + 0.15 * f);
                // más luz en la cresta, y una sombra de la capa sobre la de detrás
                let lit = lerp(body, tint(pal.accent, 10.0, 1.25), 0.38 * (-d.max(0.0) * 16.0).exp());
                c = lerp(c, deep, 0.35 * (d.min(0.0) * 22.0).exp() * if d < 0.0 { 1.0 } else { 0.0 });
                c = lerp(c, lit, (d * h as f32 + 0.5).clamp(0.0, 1.0));
            }
            c
        }),
        // curvas de nivel, como un mapa
        _ => Box::new(move |u, v| {
            let field = |u: f32, v: f32| {
                let (p, q) = warp(u, v);
                (p * 4.2 + 0.4).sin() * (q * 3.6 - 0.8).cos() + 0.55 * (p * 7.4 - q * 5.2 + 1.3).sin() + 0.25 * (q * 11.0 + p * 2.0).cos()
            };
            let f = field(u, v);
            let e = 1.0 / w as f32;
            let slope = (((field(u + e, v) - f) * w as f32).powi(2) + ((field(u, v + e) - f) * h as f32).powi(2)).sqrt().max(0.5);
            let k = f * 7.0;
            // distancia en píxeles a la curva más cercana; una de cada cuatro es más gruesa
            let d = (k - k.round()).abs() / 7.0 / slope * w as f32;
            let main = k.round() as i32 % 4 == 0;
            let line = (if main { 1.9 } else { 1.1 } + 0.5 - d).clamp(0.0, 1.0) * if main { 0.95 } else { 0.50 };
            let height = ((f + 1.6) / 3.2).clamp(0.0, 1.0);
            lerp(lerp(deep, pal.accent, 0.04 + 0.26 * height), lerp(pal.accent, warm, 1.0 - height), line)
        }),
    };
    RgbaImage::from_fn(w, h, |x, y| {
        let c = shade((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
        let n = dither(x, y);
        Rgba([0, 1, 2, 3].map(|i| if i == 3 { 255 } else { (c[i] * 255.0 + n).round().clamp(0.0, 255.0) as u8 }))
    })
}

/// Carga la imagen elegida (PNG o JPG).
pub fn load(path: &std::path::Path) -> Result<DynamicImage, String> {
    image::open(path).map_err(|e| tr!("couldn't open the image: {}", "no se pudo abrir la imagen: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pads_to_exact_size_and_stays_valid() {
        let img = RgbaImage::from_fn(64, 40, |x, y| image::Rgba([(x * 4) as u8, (y * 6) as u8, 120, 255]));
        let png_bytes = encode_rgba(&img).unwrap();
        let target = png_bytes.len() + 500;
        let out = pad(png_bytes, target).unwrap();
        assert_eq!(out.len(), target);
        let back = image::load_from_memory(&out).unwrap();
        assert_eq!((back.width(), back.height()), (64, 40));
    }

    /// `AETINT_SPLASH_LIB=…\AfterFXLib.dll AETINT_SPLASH_IMG=foto.jpg AETINT_SPLASH_OUT=carpeta cargo test splash_render -- --ignored`
    /// Guarda cada splash original, el compuesto y el que quedaría escrito (tras comprimir para que quepa).
    #[test]
    #[ignore]
    fn splash_render() {
        let lib = std::fs::read(std::env::var("AETINT_SPLASH_LIB").unwrap()).unwrap();
        let out = std::path::PathBuf::from(std::env::var("AETINT_SPLASH_OUT").unwrap());
        let res = crate::pe::Pe::parse(&lib).unwrap().resources(&lib);
        let pal = crate::remap::Palette {
            base: "#11111B".into(), panel: "#1E1E2E".into(), frame: "#313244".into(),
            raised: "#181825".into(), text: "#CDD6F4".into(), accent: "#7A80C2".into(),
        }.resolve().unwrap();
        let img = source(Some(&std::env::var("AETINT_SPLASH_IMG").unwrap()), &pal).unwrap().unwrap();
        let img = if std::env::var_os("AETINT_SPLASH_DUO").is_some() { duotone(&img, &pal) } else { img };
        // AETINT_SPLASH_FOCUS="0.7,0.5": el punto que se quiere ver, como al hacer clic en la imagen
        let focus = std::env::var("AETINT_SPLASH_FOCUS").ok().and_then(|f| f.split_once(',').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?))));
        for name in NAMES {
            let Some(r) = res.iter().find(|r| r.is("PNG", name)) else { continue };
            let slot = &lib[r.off..r.off + r.size];
            let orig = image::load_from_memory(slot).unwrap().to_rgba8();
            orig.save(out.join(format!("{name}-orig.png"))).unwrap();
            for (style, id) in Style::ALL {
                if std::env::var("AETINT_SPLASH_STYLE").is_ok_and(|v| v != id) {
                    continue;
                }
                let t = std::time::Instant::now();
                preview(&orig, Some(&img.thumbnail(1400, 1400)), &pal, style, None, 688);
                let seen = t.elapsed();
                let t = std::time::Instant::now();
                let (pic, soft) = compose(&orig, &img, &pal, style, focus);
                let (bytes, q) = encode_fit(&pic, &soft, r.size).unwrap();
                assert_eq!(bytes.len(), r.size);
                let back = image::load_from_memory(&bytes).unwrap().to_rgba8();
                // las letras y el panel, idénticos
                assert!(q == 0 || pic.pixels().zip(back.pixels()).zip(&soft).all(|((a, b), s)| *s || a == b));
                back.save(out.join(format!("{name}-{id}.png"))).unwrap();
                println!("{name} {id}: {}x{} q {q} {:?}, preview {seen:?}", orig.width(), orig.height(), t.elapsed());
            }
        }
    }

    /// El texto blanco de AE se lee en los diseños donde la imagen pasa por detrás, también con una imagen blanca.
    #[test]
    fn text_stays_readable() {
        let pal = crate::remap::Palette::default().resolve().unwrap();
        let (cw, tall) = (400.0, 0.667);
        for shade in [255u8, 200, 120, 20] {
            let img = DynamicImage::ImageRgba8(RgbaImage::from_pixel(600, 400, Rgba([shade, shade, shade, 255])));
            let glass = painter(Style::Glass, &img, None, &pal, cw, tall, 0.31).unwrap();
            for x in [0.045, 0.07, 0.2, 0.41] {
                let c = glass(x, 0.35).0.map(|v| v / 255.0);
                let k = color::contrast(c, [1.0; 3]);
                assert!(k > 4.0, "glass {shade} {x}: {k}");
            }
        }
        // letreros brillantes sueltos sobre una imagen oscura
        let signs = DynamicImage::ImageRgba8(RgbaImage::from_fn(600, 400, |x, y| if x % 90 < 14 && y % 80 < 30 { Rgba([255, 250, 230, 255]) } else { Rgba([24, 24, 34, 255]) }));
        let glass = painter(Style::Glass, &signs, None, &pal, cw, tall, 0.31).unwrap();
        for i in 0..6000 {
            let (x, y) = (0.044 + 0.375 * (i % 100) as f32 / 100.0, 0.05 + 0.56 * (i / 100) as f32 / 60.0);
            let k = color::contrast(glass(x, y).0.map(|v| v / 255.0), [1.0; 3]);
            assert!(k > 4.0, "signs {x} {y}: {k}");
        }
        // lo oscuro no se toca, y lo claro conserva su orden
        let same = legible([40.0, 42.0, 60.0], BEHIND_TEXT, 3);
        assert!((same[2] - 60.0).abs() < 0.5, "{same:?}");
        assert!(legible([255.0; 3], BEHIND_TEXT, 3)[0] > legible([200.0; 3], BEHIND_TEXT, 3)[0]);
        for (style, _) in Style::ALL {
            if style == Style::Glass {
                continue;
            }
            let img = DynamicImage::ImageRgba8(RgbaImage::from_pixel(600, 400, Rgba([255; 4])));
            let Some(paint) = painter(style, &img, None, &pal, cw, tall, 0.31) else { continue };
            for i in 0..4000 {
                let (x, y) = (0.30 + 0.12 * (i % 80) as f32 / 80.0, 0.64 * (i / 80) as f32 / 50.0);
                let k = color::contrast(paint(x, y).0.map(|v| v / 255.0), [1.0; 3]);
                assert!(k > 4.0, "{style:?} {x} {y}: {k}");
            }
        }
        // "full" enseña como mucho un cuarto de la imagen donde escribe AE
        let t = 0.16 + 0.84 * smoother((0.415 - 0.30) / 0.42);
        let c = over(to8(pal.panel), [255.0; 3], t).map(|v| v / 255.0);
        assert!(color::contrast(c, [1.0; 3]) > 4.5, "full {t}");
    }

    /// El índice de iconos de Photoshop: se nota cuándo apunta a un splash nuestro, y solo cambian esos campos.
    #[test]
    fn photoshop_index() {
        let mut idx = b"Photoshop Icon Resource Index 1.0\n".to_vec();
        for n in ["Low", "High", "XLow", "XHigh"] {
            let mut line = format!("PSIcons{n}Res.dat").into_bytes();
            line.resize(127, 0);
            line.push(b'\n');
            idx.extend(line);
        }
        for (k, name) in ["First", "SplashBackground", "Last"].iter().enumerate() {
            let mut rec = vec![0u8; ENTRY];
            rec[..name.len()].copy_from_slice(name.as_bytes());
            for (o, n) in PACKS {
                rec[o..o + 4].copy_from_slice(&(100 * k as u32 + 4).to_le_bytes());
                rec[n..n + 4].copy_from_slice(&90u32.to_le_bytes());
            }
            idx.extend(rec);
        }
        assert!(is_index(&idx) && !index_moved(&idx));
        let png = encode_rgba(&RgbaImage::new(766, 516)).unwrap();
        let mut pack = vec![0u8; 5000];
        pack.extend(&png);
        let new = link_index(&idx, [&pack, &pack]).unwrap();
        assert!(index_moved(&new) && same_index(&new, &idx) && new != idx);
        let at = index_entry(&new).unwrap();
        assert_eq!((crate::pe::u32le(&new, at + 112), crate::pe::u32le(&new, at + 272)), (5000, png.len() as u32));
    }

    #[test]
    fn credits_box_disappears_into_the_picture() {
        let pal = crate::install::Config::default().palette.resolve().unwrap();
        let mut img = RgbaImage::from_pixel(766, 516, Rgba([200, 90, 10, 255]));
        blend_credits(&mut img, &pal);
        let fill = to8(pal.panel).map(|v| v.round() as u8);
        for (x, y) in [(40, 282), (295, 282), (40, 436), (295, 436), (160, 350)] {
            assert_eq!(img.get_pixel(x, y).0[..3], fill);
        }
        assert_eq!(img.get_pixel(600, 100).0, [200, 90, 10, 255]);
    }

    #[test]
    fn cover_has_exact_size() {
        let img = DynamicImage::ImageRgba8(RgbaImage::new(300, 100));
        let c = cover(&img, 120, 90, None);
        assert_eq!((c.width(), c.height()), (120, 90));
    }
}
