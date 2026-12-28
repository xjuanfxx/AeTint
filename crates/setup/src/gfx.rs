//! Dibujo del instalador: Direct2D y DirectWrite con las fuentes de AeTint (el mismo planteamiento que AeConsole).

use windows::core::{w, Interface, HSTRING, PCWSTR};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows_numerics::Vector2;

pub type Rect = D2D_RECT_F;
pub type Canvas = ID2D1RenderTarget;
pub type Font = IDWriteTextFormat;

const FONTS: &[&[u8]] = &[
    include_bytes!("../../../ui/fonts/Inter-Medium.ttf"),
    include_bytes!("../../../ui/fonts/ArchivoExpanded-ExtraBold.ttf"),
    include_bytes!("../../../ui/fonts/JetBrainsMono-Medium.ttf"),
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rgb(pub f32, pub f32, pub f32);

impl Rgb {
    pub fn hex(s: &str) -> Option<Rgb> {
        let s = s.trim_start_matches('#');
        let n = u32::from_str_radix(s, 16).ok().filter(|_| s.len() == 6)?;
        let c = |k: u32| ((n >> k) & 255) as f32 / 255.0;
        Some(Rgb(c(16), c(8), c(0)))
    }
    /// `k` = 0 deja este color y 1 da el otro.
    pub fn mix(self, o: Rgb, k: f32) -> Rgb {
        Rgb(self.0 + (o.0 - self.0) * k, self.1 + (o.1 - self.1) * k, self.2 + (o.2 - self.2) * k)
    }
    pub fn luma(self) -> f32 {
        0.2126 * self.0 + 0.7152 * self.1 + 0.0722 * self.2
    }
    pub fn colorref(self) -> u32 {
        let b = |v: f32| (v * 255.0).round() as u32;
        b(self.0) | b(self.1) << 8 | b(self.2) << 16
    }
}

pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { left: x, top: y, right: x + w, bottom: y + h }
}
pub fn v2(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
pub fn col(c: Rgb, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.0, g: c.1, b: c.2, a }
}

pub struct Gfx {
    pub d2d: ID2D1Factory,
    dw: IDWriteFactory,
    fonts: Option<IDWriteFontCollection>,
    // las fuentes se leen de la memoria del programa: su cargador tiene que seguir vivo
    _loader: Option<IDWriteInMemoryFontFileLoader>,
}

fn load_fonts(dw: &IDWriteFactory) -> windows::core::Result<(IDWriteFontCollection, IDWriteInMemoryFontFileLoader)> {
    unsafe {
        let f: IDWriteFactory6 = dw.cast()?;
        let loader = f.CreateInMemoryFontFileLoader()?;
        f.RegisterFontFileLoader(&loader)?;
        let set: IDWriteFontSetBuilder1 = f.CreateFontSetBuilder()?.cast()?;
        for bytes in FONTS {
            let file = loader.CreateInMemoryFontFileReference(&f, bytes.as_ptr() as *const _, bytes.len() as u32, None)?;
            set.AddFontFile(&file)?;
        }
        let set = set.CreateFontSet()?;
        let all = f.CreateFontCollectionFromFontSet(&set, DWRITE_FONT_FAMILY_MODEL_TYPOGRAPHIC)?;
        Ok((all.cast()?, loader))
    }
}

impl Gfx {
    pub fn new() -> windows::core::Result<Gfx> {
        unsafe {
            let d2d = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            // en un Windows 10 muy antiguo: Segoe UI
            let (fonts, _loader) = load_fonts(&dw).map(|(c, l)| (Some(c), Some(l))).unwrap_or_default();
            Ok(Gfx { d2d, dw, fonts, _loader })
        }
    }

    /// `wrap`: varias líneas, desde arriba. Si no, una línea centrada en su altura.
    pub fn font(&self, family: &str, weight: i32, size: f32, wrap: bool) -> windows::core::Result<Font> {
        let name = if self.fonts.is_some() { family } else { "Segoe UI" };
        unsafe {
            let f = self.dw.CreateTextFormat(&HSTRING::from(name), self.fonts.as_ref(), DWRITE_FONT_WEIGHT(weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-us"))?;
            f.SetWordWrapping(if wrap { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP })?;
            f.SetParagraphAlignment(if wrap { DWRITE_PARAGRAPH_ALIGNMENT_NEAR } else { DWRITE_PARAGRAPH_ALIGNMENT_CENTER })?;
            Ok(f)
        }
    }

    pub fn width(&self, s: &str, f: &Font) -> f32 {
        let ws: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let mut m = DWRITE_TEXT_METRICS::default();
            if let Ok(l) = self.dw.CreateTextLayout(&ws, f, 4000.0, 100.0) {
                let _ = l.GetMetrics(&mut m);
            }
            m.width
        }
    }

    /// Una figura cerrada, dibujada por `f`.
    pub fn shape(&self, start: Vector2, f: impl FnOnce(&ID2D1GeometrySink)) -> windows::core::Result<ID2D1Geometry> {
        unsafe {
            let g = self.d2d.CreatePathGeometry()?;
            let s = g.Open()?;
            s.BeginFigure(start, D2D1_FIGURE_BEGIN_FILLED);
            f(&s);
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
            s.Close()?;
            g.cast()
        }
    }
}

/// Un pincel que cambia de color en cada llamada.
pub struct Painter<'a> {
    pub rt: &'a Canvas,
    br: ID2D1SolidColorBrush,
}

impl<'a> Painter<'a> {
    pub fn new(rt: &'a Canvas) -> windows::core::Result<Painter<'a>> {
        let br = unsafe { rt.CreateSolidColorBrush(&col(Rgb(1.0, 1.0, 1.0), 1.0), None)? };
        Ok(Painter { rt, br })
    }
    pub fn brush(&self, c: Rgb, a: f32) -> &ID2D1SolidColorBrush {
        unsafe { self.br.SetColor(&col(c, a)) };
        &self.br
    }
    pub fn fill(&self, r: Rect, rad: f32, c: Rgb, a: f32) {
        unsafe { self.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: rad, radiusY: rad }, self.brush(c, a)) }
    }
    pub fn stroke(&self, r: Rect, rad: f32, c: Rgb, a: f32, w: f32) {
        let h = w / 2.0;
        let r = Rect { left: r.left + h, top: r.top + h, right: r.right - h, bottom: r.bottom - h };
        unsafe { self.rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: rad, radiusY: rad }, self.brush(c, a), w, None) }
    }
    pub fn line(&self, x0: f32, y0: f32, x1: f32, y1: f32, c: Rgb, a: f32, w: f32) {
        unsafe { self.rt.DrawLine(v2(x0, y0), v2(x1, y1), self.brush(c, a), w, None) }
    }
    pub fn circle(&self, x: f32, y: f32, r: f32, c: Rgb, a: f32) {
        unsafe { self.rt.FillEllipse(&D2D1_ELLIPSE { point: v2(x, y), radiusX: r, radiusY: r }, self.brush(c, a)) }
    }
    pub fn text(&self, s: &str, f: &Font, r: Rect, c: Rgb, a: f32, center: bool) {
        let ws: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let _ = f.SetTextAlignment(if center { DWRITE_TEXT_ALIGNMENT_CENTER } else { DWRITE_TEXT_ALIGNMENT_LEADING });
            self.rt.DrawText(&ws, f, &r, self.brush(c, a), D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
        }
    }
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn pw(s: &[u16]) -> PCWSTR {
    PCWSTR(s.as_ptr())
}
