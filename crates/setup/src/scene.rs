//! La escena del instalador. Todo está en el gris de Adobe, con un After Effects en miniatura; al instalar, la
//! gota del logo cae sobre él y la tinta cubre la ventana: la mancha es la barra de progreso. Al desinstalar, la
//! tinta se retira y todo queda neutro. Después llega otra ola que dice cómo fue: verde si se actualizó, roja si falló.
//!
//! Al actualizarse desde AeTint (`--update`) la ventana es pequeña y no pregunta nada; si algo falla, crece a la
//! completa para contarlo.

use crate::gfx::*;
use crate::work::{self, t, Opts, VERSION};
use std::mem::ManuallyDrop;
use std::sync::{Arc, Mutex};
use windows::core::Result;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows_numerics::Matrix3x2;

pub const FULL: (f32, f32) = (640.0, 510.0);
pub const SMALL: (f32, f32) = (420.0, 128.0);
const PAD: f32 = 36.0;
const RED: Rgb = Rgb(0.953, 0.545, 0.659);
/// lo que tarda la gota en caer
const FALL: f32 = 0.62;
/// lo que se queda el aviso de «actualizado» antes de abrir AeTint
const LINGER: f32 = 1.7;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Install,
    Update,
    Uninstall,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    Home,
    Working,
    Done,
    Failed,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Main,
    Option(usize),
    GitHub,
    Minimize,
    Close,
}

/// Las tintas: la de AeTint, la de «salió bien» y la de «falló».
#[derive(Clone, Copy, PartialEq, Debug)]
enum Tone {
    Own,
    Good,
    Bad,
}

/// Una capa de tinta sobre la ventana.
#[derive(Clone, Copy)]
struct Wave {
    tone: Tone,
    /// cuánto cubre: 0 nada, 1 todo
    cover: f32,
    goal: f32,
}

#[derive(Clone, Copy)]
struct Ink {
    base: Rgb,
    gap: Rgb,
    panel: Rgb,
    frame: Rgb,
    text: Rgb,
    muted: Rgb,
    accent: Rgb,
}

impl Ink {
    fn of(c: [&str; 5]) -> Option<Ink> {
        let [base, panel, frame, text, accent] = c.map(Rgb::hex);
        let (base, text) = (base?, text?);
        Some(Ink { base, gap: base, panel: panel?, frame: frame?, text, muted: text.mix(base, 0.36), accent: accent? })
    }
    fn adobe() -> Ink {
        Ink { gap: Rgb(0.063, 0.063, 0.063), ..Ink::of(["161616", "232323", "3a3a3a", "d2d2d2", "6e6e6e"]).unwrap() }
    }
    fn of_tone(t: Tone) -> Ink {
        Ink::of(match t {
            Tone::Own => ["11111b", "1e1e2e", "313244", "cdd6f4", "7a80c2"],
            Tone::Good => ["0e1712", "17241c", "2a4034", "d5eedd", "7ccf96"],
            Tone::Bad => ["1a0d0c", "291615", "4d2826", "f8dedb", "e5534b"],
        })
        .unwrap()
    }
}

/// Lo que cuenta el hilo que trabaja.
#[derive(Default)]
struct Progress {
    done: f32,
    status: String,
    result: Option<std::result::Result<String, String>>,
}

struct Fonts {
    word: Font,
    head: Font,
    button: Font,
    body: Font,
    wrap: Font,
    small: Font,
    mono: Font,
}

pub struct Scene {
    g: Gfx,
    f: Fonts,
    drop: ID2D1Geometry,
    es: bool,
    pub mode: Mode,
    pub phase: Phase,
    pub small: bool,
    grey: Ink,
    /// de abajo arriba; la primera es la de AeTint, que hace de barra de progreso
    waves: Vec<Wave>,
    /// color del logo y de los botones, que cambia poco a poco
    accent: Rgb,
    /// las dos casillas: accesos directos, o restaurar y borrar los ajustes
    options: [bool; 2],
    updating: bool,
    from: Option<String>,
    status: String,
    progress: Arc<Mutex<Progress>>,
    pub motion: bool,
    clock: f32,
    /// cuándo se soltó la gota
    fell: Option<f32>,
    finished: f32,
    hot: Option<Act>,
    pub focus: Option<Act>,
    swell: f32,
    back: Vec<((Tone, bool, u32), ID2D1Bitmap)>,
}

