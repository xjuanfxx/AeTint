//! Más diseños para el splash. Cada uno es un pintor: color y cuánto tapa el panel en un punto de la tarjeta.
//! Las medidas van en anchos de tarjeta (x de 0 a 1, y de 0 a `tall`), así que salen iguales en los tres tamaños.
//! AE escribe a la izquierda hasta WRITES: lo que pase por ahí se atenúa con `behind` para que el texto se lea.

use crate::color;
use crate::remap::Pal;
use crate::splash::{behind, cell, cover, legible, over, sample, sd_box, smoother, to8, Painter, Style, WRITES};
use image::DynamicImage;
use std::f32::consts::PI;

const WHITE: [f32; 3] = [255.0; 3];
const BLACK: [f32; 3] = [0.0; 3];

/// Ruido suave de una dimensión (0..1).
fn noise(t: f32, seed: i32) -> f32 {
    let i = t.floor();
    let (a, b) = (cell(i as i32, seed), cell(i as i32 + 1, seed));
    a + (b - a) * smoother(t - i)
}

/// Ruido con detalle fino (0..1).
fn rough(t: f32, seed: i32) -> f32 {
    noise(t, seed) * 0.53 + noise(t * 2.1, seed + 1) * 0.27 + noise(t * 4.3, seed + 2) * 0.13 + noise(t * 8.7, seed + 3) * 0.07
}

fn luma(c: [f32; 3]) -> f32 {
    (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]) / 255.0
}

fn scale(c: [f32; 3], k: f32) -> [f32; 3] {
    c.map(|v| (v * k).clamp(0.0, 255.0))
}

/// Sombra que cae a `d` del borde de algo.
fn shadow(d: f32, reach: f32, strength: f32) -> f32 {
    strength * (-(d.max(0.0) / reach)).exp()
}

/// Umbral de Bayer de 8 × 8 (0..1).
fn bayer(i: i32, j: i32) -> f32 {
    let (x, y) = (i & 7, (i ^ j) & 7);
    let v = ((y & 1) << 5) | ((x & 1) << 4) | ((y & 2) << 2) | ((x & 2) << 1) | ((y & 4) >> 1) | ((x & 4) >> 2);
    (v as f32 + 0.5) / 64.0
}

pub struct Card<'a> {
    pub user: &'a DynamicImage,
    pub focus: Option<(f32, f32)>,
    pub pal: &'a Pal,
    /// ancho en píxeles
    pub cw: f32,
    pub tall: f32,
    /// donde acaba el logo
    pub from: f32,
}

