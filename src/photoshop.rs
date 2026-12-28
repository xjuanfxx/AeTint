//! Photoshop: además del framework que comparte con After Effects (dvaui.dll y la pantalla de inicio), sus colores están en
//!
//! · `Required/UIColors.txt`: unos 280 colores con nombre (paneles, herramientas, campos), cada uno en los cuatro
//!   brillos de Photoshop, del más claro al más oscuro. Es texto y Photoshop.exe no se toca.
//! · `AdobeOwl.dll`: el marco, las pestañas y la barra de título. Cada color es un grupo de cuatro registros
//!   {peso, r, g, b, a, marca}, del más oscuro al más claro. Unos están como datos en .rdata; otros los rellena el
//!   código al cargarse, un canal cada vez (`movss xmm0,[constante]` / `movss [registro],xmm0`), y ahí lo que se
//!   cambia es a qué constante apunta cada canal. Ninguna instrucción cambia de sitio ni de tamaño.
//! · `Required/UXP/host-theme.css`: los colores que toman los paneles UXP.

use crate::color::{self, Rgb};
use crate::pe::{self, Pe};
use crate::remap::{shift_accent, GreyMap, Pal, ToneRef};

/// Azul de Adobe en Photoshop ("TargetDefault").
const ACCENT: Rgb = [20.0 / 255.0, 115.0 / 255.0, 230.0 / 255.0];

/// Grises de referencia de cada brillo, del más claro al más oscuro (como en UIColors.txt): fondo, paneles
/// ("PaletteFill"), campos ("WidgetFill" en los oscuros), marcos ("ScrollingListSelected"), texto y títulos.
const TONES: [[f32; 6]; 4] = [
    [209.0, 240.0, 232.0, 209.0, 75.0, 0.0],
    [156.0, 184.0, 176.0, 156.0, 66.0, 0.0],
    [62.0, 83.0, 71.0, 107.0, 214.0, 255.0],
    [38.0, 50.0, 45.0, 74.0, 214.0, 255.0],
];

/// La paleta puesta en los cuatro brillos (0 = el más claro). Los dos claros llevan la paleta clara.
pub struct Levels {
    maps: [(GreyMap, Rgb); 4],
    /// color del lienzo (el espacio alrededor de la imagen) en cada brillo
    canvas: [Rgb; 4],
    /// texto y fondo de la pantalla de carga (la de "Acerca de" es otra imagen, blanca), si lleva un splash con los colores del tema
    splash: Option<(Rgb, Rgb)>,
}

impl Levels {
    pub fn new(pal: &Pal, light: &Pal, neutral_canvas: bool, splash: bool) -> Self {
        let of = |i: usize| if i < 2 { light } else { pal };
        let maps = std::array::from_fn(|i| {
            let [base, panel, raised, frame, label, heading] = TONES[i].map(|g| g / 255.0);
            (GreyMap::new(&ToneRef { base, panel, raised, label, heading: Some(heading), frame: Some(frame), accent: ACCENT }, of(i)), of(i).accent)
        });
        let canvas = std::array::from_fn(|i| if neutral_canvas { neutral(of(i).base) } else { of(i).base });
        Levels { maps, canvas, splash: splash.then_some((pal.text, pal.panel)) }
    }

    /// El color nuevo de uno de Adobe, o None si no se cambia (los que tienen significado propio).
    fn color(&self, level: usize, c: Rgb) -> Option<Rgb> {
        let (map, accent) = &self.maps[level];
        if color::is_grey(c) {
            return Some(map.map((c[0] + c[1] + c[2]) / 3.0));
        }
        let (k, o) = (color::to_oklch(c), color::to_oklch(ACCENT));
        let d = (k[2] - o[2]).abs() % 360.0;
        (k[1] > 0.02 && d.min(360.0 - d) < 40.0).then(|| shift_accent(c, ACCENT, *accent))
    }
}

/// Gris puro con la misma claridad que un color.
pub fn neutral(c: Rgb) -> Rgb {
    let l = color::to_oklab(c)[0];
    let g = color::from_oklab([l, 0.0, 0.0]);
    [(g[0] + g[1] + g[2]) / 3.0; 3]
}