impl Scene {
    pub fn new(mode: Mode) -> Result<Scene> {
        let g = Gfx::new()?;
        let f = Fonts {
            word: g.font("Archivo Expanded", 800, 58.0, false)?,
            head: g.font("Archivo Expanded", 800, 19.0, false)?,
            button: g.font("Archivo Expanded", 800, 13.0, false)?,
            body: g.font("Inter", 500, 13.0, false)?,
            wrap: g.font("Inter", 500, 13.0, true)?,
            small: g.font("Inter", 500, 12.0, false)?,
            mono: g.font("JetBrains Mono", 500, 11.5, false)?,
        };
        let drop = g.shape(v2(16.0, 4.5), |s| unsafe {
            let curve = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| D2D1_BEZIER_SEGMENT { point1: v2(a.0, a.1), point2: v2(b.0, b.1), point3: v2(c.0, c.1) };
            s.AddBezier(&curve((16.0, 4.5), (8.5, 12.6), (8.5, 18.3)));
            s.AddArc(&D2D1_ARC_SEGMENT { point: v2(23.5, 18.3), size: D2D_SIZE_F { width: 7.5, height: 7.5 }, rotationAngle: 0.0, sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE, arcSize: D2D1_ARC_SIZE_SMALL });
            s.AddBezier(&curve((23.5, 12.6), (16.0, 4.5), (16.0, 4.5)));
        })?;
        let updating = mode != Mode::Uninstall && work::install_dir().join("AeTint.exe").is_file();
        let options = match mode {
            Mode::Uninstall => [true, false],
            // se conservan los accesos directos que ya había
            _ if updating => [work::start_menu_lnk().is_file(), work::desktop_lnk().is_file()],
            _ => [true, false],
        };
        let start = if mode == Mode::Uninstall { 1.0 } else { 0.0 };
        Ok(Scene {
            g,
            f,
            drop,
            es: work::spanish(),
            mode,
            phase: Phase::Home,
            small: mode == Mode::Update,
            grey: Ink::adobe(),
            waves: vec![Wave { tone: Tone::Own, cover: start, goal: start }],
            accent: Ink::of_tone(Tone::Own).accent,
            options,
            updating,
            from: if updating { work::installed_version() } else { None },
            status: String::new(),
            progress: Default::default(),
            motion: true,
            clock: 0.0,
            fell: None,
            finished: 0.0,
            hot: None,
            focus: None,
            swell: 0.0,
            back: vec![],
        })
    }

    pub fn size(&self) -> (f32, f32) {
        if self.small { SMALL } else { FULL }
    }
    pub fn d2d(&self) -> &ID2D1Factory {
        &self.g.d2d
    }
    /// Colores del borde y del fondo de la ventana.
    pub fn frame_color(&self) -> u32 {
        self.top().frame.colorref()
    }
    /// La tinta que más se ve.
    fn top(&self) -> Ink {
        self.waves.iter().rev().find(|w| w.cover > 0.5).map_or(self.grey, |w| Ink::of_tone(w.tone))
    }
    /// A qué color tienden el logo y los botones.
    fn accent_goal(&self) -> Rgb {
        match self.waves.iter().rev().find(|w| w.goal > 0.0) {
            Some(w) => Ink::of_tone(w.tone).accent,
            None if self.phase == Phase::Done => Rgb(0.58, 0.59, 0.62),
            None => Ink::of_tone(Tone::Own).accent,
        }
    }
    fn swell_goal(&self) -> f32 {
        if self.hot == Some(Act::Main) && self.phase == Phase::Home { 1.0 } else { 0.0 }
    }
    /// Para las imágenes de prueba: idioma y versión anterior.
    #[cfg(feature = "rehearsal")]
    pub fn pretend(&mut self, es: bool, from: Option<&str>) {
        self.es = es;
        self.updating = from.is_some();
        self.from = from.map(String::from);
    }
    #[cfg(feature = "rehearsal")]
    pub fn report(&mut self, done: f32, status: &str, result: Option<std::result::Result<String, String>>) {
        *self.progress.lock().unwrap() = Progress { done, status: status.into(), result };
    }

    // ---- lo que pasa