pub fn painter<'a>(style: Style, card: &Card<'a>) -> Option<Painter<'a>> {
    let Card { user, focus, pal, cw, tall, from } = *card;
    let flat = to8(pal.panel);
    let deep = to8(pal.base);
    let accent = to8(pal.accent);
    let dim = to8(color::mix(pal.accent, pal.panel, 0.48));
    let light = to8(pal.text);
    let cov = move |d: f32| (0.5 - d * cw).clamp(0.0, 1.0);
    let art = |w: f32, h: f32| cover(user, (w * cw).round().max(1.0) as u32, (h * cw).round().max(1.0) as u32, focus);
    let mid = tall / 2.0;
    Some(match style {
        // un televisor de tubo: cristal abombado, líneas de barrido y resplandor
        Style::Crt => {
            let (c, half) = ((0.812, mid), (0.350, tall * 0.462));
            let art = art(1.0, tall);
            let bloom = image::imageops::fast_blur(&art, 0.010 * cw);
            let bezel = to8(color::mix(pal.frame, pal.base, 0.35));
            Box::new(move |x, y| {
                let (u, v) = ((x - c.0) / half.0, (y - c.1) / half.1);
                let (bu, bv) = (u * (1.0 + 0.045 * v * v), v * (1.0 + 0.060 * u * u));
                let d = sd_box((bu * half.0, bv * half.1), (0.0, 0.0), half, 0.050);
                let near = smoother((x - 0.380) / 0.075);
                let hum = shadow(d - 0.016, 0.034, 0.26) * near;
                let mut col = over(flat, accent, hum);
                let mut t = hum;
                let a = cov(d - 0.017);
                if a > 0.0 {
                    // el marco, con luz por arriba
                    let b = over(bezel, light, 0.14 * (0.5 - v * 0.45).clamp(0.0, 1.0));
                    col = over(col, over(b, BLACK, 0.65 * smoother(1.0 - d / 0.009)), a);
                    t = t.max(a);
                }
                let a = cov(d);
                if a > 0.0 {
                    let k = (1.0 + 0.055 * (u * u + v * v)) / 1.11;
                    let (px, py) = ((c.0 + u * k * half.0) * cw, (c.1 + v * k * half.1) * cw);
                    let mut p = sample(&art, px, py);
                    let b = sample(&bloom, px, py);
                    let line = 0.5 + 0.5 * (y / 0.0080 * 2.0 * PI).cos();
                    // las líneas se notan menos donde la imagen brilla
                    let deepness = 0.52 - 0.22 * luma(p);
                    p = [0, 1, 2].map(|i| p[i] * (1.10 - deepness * (1.0 - line)) + b[i] * 0.22);
                    let rim = (-d / 0.050).clamp(0.0, 1.0);
                    p = scale(p, 0.48 + 0.52 * smoother(rim.sqrt()));
                    // reflejo de una ventana, arriba
                    let shine = (1.0 - ((u + 0.42).powi(2) / 0.30 + (v + 0.86).powi(2) / 0.10)).clamp(0.0, 1.0);
                    col = over(col, over(p, WHITE, 0.15 * shine), a);
                    t = 1.0;
                }
                (col, t)
            })
        }
        // cortes horizontales que se corren y se estiran
        Style::Glitch => {
            let art = art(1.0, tall);
            Box::new(move |x, y| {
                let (big, thin) = ((y / 0.0520).floor() as i32, (y / 0.0104).floor() as i32);
                let torn = cell(thin / 2, 17) < 0.36;
                let r = cell(thin, 5);
                let mut edge = 0.530 + (cell(big, 2) - 0.5) * 0.090;
                let mut push = 0.0;
                if torn {
                    edge += (r - 0.62) * 0.170;
                    push = (cell(thin, 8) - 0.5) * 0.130 * (1.0 - smoother((x - 0.56) / 0.34));
                }
                let edge = edge.max(from + 0.03);
                let tail = if torn { 0.030 + 0.085 * cell(thin, 31) } else { 0.0 };
                let split = if torn { 0.0075 * (1.0 - smoother((x - 0.62) / 0.30)) } else { 0.0 };
                let look = |x: f32| {
                    let g = sample(&art, x * cw, y * cw);
                    if split <= 0.0 { g } else { [sample(&art, (x - split) * cw, y * cw)[0], g[1], sample(&art, (x + split) * cw, y * cw)[2]] }
                };
                let a = cov(edge - x);
                if a > 0.0 {
                    // el principio de cada corte es una columna estirada
                    let at = x.max(edge + tail) + push;
                    return (over(flat, behind(x, look(at)), a), a);
                }
                // restos sueltos
                let (i, j) = ((x / 0.034).floor() as i32, (y / 0.0104).floor() as i32);
                let t = ((x - from) / (0.53 - from)).clamp(0.0, 1.0);
                if t > 0.0 && cell(i.wrapping_mul(7) + 3, j) < 0.13 * t * t {
                    return (behind(x, look(x + 0.16)), 1.0);
                }
                (flat, 0.0)
            })
        }
        // la imagen entra a toda velocidad y deja estelas
        Style::Speed => {
            let art = art(1.0, tall);
            Box::new(move |x, y| {
                let r = rough(y * 58.0, 40);
                let start = 0.350 + 0.200 * r;
                let a = smoother((x - start) / (0.10 + 0.17 * noise(y * 34.0, 60)));
                if a <= 0.0 {
                    return (flat, 0.0);
                }
                let far = 0.36 * (1.0 - smoother((x - 0.36) / 0.44)).max(0.0).powf(1.4);
                let n = ((far * cw / 5.0) as usize).clamp(1, 30);
                let mut p = BLACK;
                for k in 0..n {
                    // una muestra por tramo, movida según la fila para que no se vean copias
                    let s = sample(&art, (x + far * (k as f32 + 0.5) / n as f32) * cw, y * cw);
                    p = [0, 1, 2].map(|i| p[i] + s[i] / n as f32);
                }
                let p = if far > 0.002 { p } else { sample(&art, x * cw, y * cw) };
                let glint = far / 0.36 * (r - 0.55).max(0.0);
                (over(flat, behind(x, over(p, light, 0.55 * glint)), a), a)
            })
        }
        // un borde líquido con dos capas detrás
        Style::Wave => {
            let art = art(1.0, tall);
            Box::new(move |x, y| {
                let line = |k: f32| {
                    let f = |y: f32| 0.522 - 0.036 * k + (0.032 - 0.003 * k) * (y * 11.0 + 0.5 + 0.55 * k).sin() + 0.013 * (y * 24.0 + 2.0 - 0.8 * k).sin();
                    let slope = (f(y + 0.001) - f(y)) / 0.001;
                    (f(y) - x) / (1.0 + slope * slope).sqrt()
                };
                let (d0, d1, d2) = (line(0.0), line(1.0), line(2.0));
                let mut c = over(flat, dim, cov(d2) * 0.62);
                c = over(c, deep, shadow(d1, 0.012, 0.45) * cov(d2));
                c = over(c, accent, cov(d1));
                c = over(c, deep, shadow(d0, 0.012, 0.45) * cov(d1));
                let a = cov(d0);
                if a > 0.0 {
                    let near = (d0.min(0.0) / 0.075).exp();
                    let sway = 0.020 * (y * 46.0 + x * 18.0).sin() * near;
                    let p = sample(&art, (x + 0.030 * near + sway * 0.4) * cw, (y + sway * 0.6) * cw);
                    let rim = (d0.min(0.0) * cw / (cw * 0.0016).max(0.9)).exp();
                    c = over(c, over(p, WHITE, 0.55 * rim + 0.10 * near), a);
                }
                (c, cov(d2))
            })
        }
        // lamas horizontales montadas una sobre otra, con la punta redonda
        Style::Louvers => {
            let art = art(1.0, tall);
            let pitch = tall / 8.0;
            let half = pitch * 0.5 + 0.004;
            Box::new(move |x, y| {
                // cada lama empieza donde marca una onda suave
                let start = move |k: f32| 0.500 + 0.058 * (k * 0.92 + 0.6).sin() + 0.016 * (k * 2.3).cos();
                let lama = move |k: f32, x: f32, y: f32| sd_box((x, y), (start(k) + 0.5, (k + 0.5) * pitch), (0.5, half), half);
                let own = (y / pitch).floor();
                let (mut c, mut t) = (flat, 0.0f32);
                // de abajo arriba: la de arriba pisa a la siguiente y le da sombra
                for k in [own + 1.0, own, own - 1.0] {
                    let drop = shadow(lama(k, x, y - 0.007), 0.011, 0.55);
                    c = over(c, over(deep, BLACK, 0.4), drop);
                    let d = lama(k, x, y);
                    let a = cov(d);
                    if a > 0.0 {
                        let v = ((y - (k + 0.5) * pitch) / half).clamp(-1.0, 1.0);
                        // la imagen se corre un poco en cada una, como en un reflejo
                        let near = 1.0 - smoother((x - 0.62) / 0.36);
                        let shift = 0.016 * (k * 1.9 + 0.8).sin() * near;
                        let p = sample(&art, (x + shift) * cw, (y + 0.010 * v * near) * cw);
                        let p = scale(p, 1.0 - 0.26 * smoother((v + 0.1) / 1.1) * (0.35 + 0.65 * near));
                        let rim = (d.min(0.0) * cw / (cw * 0.0015).max(0.8)).exp() * (0.55 - 0.45 * v).max(0.0);
                        c = over(c, over(p, WHITE, 0.42 * rim + 0.07 * (-v).max(0.0) * near), a);
                        t = t.max(a);
                    }
                }
                (c, t)
            })
        }
        // un panal que se deshace
        Style::Hexagons => {
            let art = art(1.0, tall);
            Box::new(move |x, y| {
                let side = 0.0262;
                let (wide, high) = (3f32.sqrt() * side, 1.5 * side);
                // el centro más cercano, entre las dos filas posibles
                let mut best = (f32::MAX, 0.0, 0.0, 0, 0);
                for j in [(y / high).floor(), (y / high).floor() + 1.0] {
                    let shift = if (j as i32) & 1 == 0 { 0.0 } else { 0.5 };
                    let i = (x / wide - shift).round();
                    let (hx, hy) = ((i + shift) * wide, j * high);
                    let q = (x - hx).powi(2) + (y - hy).powi(2);
                    if q < best.0 {
                        best = (q, hx, hy, i as i32, j as i32);
                    }
                }
                let (_, hx, hy, i, j) = best;
                let reach = ((hx - from) / 0.33).clamp(0.0, 1.0);
                let p = sample(&art, x * cw, y * cw);
                if reach >= 1.0 {
                    return (p, 1.0);
                }
                let grow = ((reach * 1.55 - cell(i, j) * 0.62 - 0.10) / 0.62).clamp(0.0, 1.0);
                if grow <= 0.0 {
                    return (flat, 0.0);
                }
                let (q, r) = ((x - hx).abs(), (y - hy).abs());
                let d = q.max(q * 0.5 + r * 0.866) - wide / 2.0 * (0.30 + 0.70 * smoother(grow)) + 0.0014 * (1.0 - reach * 0.5);
                let a = cov(d);
                let rim = (d.min(0.0) * cw / (cw * 0.0014).max(0.8)).exp() * (1.0 - reach);
                (over(flat, behind(x, over(p, WHITE, 0.30 * rim)), a), a)
            })
        }
        // cápsulas de distinta altura
        Style::Capsules => {
            let art = art(1.0, tall);
            let bars: [&[(f32, f32)]; 7] = [&[(0.30, 0.72)], &[(0.11, 0.49), (0.525, 0.90)], &[(-0.3, 0.62), (0.655, 1.3)], &[(-0.3, 0.27), (0.305, 1.3)], &[(-0.3, 0.71), (0.745, 1.3)], &[(-0.3, 0.41), (0.445, 1.3)], &[(-0.3, 0.80), (0.835, 1.3)]];
            Box::new(move |x, y| {
                let half = 0.0375;
                let (mut c, mut t) = (flat, 0.0f32);
                for (k, bar) in bars.iter().enumerate() {
                    let cx = 0.4750 + 0.0850 * k as f32;
                    if (x - cx).abs() > 0.09 {
                        continue;
                    }
                    for (y0, y1) in bar.iter() {
                        let (y0, y1) = (y0 * tall, y1 * tall);
                        let at = |dy: f32| sd_box((x, y - dy), (cx, (y0 + y1) / 2.0), (half, (y1 - y0) / 2.0), half);
                        let sh = shadow(at(0.008), 0.010, 0.42) * (1.0 - t);
                        c = over(c, deep, sh);
                        let d = at(0.0);
                        let a = cov(d);
                        if a > 0.0 {
                            let rim = (d.min(0.0) * cw / (cw * 0.0013).max(0.8)).exp() * (1.0 - (y - y0) / (y1 - y0)).clamp(0.0, 1.0);
                            c = over(c, over(sample(&art, x * cw, y * cw), WHITE, 0.32 * rim), a);
                            t = t.max(a);
                        }
                    }
                }
                (c, t)
            })
        }
        // una ventana en arco con doble filete
        Style::Arch => {
            let (cx, half, top, bottom) = (0.716, 0.250, 0.046, tall + 0.060);
            let art = art(half * 2.0, bottom - top);
            Box::new(move |x, y| {
                let cy = top + half;
                let sd = |x: f32, y: f32| if y < cy { ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() - half } else { ((x - cx).abs() - half).max(y - bottom) };
                let d = sd(x, y);
                let mut c = over(flat, deep, shadow(sd(x, y - 0.006) - 0.004, 0.016, 0.45));
                for (gap, w, k) in [(0.0125, 0.0011, 1.0), (0.0225, 0.0006, 0.55)] {
                    c = over(c, accent, cov((d - gap).abs() - w) * k);
                }
                let a = cov(d);
                if a > 0.0 {
                    // el grosor del muro: sombra por dentro, arriba y a la izquierda
                    let inner = shadow(-sd(x - 0.010, y - 0.012), 0.010, 0.50);
                    c = over(c, over(sample(&art, (x - cx + half) * cw, (y - top) * cw), BLACK, inner), a);
                }
                (c, a)
            })
        }
        // un folleto doblado en cuatro
        Style::Fold => {
            let (x0, x1, n) = (0.440, 1.070, 4.0);
            let art = art(x1 - x0, tall);
            Box::new(move |x, y| {
                let k = ((x - x0) / (x1 - x0) * n).clamp(0.0, n - 0.001);
                let f = k.fract();
                let even = k as i32 % 2 == 0;
                // de cerca (1) a lejos (0): los dobleces van alternando
                let z = if even { 1.0 - f } else { f };
                let m = 0.058 - 0.066 * z;
                let d = (m - y).max(y - (tall - m)).max(x0 - x).max(x - x1);
                let mut c = over(flat, deep, shadow((m + 0.016 - y).max(y - (tall - m) - 0.012).max(x0 - x).max(x - x1), 0.018, 0.60));
                let a = cov(d);
                if a > 0.0 {
                    let v = (y - m) / (tall - 2.0 * m);
                    let p = sample(&art, (x - x0) * cw, v * tall * cw);
                    let p = if even { scale(p, 0.52 + 0.36 * z) } else { over(p, WHITE, 0.03 + 0.10 * z) };
                    // la arista de cada doblez coge luz
                    let fold = f.min(1.0 - f) * (x1 - x0) / n * cw;
                    let mark = if x - x0 > 0.01 && x1 - x > 0.01 { (-fold / (cw * 0.0012).max(0.8)).exp() } else { 0.0 };
                    c = over(c, over(p, WHITE, 0.22 * mark), a);
                }
                (c, a)
            })
        }
        // tramado de ordenador clásico, con los colores del tema
        Style::Dither => {
            let art = art(1.0, tall);
            let dot = (cw / 185.0).round().max(1.0);
            let (gw, gh) = ((cw / dot).ceil() as u32 + 1, (tall * cw / dot).ceil() as u32 + 1);
            let small = image::imageops::resize(&art, gw, gh, image::imageops::FilterType::Triangle);
            let inks = [flat, dim, accent, light];
            Box::new(move |x, y| {
                let (i, j) = ((x * cw / dot).floor() as i32, (y * cw / dot).floor() as i32);
                let gx = (i as f32 + 0.5) * dot / cw;
                let t = ((gx - from) / (0.60 - from)).clamp(0.0, 1.0);
                if t <= 0.0 {
                    return (flat, 0.0);
                }
                // de tramado a imagen, también punto a punto
                if bayer(j + 3, i + 5) < (gx - 0.575) / 0.19 {
                    return (sample(&art, x * cw, y * cw), 1.0);
                }
                let p = small.get_pixel((i.max(0) as u32).min(gw - 1), (j.max(0) as u32).min(gh - 1));
                let l = luma([p[0] as f32, p[1] as f32, p[2] as f32]).powf(0.75) * smoother(t * 0.85 + 0.12) * 3.0;
                let k = (l.floor() + if l.fract() > bayer(i, j) { 1.0 } else { 0.0 }).min(3.0) as usize;
                if k == 0 { (flat, 0.0) } else { (behind(x, inks[k]), 1.0) }
            })
        }
        // papel rasgado
        Style::Torn => {
            let art = art(1.0, tall);
            let paper = to8(color::mix(pal.text, [1.0; 3], 0.60));
            Box::new(move |x, y| {
                let edge = |y: f32| 0.535 - 0.055 * (y / tall) + (rough(y * 8.0, 11) - 0.5) * 0.060 + (rough(y * 70.0, 21) - 0.5) * 0.011;
                let width = |y: f32| 0.008 + 0.026 * noise(y * 11.0, 51).powi(2) + 0.007 * rough(y * 95.0, 61);
                let e = edge(y);
                let d = e - width(y) - x;
                let mut c = over(flat, BLACK, shadow(edge(y - 0.008) - width(y - 0.008) - x, 0.016, 0.50));
                let a = cov(d);
                if a > 0.0 {
                    // fibras: algo de grano y más sombra junto a la imagen
                    let grain = cell((x * 750.0) as i32, (y * 750.0) as i32) * 0.07 + 0.10 * noise(y * 210.0 + x * 90.0, 71);
                    c = over(c, over(paper, flat, grain + 0.22 * smoother(1.0 - (e - x) / 0.012)), a);
                }
                let b = cov(e - x);
                if b > 0.0 {
                    let lip = shadow(x - e, 0.004, 0.35);
                    c = over(c, over(sample(&art, x * cw, y * cw), BLACK, lip), b);
                }
                (c, a)
            })
        }
        // una tira de película
        Style::Film => {
            let (pitch, fw, fh) = (0.384, 0.212, 0.181);
            let art = art(fw * 2.0, fh * 2.0);
            let film = to8(color::mix(pal.base, [0.0; 3], 0.55));
            let (sin, cos) = (-6.5f32).to_radians().sin_cos();
            Box::new(move |x, y| {
                let (px, py) = (x - 0.742, y - mid);
                let (rx, ry) = (px * cos - py * sin, px * sin + py * cos);
                let d = rx.abs() - 0.272;
                let sh = shadow(d, 0.020, 0.50);
                let mut c = over(flat, BLACK, sh);
                let a = cov(d);
                if a > 0.0 {
                    let mut p = over(film, light, 0.05 + 0.10 * (d.min(0.0) * cw / 1.2).exp());
                    // perforaciones: se ve el panel, con el canto iluminado
                    let hp = pitch / 7.0;
                    let hy = ry - ((ry / hp - 0.5).round() + 0.5) * hp;
                    let h = sd_box((rx.abs(), hy), (0.2420, 0.0), (0.0130, 0.0160), 0.0045);
                    p = over(p, light, 0.30 * cov(h - 0.0012));
                    p = over(p, over(flat, BLACK, 0.25), cov(h));
                    let k = (ry / pitch).round();
                    let fy = ry - k * pitch;
                    let f = sd_box((rx, fy), (0.0, 0.0), (fw, fh), 0.008);
                    if f < 0.01 {
                        let mut s = sample(&art, (rx + fw) * cw, (fy + fh) * cw);
                        if k != 0.0 {
                            s = over(scale(s, 0.62), film, 0.25);
                        }
                        p = over(p, s, cov(f));
                    }
                    // brillo del celuloide, en diagonal
                    let sheen = (1.0 - ((rx + ry * 0.55 + 0.07) / 0.055).abs()).clamp(0.0, 1.0);
                    c = over(c, over(p, WHITE, 0.07 * smoother(sheen)), a);
                }
                (c, a.max(sh))
            })
        }
        // media gema enorme que sale por la derecha: cada cara desvía la imagen a su manera
        Style::Prism => {
            const N: usize = 12;
            let art = art(1.0, tall);
            let (cx, cy, big, belt, table) = (1.010, mid, 0.575, 0.450, 0.340);
            let step = 2.0 * PI / N as f32;
            let at = |r: f32, k: f32| ((k * step).cos() * r + cx, (k * step).sin() * r + cy);
            type P = (f32, f32);
            let mut faces: Vec<([P; 3], f32)> = Vec::new();
            for k in 0..N {
                let k = k as f32;
                // corona de fuera y corona de dentro
                faces.push(([at(big, k), at(big, k + 1.0), at(belt, k + 0.5)], k + 0.5));
                faces.push(([at(belt, k - 0.5), at(big, k), at(belt, k + 0.5)], k));
                faces.push(([at(belt, k - 0.5), at(belt, k + 0.5), at(table, k)], k));
                faces.push(([at(table, k), at(belt, k + 0.5), at(table, k + 1.0)], k + 0.5));
            }
            // las de la derecha no se ven
            faces.retain(|(t, _)| t.iter().any(|p| p.0 < 1.0));
            // distancia (positiva dentro) al lado más cercano
            fn inside(t: &[P; 3], x: f32, y: f32) -> f32 {
                let mut m = f32::MAX;
                for i in 0..3 {
                    let (a, b) = (t[i], t[(i + 1) % 3]);
                    let (ex, ey) = (b.0 - a.0, b.1 - a.1);
                    m = m.min((ex * (y - a.1) - ey * (x - a.0)) / (ex * ex + ey * ey).sqrt());
                }
                m
            }
            let ring = move |x: f32, y: f32, r: f32| {
                let ap = r * (PI / N as f32).cos();
                (0..N).map(|k| { let g = (k as f32 + 0.5) * step; (x - cx) * g.cos() + (y - cy) * g.sin() - ap }).fold(f32::MIN, f32::max)
            };
            Box::new(move |x, y| {
                let d = ring(x, y, big);
                let c = over(flat, deep, shadow(ring(x + 0.004, y - 0.008, big), 0.024, 0.65));
                let a = cov(d);
                if a <= 0.0 {
                    return (c, 0.0);
                }
                let line = |d: f32| (-d.abs() * cw / (cw * 0.0014).max(0.8)).exp();
                let inner = ring(x, y, table);
                let mut p = sample(&art, x * cw, y * cw);
                if inner > 0.0 {
                    let mut hit = (f32::MIN, 0usize);
                    for (n, (t, _)) in faces.iter().enumerate() {
                        let m = inside(t, x, y);
                        if m > hit.0 {
                            hit = (m, n);
                        }
                    }
                    let (m, n) = hit;
                    let dir = faces[n].1 * step;
                    let r = cell(n as i32, 91);
                    // refleja hacia dentro, con los colores algo separados
                    let pull = 0.10 + 0.17 * r;
                    let look = |s: f32, ch: usize| {
                        let (qx, qy) = (x - dir.cos() * pull * s + (y - cy) * 0.40 * (r - 0.5), y - dir.sin() * pull * s - (x - cx) * 0.40 * (r - 0.5));
                        sample(&art, qx.clamp(0.0, 1.0) * cw, qy.clamp(0.0, tall) * cw)[ch]
                    };
                    p = [look(0.980, 0), look(1.0, 1), look(1.020, 2)];
                    // la luz entra por arriba a la izquierda
                    let lit = -(dir.cos() * 0.55 + dir.sin() * 0.83);
                    p = scale(p, 0.78 + 0.24 * lit + 0.30 * (r - 0.5));
                    p = over(p, WHITE, (0.02 + 0.10 * lit.max(0.0).powi(2) + 0.10 * r * r).min(0.2));
                    p = over(p, WHITE, 0.40 * line(m));
                }
                p = over(p, WHITE, 0.50 * line(inner));
                p = over(p, WHITE, 0.60 * line(d));
                (over(c, p, a), a)
            })
        }
        // la mitad del texto, tras un cristal esmerilado de lado a lado
        Style::Frosted => {
            let sharp = art(1.0, tall);
            let blur = image::imageops::fast_blur(&sharp, 0.026 * cw);
            let edge = 0.462;
            Box::new(move |x, y| {
                let a = cov(x - edge);
                let mut c = sample(&sharp, x * cw, y * cw);
                c = over(c, BLACK, shadow(x - edge, 0.014, 0.34));
                if a > 0.0 {
                    let mut g = sample(&blur, x * cw, y * cw);
                    let grey = luma(g) * 255.0;
                    g = g.map(|v| (grey + (v - grey) * 1.30).clamp(0.0, 255.0));
                    g = legible(over(g, flat, 0.30), 0.150, 4);
                    let grain = (cell((x * cw * 0.5) as i32, (y * cw * 0.5) as i32) - 0.5) * 5.0;
                    g = g.map(|v| (v + grain).clamp(0.0, 255.0));
                    let rim = ((x - edge).min(0.0) * cw / (cw * 0.0013).max(0.8)).exp();
                    g = over(g, WHITE, 0.42 * rim * (1.0 - 0.6 * y / tall));
                    c = over(c, g, a);
                }
                (c, 1.0)
            })
        }
        _ => return None,
    })
}

const _: () = assert!(WRITES < 0.45);