// ── UIColors.txt

/// Colores que no son de la interfaz: etiquetas, muestras, clips, iconos de estado, la pantalla de carga…
fn keep_name(n: &str) -> bool {
    const P: &[&str] = &["SlotColor", "MenuColor", "AnimationTimeline", "IconRed", "IconGreen", "IconYellow", "IconOrange", "Splash", "BetaSplash", "AboutBox", "BetaAboutBox", "ToolTipDefault", "ColorPicker", "FBColorPicker", "Histogram", "HUD"];
    const N: &[&str] = &["Cyan", "Magenta", "Yellow", "Green", "Blue", "Red", "White", "Black", "Alert"];
    N.contains(&n) || P.iter().any(|p| n.starts_with(p))
}

/// Un color con nombre: dónde está cada uno de sus grupos `[ r, g, b, a ]` y sus valores.
struct Entry<'a> {
    name: &'a str,
    at: Vec<(usize, usize, [f32; 4])>,
}

fn entries(s: &str) -> Vec<Entry<'_>> {
    let b = s.as_bytes();
    let mut out: Vec<Entry> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b':' {
            let end = s[..i].trim_end().len();
            let start = s[..end].rfind(|c: char| !c.is_ascii_alphanumeric() && c != '_').map_or(0, |p| p + 1);
            out.push(Entry { name: &s[start..end], at: Vec::new() });
        } else if b[i] == b'[' {
            if let Some(n) = b[i + 1..].iter().position(|c| matches!(c, b'[' | b']')).filter(|n| b[i + 1 + n] == b']') {
                let v: Vec<f32> = s[i + 1..i + 1 + n].split(',').filter_map(|x| x.trim().parse().ok()).collect();
                if let (Ok(v), Some(e)) = (<[f32; 4]>::try_from(v), out.last_mut()) {
                    e.at.push((i, i + n + 2, v));
                }
                i += n + 1;
            }
        }
        i += 1;
    }
    out.retain(|e| e.at.len() == 4);
    out
}

pub fn is_ui_colors(b: &[u8]) -> bool {
    std::str::from_utf8(b).is_ok_and(|s| entries(s).iter().filter(|e| ["PaletteFill", "CanvasColor", "WidgetText"].contains(&e.name)).count() == 3)
}

pub fn ui_colors(orig: &[u8], lv: &Levels) -> Result<Vec<u8>, String> {
    let bad = || tr!("{} isn't in a format AeTint knows", "{} no tiene un formato que AeTint conozca", "UIColors.txt");
    let s = std::str::from_utf8(orig).map_err(|_| bad())?;
    if !is_ui_colors(orig) {
        return Err(bad());
    }
    let mut out = String::with_capacity(s.len() + 1024);
    let mut done = 0;
    for e in entries(s) {
        // el mismo valor en los cuatro brillos: no depende de la interfaz
        let splash = lv.splash.and_then(|(text, fill)| match e.name {
            "SplashBoxText" => Some(text),
            "SplashBoxFill" => Some(fill),
            _ => None,
        });
        if splash.is_none() && (keep_name(e.name) || e.at.iter().all(|x| x.2 == e.at[0].2) && color::is_grey([e.at[0].2[0] / 255.0, e.at[0].2[1] / 255.0, e.at[0].2[2] / 255.0])) {
            continue;
        }
        for (level, (from, to, v)) in e.at.iter().enumerate() {
            let c = [v[0] / 255.0, v[1] / 255.0, v[2] / 255.0];
            let new = if splash.is_some() {
                splash
            } else if e.name == "CanvasColor" {
                Some(lv.canvas[level])
            } else if v[3] < 1.0 && color::is_grey(c) {
                None // veladura
            } else {
                lv.color(level, c)
            };
            let Some(new) = new else { continue };
            // el recuadro detrás del texto de carga, transparente: con los diseños a imagen completa la taparía
            let alpha = if splash.is_some() && e.name == "SplashBoxFill" { 0.0 } else { v[3] };
            let [r, g, b] = color::to_u8(new);
            out.push_str(&s[done..*from]);
            out.push_str(&format!("[ {r}, {g}, {b}, {:?} ]", alpha));
            done = *to;
        }
    }
    out.push_str(&s[done..]);
    Ok(out.into_bytes())
}