    pub fn begin(&mut self) {
        if self.start() {
            let o = Opts { start_menu: self.options[0], desktop: self.options[1], restore: self.options[0], wipe: self.options[1] };
            let (es, un, out) = (self.es, self.mode == Mode::Uninstall, self.progress.clone());
            std::thread::spawn(move || {
                let p = out.clone();
                let report: work::Report = Box::new(move |done, status| {
                    let mut p = p.lock().unwrap();
                    p.done = done;
                    if !status.is_empty() {
                        p.status = status;
                    }
                });
                let r = if un { work::uninstall(&o, es, &report) } else { work::install(&o, es, &report) };
                out.lock().unwrap().result = Some(r);
            });
        }
    }
    /// La parte de `begin` que solo es escena.
    pub fn start(&mut self) -> bool {
        if self.phase == Phase::Working || self.phase == Phase::Done || (self.mode != Mode::Uninstall && !work::payload_ok()) {
            return false;
        }
        *self.progress.lock().unwrap() = Default::default();
        // al reintentar, el rojo se retira y se empieza de nuevo
        if self.phase == Phase::Failed {
            self.waves[0].cover = if self.mode == Mode::Uninstall { 1.0 } else { 0.0 };
            self.waves[0].goal = self.waves[0].cover;
            self.waves[1..].iter_mut().for_each(|w| w.goal = 0.0);
        }
        self.phase = Phase::Working;
        self.status.clear();
        self.focus = None;
        self.fell = (self.mode != Mode::Uninstall && self.motion).then_some(self.clock);
        true
    }

    pub fn animating(&self) -> bool {
        self.phase == Phase::Working || self.waves.iter().any(|w| w.cover != w.goal) || self.accent != self.accent_goal() || self.swell != self.swell_goal() || (self.phase == Phase::Done && self.small)
    }

    /// Avanza `dt` segundos. Devuelve si la ventana pequeña ya terminó.
    pub fn tick(&mut self, dt: f32) -> bool {
        self.clock += dt;
        let swell = self.swell_goal();
        self.swell += (swell - self.swell) * (1.0 - (-dt * 14.0).exp());
        if (self.swell - swell).abs() < 0.01 {
            self.swell = swell;
        }
        if self.phase == Phase::Working {
            let un = self.mode == Mode::Uninstall;
            let falling = !self.small && self.fell.is_some_and(|f| self.clock - f < FALL);
            let mut p = self.progress.lock().unwrap();
            self.status = p.status.clone();
            // un poco de tinta desde el principio; toda, solo cuando ha salido bien
            let k = if matches!(p.result, Some(Ok(_))) { 1.0 } else { 0.12 + 0.74 * p.done.min(1.0) };
            if !falling {
                self.waves[0].goal = if un { 1.0 - k } else { k };
            }
            let end = match &p.result {
                // la ola verde sale un poco antes de que acabe la primera
                Some(Ok(_)) => !falling && (self.waves[0].cover == self.waves[0].goal || (self.updating && self.waves[0].cover > 0.9)),
                Some(Err(_)) => !falling,
                None => false,
            };
            if end {
                let r = p.result.take().unwrap();
                drop(p);
                self.finished = self.clock;
                match r {
                    Ok(m) => {
                        (self.phase, self.status) = (Phase::Done, m);
                        if self.updating {
                            self.waves.push(Wave { tone: Tone::Good, cover: 0.0, goal: 1.0 });
                        }
                    }
                    Err(m) => {
                        (self.phase, self.status) = (Phase::Failed, m);
                        self.waves.truncate(1);
                        self.waves[0].goal = self.waves[0].cover;
                        self.waves.push(Wave { tone: Tone::Bad, cover: 0.0, goal: 1.0 });
                        self.fell = None;
                        self.small = false;
                    }
                }
            }
        }
        let speed = if self.motion { 1.0 - (-dt * 3.6).exp() } else { 1.0 };
        for w in &mut self.waves {
            w.cover += (w.goal - w.cover) * speed;
            // al final va a paso fijo: si no, el último trozo no se acaba nunca
            let left = w.goal - w.cover;
            if self.motion {
                w.cover += left.signum() * (dt * 0.12).min(left.abs());
            }
            if (w.goal - w.cover).abs() < 0.002 {
                w.cover = w.goal;
            }
        }
        let accent = self.accent_goal();
        self.accent = self.accent.mix(accent, if self.motion { 1.0 - (-dt * 7.0).exp() } else { 1.0 });
        if (self.accent.0 - accent.0).abs() + (self.accent.1 - accent.1).abs() + (self.accent.2 - accent.2).abs() < 0.006 {
            self.accent = accent;
        }
        self.phase == Phase::Done && self.small && self.clock - self.finished > LINGER
    }

    // ---- los controles

    fn main_label(&self) -> String {
        let l = |a, b| t(self.es, a, b);
        match (self.phase, self.mode) {
            (Phase::Working, _) => String::new(),
            (Phase::Failed, _) => l("Try again", "Reintentar"),
            (Phase::Done, Mode::Uninstall) => l("Close", "Cerrar"),
            (Phase::Done, _) => l("Open AeTint", "Abrir AeTint"),
            (_, Mode::Uninstall) => l("Uninstall", "Desinstalar"),
            _ if self.updating => l("Update", "Actualizar"),
            _ => l("Install", "Instalar"),
        }
    }
    fn option_label(&self, i: usize) -> String {
        let l = |a, b| t(self.es, a, b);
        match (self.mode, i) {
            (Mode::Uninstall, 0) => l("Restore Adobe's colours", "Restaurar los colores de Adobe"),
            (Mode::Uninstall, _) => l("Delete my settings and themes", "Borrar mis ajustes y temas"),
            (_, 0) => l("Start menu", "Menú Inicio"),
            _ => l("Desktop shortcut", "Acceso en el escritorio"),
        }
    }
    fn option_area(&self, i: usize) -> Rect {
        let w = |i| self.g.width(&self.option_label(i), &self.f.small) + 23.0;
        let x = if i == 0 { PAD } else { PAD + w(0) + 26.0 };
        rect(x, 420.0, w(i), 16.0)
    }
    pub fn controls(&self) -> Vec<(Act, Rect)> {
        if self.small {
            return vec![];
        }
        let w = FULL.0;
        let mut v = vec![];
        // si no se pudo desinstalar, puede que haya que quitar una opción
        if self.phase == Phase::Home || (self.phase == Phase::Failed && self.mode == Mode::Uninstall) {
            for i in 0..2 {
                let r = self.option_area(i);
                v.push((Act::Option(i), Rect { left: r.left - 6.0, top: r.top - 6.0, right: r.right + 6.0, bottom: r.bottom + 6.0 }));
            }
        }
        if self.phase != Phase::Working && (self.phase != Phase::Home || self.mode == Mode::Uninstall || work::payload_ok()) {
            v.push((Act::Main, rect(w - PAD - 152.0, 450.0, 152.0, 40.0)));
        }
        v.push((Act::GitHub, rect(w - 104.0 - 64.0, 14.0, 64.0, 26.0)));
        v.push((Act::Minimize, rect(w - 94.0, 12.0, 30.0, 30.0)));
        if self.phase != Phase::Working {
            v.push((Act::Close, rect(w - 56.0, 12.0, 30.0, 30.0)));
        }
        v
    }
    pub fn at(&self, x: f32, y: f32) -> Option<Act> {
        self.controls().into_iter().find(|(_, r)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|c| c.0)
    }
    pub fn hover(&mut self, a: Option<Act>) -> bool {
        std::mem::replace(&mut self.hot, a) != a
    }
    pub fn toggle(&mut self, i: usize) {
        self.options[i] = !self.options[i];
    }
    pub fn next_focus(&mut self, back: bool) {
        let c = self.controls();
        let n = c.len();
        if n == 0 {
            return;
        }
        let i = match self.focus.and_then(|f| c.iter().position(|(a, _)| *a == f)) {
            Some(i) => (i + if back { n - 1 } else { 1 }) % n,
            None => if back { n - 1 } else { 0 },
        };
        self.focus = Some(c[i].0);
    }

    // ---- los textos

    fn words(&self) -> (String, String, bool) {
        let l = |a: &str, b: &str| t(self.es, a, b);
        let un = self.mode == Mode::Uninstall;
        match self.phase {
            Phase::Home if un => {
                let [restore, wipe] = self.options;
                let s = match (restore, wipe) {
                    (true, _) => l("Your Adobe apps go back to their original colours. Close them first.", "Tus programas de Adobe vuelven a sus colores originales. Ciérralos antes."),
                    (false, false) => l("Your Adobe apps keep the theme they have now.", "Tus programas de Adobe conservan el tema que tienen ahora."),
                    // borrar los datos sin restaurar deja los programas con el tema
                    (false, true) => l("Your Adobe apps keep their theme. Adobe's original files stay saved, so you can still go back later.", "Tus programas conservan el tema. Las copias de los archivos de Adobe se guardan, por si luego quieres volver."),
                };
                (l("Uninstall AeTint", "Desinstalar AeTint"), s, false)
            }
            Phase::Home if !work::payload_ok() => (l("Install AeTint", "Instalar AeTint"), l("This installer was built without AeTint's files.", "Este instalador se compiló sin los archivos de AeTint."), true),
            Phase::Home if self.updating => {
                let s = match &self.from {
                    Some(v) if v != VERSION => format!("{v}  →  {VERSION}"),
                    _ => l("It is already installed; this puts its files back.", "Ya está instalado; esto vuelve a poner sus archivos."),
                };
                (l("Update AeTint", "Actualizar AeTint"), s, false)
            }
            Phase::Home => (l("Install AeTint", "Instalar AeTint"), l("Only for your user, no administrator needed.", "Solo para tu usuario, sin permisos de administrador."), false),
            Phase::Working if un => (l("Removing AeTint", "Quitando AeTint"), self.status.clone(), false),
            Phase::Working if self.updating => (l("Updating AeTint", "Actualizando AeTint"), self.status.clone(), false),
            Phase::Working => (l("Installing AeTint", "Instalando AeTint"), self.status.clone(), false),
            Phase::Done if un => (l("AeTint is gone", "AeTint se ha quitado"), self.status.clone(), false),
            Phase::Done if self.updating => (l("AeTint is up to date", "AeTint está al día"), self.versions(), false),
            Phase::Done => (l("AeTint is ready", "AeTint está listo"), l("Open it, pick your colours and press Apply.", "Ábrelo, elige tus colores y pulsa Aplicar."), false),
            Phase::Failed => (l("Something went wrong", "Algo salió mal"), self.status.clone(), false),
        }
    }
    fn versions(&self) -> String {
        match &self.from {
            Some(v) if v != VERSION => format!("{v}  →  {VERSION}"),
            _ => format!("v{VERSION}"),
        }
    }