/// ¿El mismo UIColors.txt con otros colores?
pub fn same_ui_colors(a: &[u8], b: &[u8]) -> bool {
    let strip = |x: &[u8]| {
        let s = std::str::from_utf8(x).ok()?;
        let mut out = String::new();
        let mut done = 0;
        for (from, to, _) in entries(s).iter().flat_map(|e| &e.at) {
            out.push_str(&s[done..*from]);
            done = *to;
        }
        out.push_str(&s[done..]);
        Some(out)
    };
    a == b || strip(a).is_some_and(|x| Some(x) == strip(b))
}

// ── host-theme.css

pub fn host_css(orig: &[u8], lv: &Levels) -> Option<Vec<u8>> {
    let s = std::str::from_utf8(orig).ok()?;
    const KEY: &str = "prefers-color-scheme:";
    let mut out = String::with_capacity(s.len());
    let mut level = None;
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        if let Some(r) = rest.strip_prefix(KEY) {
            let name: String = r.trim_start().chars().take_while(char::is_ascii_alphabetic).collect();
            level = ["lightest", "light", "dark", "darkest"].iter().position(|n| *n == name);
            out.push_str(KEY);
            rest = r;
            continue;
        }
        if let (b'#', Some(l), Some(hex)) = (c as u8, level, rest.get(..7)) {
            let whole = !rest[7..].starts_with(|x: char| x.is_ascii_hexdigit());
            if let Some(new) = color::parse_hex(hex).filter(|_| whole).and_then(|x| lv.color(l, x)) {
                out.push_str(&color::to_hex(new));
                rest = &rest[7..];
                continue;
            }
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    Some(out.into_bytes())
}

// ── AdobeOwl.dll

const LOAD: [u8; 4] = [0xf3, 0x0f, 0x10, 0x05]; // movss xmm0, [rip+d]
const STORE: [u8; 4] = [0xf3, 0x0f, 0x11, 0x05]; // movss [rip+d], xmm0
/// Peso de cada brillo dentro de un color, del más oscuro al más claro.
const WEIGHTS: [f32; 4] = [0.0, 0.5, 0.51, 1.0];

/// Un color que rellena el código: posición de la carga del rojo (verde a +16, azul a +32), brillo y color.
struct Site {
    at: usize,
    level: usize,
    c: Rgb,
}

pub struct Owl {
    text: (usize, usize, u32),
    rdata: (usize, usize, u32),
    sites: Vec<Site>,
    /// registros en .rdata: posición del rojo, brillo y color
    records: Vec<Site>,
}

fn f32_at(b: &[u8], o: usize) -> Option<f32> {
    Some(f32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

fn level_of(w: f32) -> Option<usize> {
    // en Levels el 0 es el más claro
    WEIGHTS.iter().position(|x| (x - w).abs() < 0.002).map(|i| 3 - i)
}

fn is_color(c: Rgb) -> bool {
    c.iter().all(|v| (0.0..=1.0).contains(v))
}

impl Owl {
    pub fn open(b: &[u8]) -> Result<Owl, String> {
        let p = Pe::parse(b)?;
        let sec = |n: &str| p.sec(n).map(|s| (s.raw as usize, ((s.raw + s.raw_size) as usize).min(b.len()), s.rva)).ok_or_else(|| format!("AdobeOwl.dll: {n}?"));
        let (text, rdata) = (sec(".text")?, sec(".rdata")?);
        let rip = |at: usize, len: usize| -> Option<i64> {
            let d = i32::from_le_bytes(b.get(at + len - 4..at + len)?.try_into().ok()?);
            Some((at - text.0 + len) as i64 + text.2 as i64 + d as i64)
        };
        // una carga y su escritura: (valor, destino)
        let pair = |at: usize| -> Option<(f32, i64)> {
            if at < text.0 || at + 16 > text.1 || b[at..at + 4] != LOAD || b[at + 8..at + 12] != STORE {
                return None;
            }
            let src = rip(at, 8)? - rdata.2 as i64;
            if src < 0 || src as usize + 4 > rdata.1 - rdata.0 {
                return None;
            }
            Some((f32_at(b, rdata.0 + src as usize)?, rip(at + 8, 8)?))
        };
        let mut sites = Vec::new();
        let mut i = text.0;
        while let Some(n) = b[i..text.1].windows(4).position(|w| w == LOAD) {
            i += n;
            let (Some(r), Some(g), Some(bl)) = (pair(i), pair(i + 16), pair(i + 32)) else {
                i += 4;
                continue;
            };
            // el peso va justo antes: otra carga, o un cero (xorps xmm0,xmm0)
            let weight = match i.checked_sub(16).and_then(pair) {
                Some((w, d)) if d == r.1 - 4 => Some(w),
                _ => (i >= text.0 + 11 && b[i - 11..i - 8] == [0x0f, 0x57, 0xc0] && b[i - 8..i - 4] == STORE && rip(i - 8, 8) == Some(r.1 - 4)).then_some(0.0),
            };
            let opaque = pair(i + 48).is_none_or(|(a, d)| d != r.1 + 12 || a == 1.0);
            let c = [r.0, g.0, bl.0];
            match weight.and_then(level_of) {
                Some(level) if g.1 == r.1 + 4 && bl.1 == r.1 + 8 && opaque && is_color(c) => {
                    sites.push(Site { at: i, level, c });
                    i += 48;
                }
                _ => i += 4,
            }
        }
        // registros de 24 bytes: r, g, b, a, marca, peso del siguiente
        let mut records = Vec::new();
        let mut a = rdata.0 + 4;
        while a + 92 <= rdata.1 {
            let f = |o: usize| f32_at(b, a + o).unwrap_or(-1.0);
            let ok = f32_at(b, a - 4) == Some(0.0) && (1..4).all(|k| (f(k * 24 - 4) - WEIGHTS[k]).abs() < 0.002) && (0..4).all(|k| f(k * 24 + 12) == 1.0 && is_color([f(k * 24), f(k * 24 + 4), f(k * 24 + 8)]));
            if ok {
                for k in 0..4 {
                    records.push(Site { at: a + k * 24, level: 3 - k, c: [f(k * 24), f(k * 24 + 4), f(k * 24 + 8)] });
                }
                a += 92;
            } else {
                a += 4;
            }
        }
        if sites.len() < 100 {
            return Err(tr!("{} isn't a version AeTint knows", "{} no es una versión que AeTint conozca", "AdobeOwl.dll"));
        }
        Ok(Owl { text, rdata, sites, records })
    }

    /// Los colores de Adobe son casi todos grises puros; con un tema dejan de serlo.
    pub fn looks_original(&self) -> bool {
        self.sites.iter().filter(|s| color::is_grey(s.c)).count() * 10 >= self.sites.len() * 7
    }

    pub fn apply(&self, orig: &[u8], lv: &Levels) -> Vec<u8> {
        let mut b = orig.to_vec();
        for r in &self.records {
            if let Some(n) = lv.color(r.level, r.c) {
                for (k, v) in n.into_iter().enumerate() {
                    b[r.at + k * 4..r.at + k * 4 + 4].copy_from_slice(&v.clamp(0.0, 1.0).to_le_bytes());
                }
            }
        }
        // constantes a las que se puede apuntar: todos los números entre 0 y 1 que ya hay en .rdata (el cero exacto
        // o a partir de una milésima: lo de en medio son trozos de direcciones, que Windows cambia al cargar)
        let mut pool: Vec<(f32, usize)> = (self.rdata.0..self.rdata.1 - 3).step_by(4).filter_map(|o| f32_at(&b, o).filter(|v| (0.001..=1.0).contains(v)).map(|v| (v, o))).collect();
        pool.sort_by(|x, y| x.0.total_cmp(&y.0));
        if pool.is_empty() {
            return b;
        }
        let nearest = |v: f32| {
            let i = pool.partition_point(|p| p.0 < v).min(pool.len() - 1);
            let j = i.saturating_sub(1);
            if (pool[j].0 - v).abs() < (pool[i].0 - v).abs() { pool[j] } else { pool[i] }
        };
        for s in &self.sites {
            let Some(n) = lv.color(s.level, s.c) else { continue };
            for (k, v) in n.into_iter().enumerate() {
                let at = s.at + k * 16;
                let to = (nearest(v.clamp(0.0, 1.0)).1 - self.rdata.0) as i64 + self.rdata.2 as i64;
                let next = (at - self.text.0 + 8) as i64 + self.text.2 as i64;
                b[at + 4..at + 8].copy_from_slice(&((to - next) as i32).to_le_bytes());
            }
        }
        pe::fix_checksum(&mut b);
        b
    }
}

/// ¿El mismo build de AdobeOwl.dll? El mismo código, sin contar a qué constante apunta cada carga.
pub fn same_owl(a: &[u8], b: &[u8]) -> bool {
    let sec = |x: &[u8]| Pe::parse(x).ok()?.sec(".text").map(|s| (s.raw as usize, (s.raw + s.raw_size) as usize));
    let (Some(sa), Some(sb)) = (sec(a), sec(b)) else { return false };
    if a.len() != b.len() || sa != sb || sa.1 > a.len() {
        return false;
    }
    (sa.0..sa.1).all(|i| a[i] == b[i] || (4..8).any(|k| i >= sa.0 + k && a[i - k..i - k + 4] == LOAD && b[i - k..i - k + 4] == LOAD))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remap::Palette;

    const TXT: &str = "{\r\nName: \"Photoshop Color Values\",\r\nVersion: 13.0,\r\nColors:\r\n{\r\n\
        PaletteFill:\r\n[\r\n[ 240, 240, 240, 1.0 ],\r\n[ 184, 184, 184, 1.0 ],\r\n[ 83, 83, 83, 1.0 ],\r\n[ 50, 50, 50, 1.0 ]\r\n],\r\n\
        CanvasColor:[[147,147,147,1.0],[108,108,108,1.0],[40,40,40,1.0],[25,25,25,1.0]],\r\n\
        SlotColorGray:[[172,172,172,1.0],[151,151,151,1.0],[106,106,106,1.0],[83,83,83,1.0]],\r\n\
        SplashBoxText:[[0,0,0,1.0],[0,0,0,1.0],[0,0,0,1.0],[0,0,0,1.0]],\r\n\
        SplashBoxFill:[[255,255,255,1.0],[255,255,255,1.0],[255,255,255,1.0],[255,255,255,1.0]],\r\n\
        WidgetStroke:[[0,0,0,0.3],[0,0,0,0.3],[255,255,255,0.3],[255,255,255,0.3]],\r\n\
        TargetDefault:[[20,115,230,1.0],[20,115,230,1.0],[20,115,230,1.0],[20,115,230,1.0]],\r\n\
        WidgetText:[[41,41,41,1.0],[15,15,15,1.0],[240,240,240,1.0],[225,225,225,1.0]]\r\n}\r\n}\r\n";

    fn levels(neutral: bool) -> Levels {
        Levels::new(&Palette::default().resolve().unwrap(), &Palette::light_default().resolve().unwrap(), neutral, false)
    }

    fn colors(b: &[u8], name: &str) -> [[f32; 4]; 4] {
        let s = std::str::from_utf8(b).unwrap();
        let e = entries(s).into_iter().find(|e| e.name == name).unwrap();
        std::array::from_fn(|i| e.at[i].2)
    }

    #[test]
    fn ui_colors_follow_the_palette() {
        let out = ui_colors(TXT.as_bytes(), &levels(false)).unwrap();
        // claros con la paleta clara, oscuros con la oscura
        assert_eq!(colors(&out, "PaletteFill"), [[239.0, 241.0, 245.0, 1.0], [239.0, 241.0, 245.0, 1.0], [30.0, 30.0, 46.0, 1.0], [30.0, 30.0, 46.0, 1.0]]);
        // el lienzo, el tono más oscuro de la paleta
        assert_eq!(colors(&out, "CanvasColor")[3], [17.0, 17.0, 27.0, 1.0]);
        // etiquetas y veladuras, como las de Adobe
        assert_eq!(colors(&out, "SlotColorGray"), colors(TXT.as_bytes(), "SlotColorGray"));
        assert_eq!(colors(&out, "WidgetStroke"), colors(TXT.as_bytes(), "WidgetStroke"));
        assert_eq!(colors(&out, "TargetDefault")[3], [122.0, 128.0, 194.0, 1.0]);
        // mismo archivo con otros colores; una actualización de Adobe no lo es
        assert!(same_ui_colors(&out, TXT.as_bytes()));
        assert!(!same_ui_colors(&out, TXT.replace("13.0", "14.0").as_bytes()));
        assert!(!same_ui_colors(&out, TXT.replace("WidgetStroke", "WidgetLine").as_bytes()));
        assert!(ui_colors(b"hello", &levels(false)).is_err());
    }

    #[test]
    fn loading_text_follows_the_theme_only_with_a_splash() {
        assert_eq!(colors(&ui_colors(TXT.as_bytes(), &levels(false)).unwrap(), "SplashBoxText")[0], [0.0, 0.0, 0.0, 1.0]);
        let pal = Palette::default().resolve().unwrap();
        let out = ui_colors(TXT.as_bytes(), &Levels::new(&pal, &pal, false, true)).unwrap();
        assert_eq!(colors(&out, "SplashBoxText")[0], [205.0, 214.0, 244.0, 1.0]);
        assert_eq!(colors(&out, "SplashBoxFill")[0], [30.0, 30.0, 46.0, 0.0]);
    }

    #[test]
    fn neutral_canvas_is_grey_and_as_dark_as_the_theme() {
        let out = ui_colors(TXT.as_bytes(), &levels(true)).unwrap();
        let [r, g, b, _] = colors(&out, "CanvasColor")[3];
        assert!(r == g && g == b && (15.0..22.0).contains(&r), "{r} {g} {b}");
        // lo demás no cambia
        assert_eq!(colors(&out, "PaletteFill")[3], [30.0, 30.0, 46.0, 1.0]);
    }

    #[test]
    fn host_css_uses_each_brightness() {
        let css = ":root{--x:#535353}@media(prefers-color-scheme: lightest){--bg: #F0F0F0;}@media(prefers-color-scheme: darkest){--bg: #323232; --é: #1473E6;}";
        let out = String::from_utf8(host_css(css.as_bytes(), &levels(false)).unwrap()).unwrap();
        assert_eq!(out, ":root{--x:#535353}@media(prefers-color-scheme: lightest){--bg: #EFF1F5;}@media(prefers-color-scheme: darkest){--bg: #1E1E2E; --é: #7A80C2;}");
    }

    /// Con el Photoshop instalado (solo se lee): `cargo test --release owl_real -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn owl_real() {
        let dir = std::path::Path::new(r"C:\Program Files\Adobe\Adobe Photoshop 2026");
        let b = std::fs::read(dir.join("AdobeOwl.dll")).unwrap();
        let o = Owl::open(&b).unwrap();
        assert!(o.looks_original());
        let lv = levels(false);
        let new = o.apply(&b, &lv);
        let n = Owl::open(&new).unwrap();
        println!("sites {} records {}", o.sites.len(), o.records.len());
        assert!(!n.looks_original() && same_owl(&b, &new) && n.sites.len() == o.sites.len());
        // cada color quedó donde tocaba
        let mut worst = 0f32;
        for (x, y) in o.sites.iter().zip(&n.sites).chain(o.records.iter().zip(&n.records)) {
            assert_eq!((x.at, x.level), (y.at, y.level));
            let want = lv.color(x.level, x.c).unwrap_or(x.c);
            for k in 0..3 {
                worst = worst.max((want[k].clamp(0.0, 1.0) - y.c[k]).abs() * 255.0);
            }
        }
        println!("worst error {worst:.2}/255");
        assert!(worst < 3.0);
        let mut other = b.clone();
        other[o.text.0 + 4096] ^= 0x55;
        assert!(!same_owl(&b, &other));
    }
}