    // ---- el dibujo

    /// De dónde sale la tinta.
    fn source(&self) -> (f32, f32) {
        if self.small { (56.0, 64.0) } else { (PAD + 285.0, 211.0) }
    }

    /// El borde de una mancha, que ondea.
    fn blot(&self, cover: f32) -> Result<ID2D1Geometry> {
        let (cx, cy) = self.source();
        let r = cover * if self.small { 400.0 } else { 452.0 };
        let (wob, k) = ((r * 0.16).min(26.0), self.clock);
        let n = 180;
        let pts: Vec<_> = (0..n)
            .map(|i| {
                let a = i as f32 / n as f32 * std::f32::consts::TAU;
                let e = r + wob * ((a * 3.0 + k * 1.7).sin() * 0.5 + (a * 5.0 - k * 2.3).sin() * 0.32 + (a * 9.0 + k * 3.1).sin() * 0.18);
                v2(cx + a.cos() * e * 1.12, cy + a.sin() * e)
            })
            .collect();
        self.g.shape(pts[0], |s| unsafe { s.AddLines(&pts[1..]) })
    }

    /// Fondo de una tinta con una luz del acento, tramado para que no haga bandas.
    fn backdrop(&mut self, rt: &Canvas, tone: Tone) -> Result<ID2D1Bitmap> {
        let mut dpi = (96.0, 96.0);
        unsafe { rt.GetDpi(&mut dpi.0, &mut dpi.1) };
        let key = (tone, self.small, dpi.0 as u32);
        if let Some((_, b)) = self.back.iter().find(|b| b.0 == key) {
            return Ok(b.clone());
        }
        let k = dpi.0 / 96.0;
        let (w, h) = self.size();
        let (pw, ph) = ((w * k).ceil() as u32, (h * k).ceil() as u32);
        let mut px = Vec::with_capacity((pw * ph * 4) as usize);
        let mut seed = 0x2545_f491u32;
        let ink = Ink::of_tone(tone);
        let (b, a) = (ink.base, ink.accent);
        for y in 0..ph {
            for x in 0..pw {
                let (dx, dy) = ((x as f32 / k - w * 0.34) / 430.0, (y as f32 / k - h * 0.12) / 270.0);
                let g = (1.0 - (dx * dx + dy * dy).sqrt()).max(0.0);
                let c = b.mix(a, g * g * (3.0 - 2.0 * g) * 0.26);
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let n = (seed & 0xffff) as f32 / 65535.0;
                for v in [c.2, c.1, c.0] {
                    px.push((v * 255.0 + n).min(255.0) as u8);
                }
                px.push(255);
            }
        }
        let props = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: dpi.0, dpiY: dpi.1 };
        let bmp = unsafe { rt.CreateBitmap(D2D_SIZE_U { width: pw, height: ph }, Some(px.as_ptr() as *const _), pw * 4, &props)? };
        self.back.retain(|b| (b.0 .1, b.0 .2) == (key.1, key.2));
        self.back.push((key, bmp.clone()));
        Ok(bmp)
    }
    /// La ventana perdió su superficie de dibujo.
    pub fn forget(&mut self) {
        self.back.clear();
    }

    pub fn paint(&mut self, rt: &Canvas) -> Result<()> {
        let p = Painter::new(rt)?;
        let (w, h) = self.size();
        unsafe {
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            rt.Clear(Some(&col(self.grey.base, 1.0)));
            // las olas de abajo que ya no se ven no se dibujan
            let first = self.waves.iter().rposition(|v| v.cover >= 1.0);
            if first.is_none() {
                self.content(&p, &self.grey);
            }
            for i in first.unwrap_or(0)..self.waves.len() {
                let Wave { tone, cover, .. } = self.waves[i];
                if cover <= 0.002 {
                    continue;
                }
                let (back, ink) = (self.backdrop(rt, tone)?, Ink::of_tone(tone));
                let pour = |s: &Scene| {
                    rt.DrawBitmap(&back, Some(&rect(0.0, 0.0, w, h)), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None);
                    s.content(&p, &ink);
                };
                if cover >= 1.0 {
                    pour(self);
                    continue;
                }
                let blot = self.blot(cover)?;
                let mut layer = D2D1_LAYER_PARAMETERS {
                    contentBounds: rect(0.0, 0.0, w, h),
                    geometricMask: ManuallyDrop::new(Some(blot.clone())),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: 0.0, M32: 0.0 },
                    opacity: 1.0,
                    opacityBrush: ManuallyDrop::new(None),
                    layerOptions: D2D1_LAYER_OPTIONS_NONE,
                };
                rt.PushLayer(&layer, None);
                pour(self);
                rt.PopLayer();
                ManuallyDrop::drop(&mut layer.geometricMask);
                let edge = ink.accent.mix(Rgb(1.0, 1.0, 1.0), 0.4);
                for (wd, a) in [(12.0, 0.07), (6.0, 0.12), (2.0, 1.0)] {
                    rt.DrawGeometry(&blot, p.brush(edge, a), wd, None);
                }
            }
        }
        self.logo(&p)?;
        self.falling(&p);
        if let Some((_, r)) = self.focus.and_then(|f| self.controls().into_iter().find(|c| c.0 == f)) {
            p.stroke(Rect { left: r.left - 3.0, top: r.top - 3.0, right: r.right + 3.0, bottom: r.bottom + 3.0 }, 11.0, self.top().text, 0.9, 1.5);
        }
        Ok(())
    }

    /// Todo lo que cambia de color con la tinta.
    fn content(&self, p: &Painter, c: &Ink) {
        let (head, sub, bad) = self.words();
        // un error se lee antes que nada
        let sub_col = if bad { RED } else if self.phase == Phase::Failed { c.text } else { c.muted };
        if self.small {
            let sub = if self.phase == Phase::Done || sub.is_empty() { self.versions() } else { sub };
            p.text(&head, &self.f.head, rect(104.0, 38.0, 300.0, 26.0), c.text, 1.0, false);
            p.text(&sub, &self.f.body, rect(104.0, 66.0, 300.0, 20.0), sub_col, 1.0, false);
            return;
        }
        let w = FULL.0;
        p.text(&format!("Setup {VERSION}"), &self.f.mono, rect(PAD, 17.0, 200.0, 20.0), c.muted, 1.0, false);
        let hot = |a: Act| self.hot == Some(a);
        for (a, r) in self.controls() {
            let (mx, my) = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
            match a {
                Act::GitHub => {
                    p.fill(r, 6.0, c.frame.mix(c.text, if hot(a) { 0.16 } else { 0.0 }), 1.0);
                    p.text("GitHub", &self.f.small, r, c.text, 1.0, true);
                }
                Act::Minimize | Act::Close => {
                    if hot(a) {
                        p.fill(r, 6.0, c.frame, 1.0);
                    }
                    if a == Act::Minimize {
                        p.line(mx - 5.5, my, mx + 5.5, my, c.text, 1.0, 1.1);
                    } else {
                        p.line(mx - 5.0, my - 5.0, mx + 5.0, my + 5.0, c.text, 1.0, 1.1);
                        p.line(mx + 5.0, my - 5.0, mx - 5.0, my + 5.0, c.text, 1.0, 1.1);
                    }
                }
                Act::Main => {
                    let f = self.accent.mix(Rgb(1.0, 1.0, 1.0), if hot(a) { 0.14 } else { 0.0 });
                    p.fill(r, 9.0, f, 1.0);
                    p.text(&self.main_label(), &self.f.button, r, on(f), 1.0, true);
                }
                Act::Option(i) => {
                    let r = self.option_area(i);
                    let b = rect(r.left, r.top, 15.0, 15.0);
                    if self.options[i] {
                        p.fill(b, 4.0, self.accent, 1.0);
                        let k = on(self.accent);
                        p.line(b.left + 3.8, b.top + 7.8, b.left + 6.4, b.top + 10.5, k, 1.0, 1.7);
                        p.line(b.left + 6.4, b.top + 10.5, b.left + 11.3, b.top + 4.7, k, 1.0, 1.7);
                    } else {
                        p.stroke(b, 4.0, if hot(a) { c.text } else { c.muted }, 1.0, 1.2);
                    }
                    p.text(&self.option_label(i), &self.f.small, Rect { left: r.left + 23.0, right: r.right + 20.0, ..r }, c.text, 1.0, false);
                }
            }
        }
        p.text("AeTint", &self.f.word, rect(121.0, 52.0, 480.0, 72.0), c.text, 1.0, false);
        mini(p, c, PAD, 150.0);
        p.text(&head, &self.f.head, rect(PAD, 346.0, w - 2.0 * PAD, 26.0), c.text, 1.0, false);
        p.text(&sub, &self.f.wrap, rect(PAD, 378.0, w - 2.0 * PAD, 60.0), sub_col, 1.0, false);
        p.text("xjuanfxx", &self.f.small, rect(PAD, 460.0, 120.0, 20.0), c.muted, 0.8, false);
    }

    /// El logo, siempre con la tinta puesta. Mientras la gota cae, se queda vacío.
    fn logo(&self, p: &Painter) -> Result<()> {
        let (x, y, size) = if self.small { (28.0, 36.0, 56.0) } else { (PAD, 54.0, 68.0) };
        let a = self.accent;
        let (white, black) = (Rgb(1.0, 1.0, 1.0), Rgb(0.0, 0.0, 0.0));
        let stops = [(0.0, a.mix(white, 0.32)), (0.5, a), (1.0, a.mix(black, 0.38))].map(|(position, c)| D2D1_GRADIENT_STOP { position, color: col(c, 1.0) });
        let gone = self.fell.filter(|_| !self.small).map_or(1.0, |f| ((self.clock - f - FALL) / 0.5).clamp(0.0, 1.0));
        let id = Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: 0.0, M32: 0.0 };
        unsafe {
            let sc = p.rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let b = p.rt.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: v2(x, y), endPoint: v2(x + size, y + size) }, None, &sc)?;
            p.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(x, y, size, size), radiusX: size * 0.28, radiusY: size * 0.28 }, &b);
            // la gota se hincha un poco al señalar el botón
            let k = size / 32.0 * (1.0 + 0.07 * self.swell);
            let off = 16.0 * (size / 32.0 - k);
            p.rt.SetTransform(&Matrix3x2 { M11: k, M12: 0.0, M21: 0.0, M22: k, M31: x + off, M32: y + off + self.swell * 1.2 });
            p.rt.FillGeometry(&self.drop, p.brush(white, gone), None);
            for (bx, by, bw) in [(11.0, 15.6, 7.5), (13.0, 18.6, 8.0), (11.5, 21.6, 5.5)] {
                p.fill(rect(bx, by, bw, 1.9), 0.95, Rgb(0.067, 0.067, 0.106), gone);
            }
            let head = a.mix(black, 0.12);
            p.fill(rect(17.4, 12.6, 1.2, 11.8), 0.0, head, gone);
            p.fill(rect(16.5, 11.4, 3.0, 2.2), 0.7, head, gone);
            p.rt.SetTransform(&id);
        }
        Ok(())
    }

    /// La gota en el aire y las salpicaduras.
    fn falling(&self, p: &Painter) {
        let Some(at) = self.fell.filter(|_| !self.small).map(|f| self.clock - f) else { return };
        let (cx, cy) = self.source();
        let c = Ink::of_tone(Tone::Own).accent;
        if at < FALL {
            let k = at / FALL;
            let (x0, y0) = (PAD + 34.0, 90.0);
            let x = x0 + (cx - x0) * k;
            let y = y0 - 165.0 * k * (1.0 - k) + (cy - y0) * k * k;
            let a = ((cy - y0) * 2.0 * k - 165.0 * (1.0 - 2.0 * k)).atan2(cx - x0) - std::f32::consts::FRAC_PI_2;
            let s = 2.1 - 0.5 * k;
            let (sin, cos) = (a.sin() * s, a.cos() * s);
            // el centro de la gota, (16, 17), va a (x, y)
            let m = Matrix3x2 { M11: cos, M12: sin, M21: -sin, M22: cos, M31: x - 16.0 * cos + 17.0 * sin, M32: y - 16.0 * sin - 17.0 * cos };
            unsafe {
                p.rt.SetTransform(&m);
                p.rt.FillGeometry(&self.drop, p.brush(c, 1.0), None);
                p.rt.SetTransform(&Matrix3x2 { M11: 1.0, M12: 0.0, M21: 0.0, M22: 1.0, M31: 0.0, M32: 0.0 });
            }
        } else if at < FALL + 0.8 {
            let k = at - FALL;
            for i in 0..14 {
                let f = i as f32;
                let rnd = |m: f32| (f * m).sin().abs();
                let (a, v) = (f / 14.0 * std::f32::consts::TAU + rnd(7.3) * 0.4, 120.0 + rnd(3.7) * 190.0);
                p.circle(cx + a.cos() * v * k, cy + (a.sin() * v - 90.0) * k + 330.0 * k * k, 2.0 + rnd(5.1) * 4.0, c.mix(Rgb(1.0, 1.0, 1.0), 0.15), (1.0 - k * 1.3).max(0.0));
            }
        }
    }
}

/// Color del texto sobre el acento.
fn on(c: Rgb) -> Rgb {
    if c.luma() > 0.36 { Rgb(0.067, 0.067, 0.106) } else { Rgb(1.0, 1.0, 1.0) }
}

/// After Effects en miniatura, de 568×176.
fn mini(p: &Painter, c: &Ink, x: f32, y: f32) {
    let r = |a: f32, b: f32, w: f32, h: f32| rect(x + a, y + b, w, h);
    let bar = |a: f32, b: f32, w: f32, h: f32, k: f32| p.fill(r(a, b, w, h), h / 2.0, c.muted, k);
    p.fill(r(0.0, 0.0, 568.0, 176.0), 9.0, c.gap, 1.0);
    p.fill(r(1.0, 1.0, 566.0, 15.0), 8.0, c.panel, 1.0);
    p.fill(r(1.0, 9.0, 566.0, 7.0), 0.0, c.panel, 1.0);
    let mut mx = 11.0;
    for w in [24.0, 18.0, 40.0, 22.0, 24.0, 34.0] {
        bar(mx, 7.0, w, 3.0, 0.55);
        mx += w + 11.0;
    }
    for (a, b, w, h) in [(4.0, 20.0, 112.0, 82.0), (120.0, 20.0, 330.0, 82.0), (454.0, 20.0, 110.0, 82.0), (4.0, 106.0, 176.0, 66.0), (184.0, 106.0, 380.0, 66.0)] {
        p.fill(r(a, b, w, h), 4.0, c.panel, 1.0);
    }
    // proyecto, visor y efectos
    p.fill(r(8.0, 50.0, 104.0, 9.0), 2.0, c.accent, 0.35);
    bar(12.0, 28.0, 34.0, 4.0, 0.9);
    bar(462.0, 28.0, 48.0, 4.0, 0.9);
    for i in 0..5 {
        let b = 42.0 + i as f32 * 11.0;
        bar(12.0, b, [62.0, 78.0, 50.0, 70.0, 44.0][i], 3.0, 0.55);
        bar(462.0, b, [70.0, 52.0, 80.0, 60.0, 66.0][i], 3.0, 0.55);
    }
    p.fill(r(222.0, 26.0, 126.0, 70.0), 0.0, Rgb(0.0, 0.0, 0.0), 1.0);
    // línea de tiempo
    p.fill(r(12.0, 112.0, 46.0, 5.0), 2.0, c.accent, 1.0);
    p.fill(r(194.0, 112.0, 360.0, 3.0), 1.5, c.frame, 1.0);
    for i in 0..3 {
        let b = 124.0 + i as f32 * 14.0;
        bar(12.0, b + 4.0, [84.0, 64.0, 74.0][i], 3.0, 0.55);
        p.fill(r([194.0, 228.0, 272.0][i], b, [250.0, 190.0, 230.0][i], 10.0), 2.0, c.panel.mix(c.accent, [0.95, 0.62, 0.38][i]), 1.0);
    }
    p.fill(r(330.0, 110.0, 1.0, 62.0), 0.0, c.accent.mix(c.text, 0.35), 1.0);
    p.fill(r(326.5, 109.0, 8.0, 6.0), 1.5, c.accent.mix(c.text, 0.35), 1.0);
    p.stroke(r(0.0, 0.0, 568.0, 176.0), 9.0, c.frame, 1.0, 1.0);
}
