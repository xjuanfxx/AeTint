//! Instalaciones de After Effects, copias de los originales, escritura (con permisos de administrador si hace falta)
//! y restauración.
//!
//! Regla de oro: un tema siempre se fabrica a partir del ORIGINAL guardado en %LOCALAPPDATA%\AeTint\originals,
//! nunca encima de un archivo ya tematizado. Cada archivo escrito se verifica byte a byte.

use crate::aelib::AeLib;
use crate::dvaui::{Dvaui, Kind};
use crate::remap::Palette;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Programa de Adobe. Premiere Pro y Media Encoder usan el mismo framework de interfaz que After Effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum App {
    AfterEffects,
    Premiere,
    MediaEncoder,
    Photoshop,
}

impl App {
    /// Nombre del proceso.
    pub fn exe(self) -> &'static str {
        match self {
            App::AfterEffects => "AfterFX.exe",
            App::Premiere => PREMIERE_EXE,
            App::MediaEncoder => "Adobe Media Encoder.exe",
            App::Photoshop => "Photoshop.exe",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            App::AfterEffects => "After Effects",
            App::Premiere => "Premiere Pro",
            App::MediaEncoder => "Media Encoder",
            App::Photoshop => "Photoshop",
        }
    }

    /// La abreviatura de Adobe, para donde el nombre completo no cabe.
    pub fn short(self) -> &'static str {
        match self {
            App::AfterEffects => "Ae",
            App::Premiere => "Pr",
            App::MediaEncoder => "AME",
            App::Photoshop => "Ps",
        }
    }
}

/// Premiere no trae dvaui.dll: lo lleva dentro del ejecutable (unos 745 MB).
const PREMIERE_EXE: &str = "Adobe Premiere Pro.exe";

#[derive(Debug, Clone)]
pub struct Target {
    pub app: App,
    pub id: String,
    pub label: String,
    pub support: PathBuf,
    /// La pantalla de inicio que carga de verdad esta versión, si es la copia compartida de Common Files
    /// (AE 2024: la suya es más antigua que la compartida, y UXP carga la más nueva).
    pub shared_home: Option<PathBuf>,
}

impl Target {
    /// «Pr 2026»
    pub fn short_label(&self) -> String {
        self.label.replacen(self.app.name(), self.app.short(), 1)
    }

    pub fn file(&self, f: FileKind) -> PathBuf {
        if let (FileKind::Home(_), Some(h)) = (f, &self.shared_home) {
            return h.join(f.name().trim_start_matches(crate::uxp::HOME_DIR).trim_start_matches('/'));
        }
        if let (FileKind::Home(_), App::Photoshop) = (f, self.app) {
            return self.support.join("Required/UXP/com.adobe.ccx.start").join(f.name().trim_start_matches(crate::uxp::HOME_DIR).trim_start_matches('/'));
        }
        self.support.join(self.name(f))
    }

    /// El archivo que dice qué versión es (en After Effects lo dice AfterFXLib.dll).
    pub fn version_file(&self) -> PathBuf {
        match self.app {
            App::Photoshop => self.support.join(self.app.exe()),
            _ => self.file(FileKind::Dvaui),
        }
    }

    /// El archivo cuyo tamaño mira aetint_menu.dll para saber si Adobe actualizó el programa: un tema lo deja en un
    /// tamaño y la actualización en otro.
    fn stamp_file(&self) -> PathBuf {
        self.file(match self.app {
            App::AfterEffects => FileKind::AeLib,
            App::Photoshop => FileKind::UiColors,
            _ => FileKind::Dvaui,
        })
    }

    /// Nombre del archivo en este programa.
    pub fn name(&self, f: FileKind) -> &'static str {
        match (self.app, f) {
            (App::Premiere, FileKind::Dvaui) => PREMIERE_EXE,
            _ => f.name(),
        }
    }

    /// Los archivos que AeTint toca en esta versión.
    pub fn files(&self) -> Vec<FileKind> {
        FileKind::all()
            .into_iter()
            .filter(|f| match f {
                FileKind::AeLib => self.app == App::AfterEffects,
                FileKind::Owl | FileKind::UiColors | FileKind::HostCss => self.app == App::Photoshop,
                FileKind::Splash(i) => SPLASH_FILES[*i as usize].0 == self.app,
                FileKind::Home(_) if self.app == App::MediaEncoder => false,
                FileKind::Home(i) => self.shared_home.is_some() || (*i as usize) < crate::uxp::HOME_BUNDLED,
                _ => true,
            })
            .collect()
    }

    /// Los archivos que llevan los colores de los paneles.
    pub fn main_files(&self) -> Vec<FileKind> {
        self.files().into_iter().filter(|f| !matches!(f, FileKind::Home(_) | FileKind::Splash(_))).collect()
    }

    /// Lo escrito por última vez sigue ahí (mismo tamaño y fecha), sin leer el archivo entero.
    pub fn untouched(&self, st: &State) -> bool {
        st.applied.get(&self.id).is_some_and(|a| !a.lost && file_stamp(&self.file(FileKind::Dvaui)) == Some((a.size, a.mtime)))
    }

    /// La copia del original ocupa mucho y aún no está hecha: su tamaño.
    pub fn big_backup(&self) -> Option<u64> {
        if self.app != App::Premiere || backup_path(self, FileKind::Dvaui).is_file() {
            return None;
        }
        file_stamp(&self.file(FileKind::Dvaui)).map(|s| s.0)
    }
}

/// "10.16.4" / "99.10.0.75" → números comparables.
fn ver(s: &str) -> Vec<u32> {
    s.split('.').map(|x| x.trim().parse().unwrap_or(0)).collect()
}

fn manifest_info(dir: &Path) -> Option<(Vec<u32>, Option<Vec<u32>>)> {
    let m: serde_json::Value = serde_json::from_slice(&fs::read(dir.join("manifest.json")).ok()?).ok()?;
    let v = ver(m["version"].as_str()?);
    let ae_min = m["host"].as_array().and_then(|h| h.iter().find(|x| x["app"] == "aftereffects")).and_then(|x| x["minVersion"].as_str()).map(ver);
    Some((v, ae_min))
}

/// Si esta versión de AE carga la pantalla de inicio compartida de Common Files en vez de la suya:
/// la compartida tiene que admitir AE (minVersion ≤ la versión de AE) y ser más nueva que la propia.
fn shared_home(support: &Path, ae_major: Option<u32>) -> Option<PathBuf> {
    let (own, _) = manifest_info(&support.join(crate::uxp::HOME_DIR))?;
    let major = ae_major?;
    let root = PathBuf::from(std::env::var_os("CommonProgramW6432").or_else(|| std::env::var_os("CommonProgramFiles"))?).join("Adobe").join("UXP").join("extensions");
    let mut best: Option<(Vec<u32>, PathBuf)> = None;
    for e in fs::read_dir(root).ok()?.flatten() {
        if !e.file_name().to_string_lossy().starts_with("com.adobe.ccx.start-") {
            continue;
        }
        let Some((v, Some(min))) = manifest_info(&e.path()) else { continue };
        if min.first().copied().unwrap_or(u32::MAX) > major || v <= own {
            continue;
        }
        if best.as_ref().map_or(true, |b| v > b.0) {
            best = Some((v, e.path()));
        }
    }
    best.map(|b| b.1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Dvaui,
    AeLib,
    /// Photoshop: marco y pestañas, colores con nombre y colores de los paneles UXP (ver `photoshop`).
    Owl,
    UiColors,
    HostCss,
    /// Donde guardan el splash Premiere, Media Encoder y Photoshop (índice en `SPLASH_FILES`).
    Splash(u8),
    /// Un archivo de estilos de la pantalla de inicio (índice en `uxp::HOME_FILES`).
    Home(u8),
}

const ICON_INDEX: &str = "Resources/IconResources.idx";

/// Archivos con el splash de cada programa.
const SPLASH_FILES: [(App, &str); 7] = [
    (App::Premiere, "png/pr_splash.png"),
    (App::Premiere, "png/pr_splash@3to2x.png"),
    (App::Premiere, "png/pr_splash@2x.png"),
    (App::MediaEncoder, "Adobe Media Encoder.exe"),
    (App::Photoshop, "Resources/PSIconsLowRes.dat"),
    (App::Photoshop, "Resources/PSIconsHighRes.dat"),
    // el índice, después de los paquetes a los que apunta
    (App::Photoshop, ICON_INDEX),
];

impl FileKind {
    pub fn name(self) -> &'static str {
        match self {
            FileKind::Dvaui => "dvaui.dll",
            FileKind::AeLib => "AfterFXLib.dll",
            FileKind::Owl => "AdobeOwl.dll",
            FileKind::UiColors => "Required/UIColors.txt",
            FileKind::HostCss => "Required/UXP/host-theme.css",
            FileKind::Splash(i) => SPLASH_FILES[i as usize].1,
            FileKind::Home(i) => crate::uxp::HOME_FILES[i as usize],
        }
    }

    /// Todos los archivos que AeTint puede tocar en una instalación.
    pub fn all() -> Vec<FileKind> {
        let mut v = vec![FileKind::Dvaui, FileKind::AeLib, FileKind::Owl, FileKind::UiColors, FileKind::HostCss];
        v.extend((0..SPLASH_FILES.len()).map(|i| FileKind::Splash(i as u8)));
        v.extend((0..crate::uxp::HOME_FILES.len()).map(|i| FileKind::Home(i as u8)));
        v
    }
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct State {
    /// "<id>/<archivo>" → sha256 de lo último que escribió AeTint.
    pub written: BTreeMap<String, String>,
    /// Tema instalado en cada versión (para que AeTint abra con él).
    #[serde(default)]
    pub applied: BTreeMap<String, AppliedTheme>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppliedTheme {
    pub palette: Palette,
    #[serde(default)]
    pub light: Option<Palette>,
    #[serde(default)]
    pub overrides: BTreeMap<String, String>,
    /// tamaño y fecha del dvaui.dll escrito: comprobación rápida de que sigue siendo el nuestro
    pub size: u64,
    pub mtime: u64,
    /// tamaño del AfterFXLib.dll escrito: un tema no lo cambia y una actualización de Adobe sí. Lo mira
    /// aetint_menu.dll dentro de AE para avisar (0 = aplicado con una versión anterior de AeTint).
    #[serde(default)]
    pub lib_size: u64,
    /// el splash que se puso (None = aplicado con una versión anterior de AeTint, que no lo anotaba)
    #[serde(default)]
    pub splash: Option<AppliedSplash>,
    /// una actualización de Adobe se lo llevó y aún no se ha podido volver a poner. Hay que recordarlo: al
    /// intentarlo se renueva la copia de los originales y ya no se podría deducir comparando con ella.
    #[serde(default)]
    pub lost: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppliedSplash {
    pub source: Option<String>,
    pub style: Option<String>,
    pub duo: bool,
    pub focus: Option<(f32, f32)>,
}

impl AppliedTheme {
    /// La configuración con la que se puso este tema; lo que no se anotó sale de la actual.
    pub fn config(&self, now: &Config) -> Config {
        let mut c = now.clone();
        c.palette = self.palette.clone();
        if let Some(l) = &self.light {
            c.light = l.clone();
        }
        c.overrides = self.overrides.clone();
        if let Some(s) = &self.splash {
            c.splash = s.source.clone();
            c.splash_style = s.style.clone();
            c.splash_duo = s.duo;
            c.splash_focus = s.focus;
        }
        c
    }
}

/// ¿Una actualización de Adobe reemplazó los archivos con tema? Lo instalado ya no es lo que escribió AeTint y
/// tampoco es el mismo build con otros colores (eso sería el tema de otro programa).
pub fn lost_theme(t: &Target, f: FileKind, installed: &[u8], st: &State) -> bool {
    st.applied.get(&t.id).is_some_and(|a| {
        st.written.get(&key(t, f)).is_some_and(|w| *w != sha(installed))
            && is_pristine(f, installed)
            && (a.lost || fs::read(backup_path(t, f)).is_ok_and(|b| !same_build(f, installed, &b)))
    })
}

fn file_stamp(p: &Path) -> Option<(u64, u64)> {
    let m = fs::metadata(p).ok()?;
    let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some((m.len(), t))
}

/// Qué tema tiene instalada una versión de AE, sin leer los archivos enteros.
pub enum Installed {
    /// el tema de AeTint, con esta paleta
    Ours(AppliedTheme),
    /// los archivos de Adobe sin tocar
    Original,
    /// otro programa o no se sabe
    Unknown,
}

pub fn installed_theme(t: &Target) -> Installed {
    let st = load_state();
    let dv = t.file(FileKind::Dvaui);
    if t.app == App::Premiere && !st.applied.contains_key(&t.id) {
        return Installed::Original;
    }
    if let (Some(a), Some((size, mtime))) = (st.applied.get(&t.id), file_stamp(&dv)) {
        if a.size == size && a.mtime == mtime {
            return Installed::Ours(a.clone());
        }
    }
    match fs::read(&dv) {
        // Adobe lo actualizó: su tema sigue siendo el que tenía, y se puede reaplicar
        Ok(b) if lost_theme(t, FileKind::Dvaui, &b, &st) => st.applied.get(&t.id).cloned().map_or(Installed::Unknown, Installed::Ours),
        Ok(b) if st.written.get(&key(t, FileKind::Dvaui)) != Some(&sha(&b)) && Dvaui::open(&b).is_ok() => Installed::Original,
        _ => Installed::Unknown,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Paleta oscura: brillos Darkest y Dark de AE.
    pub palette: Palette,
    /// Paleta clara: brillo Light de AE.
    #[serde(default = "Palette::light_default")]
    pub light: Palette,
    /// Colores de AE puestos a mano (claves sin "ae-color-").
    pub overrides: BTreeMap<String, String>,
    pub selected: Vec<String>,
    /// Menús Win32 y barra de título (aetint_menu.dll). Activado por defecto.
    #[serde(default = "yes")]
    pub menus: bool,
    /// menús de After Effects con fondo de vidrio (experimental)
    #[serde(default)]
    pub menu_glass: bool,
    /// un icono en cada opción de los menús de After Effects
    #[serde(default)]
    pub menu_icons: bool,
    /// barra de título propia en After Effects: de vidrio, o plana (`flat_title`). Con las dos apagadas, la de Windows
    #[serde(default)]
    pub glass_title: bool,
    #[serde(default)]
    pub flat_title: bool,
    /// Vigilante (proceso aparte) que carga los menús en las versiones de AE sin el plugin. Apagado por defecto.
    #[serde(default)]
    pub watcher: bool,
    /// Idioma de la interfaz: "en" (por defecto) o "es".
    #[serde(default = "default_lang")]
    pub lang: String,
    /// Sonido al terminar de aplicar o restaurar.
    #[serde(default = "yes")]
    pub sounds: bool,
    /// Imagen propia para la pantalla de inicio de AE (copia guardada en %LOCALAPPDATA%\AeTint).
    #[serde(default)]
    pub splash: Option<String>,
    /// La última imagen propia elegida, para volver a ella después de probar un fondo de AeTint.
    #[serde(default)]
    pub splash_file: Option<String>,
    /// Pantalla de inicio: la imagen en un recuadro redondeado (true; en 2024 y anteriores el de Adobe) o en todo
    /// el lado derecho fundida con el panel (false, el modo normal).
    #[serde(default)]
    pub splash_frame: bool,
    /// Diseño del splash ("fade", "frame", "full", "slant", "curve"). None = el de `splash_frame` (v0.4.4 y antes).
    #[serde(default)]
    pub splash_style: Option<String>,
    /// La imagen del splash en dos tintas, con los colores de la paleta.
    #[serde(default)]
    pub splash_duo: bool,
    /// Punto de la imagen del splash que se quiere ver (0..1 en cada eje). None = lo elige AeTint (la zona con
    /// más interés).
    #[serde(default)]
    pub splash_focus: Option<(f32, f32)>,
    /// Photoshop: el espacio alrededor de la imagen en gris puro, tan oscuro como el tema, en vez de con su color.
    #[serde(default)]
    pub neutral_canvas: bool,
}

fn default_lang() -> String {
    "en".into()
}

fn yes() -> bool {
    true
}

impl Config {
    pub fn style(&self) -> crate::splash::Style {
        crate::splash::Style::from_id(self.splash_style.as_deref().unwrap_or(if self.splash_frame { "frame" } else { "fade" }))
    }
}

impl Default for Config {
    fn default() -> Self {
        Config { palette: Palette::default(), light: Palette::light_default(), overrides: BTreeMap::new(), selected: Vec::new(), menus: true, menu_glass: false, menu_icons: false, glass_title: false, flat_title: false, watcher: false, lang: default_lang(), sounds: true, splash: None, splash_file: None, splash_frame: false, splash_style: None, splash_duo: false, splash_focus: None, neutral_canvas: false }
    }
}

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("AeTint")
}

/// Registro de AeTint (%LOCALAPPDATA%\AeTintetint.log): cada aplicación o restauración y su resultado,
/// con el error completo. Es lo que se abre al pulsar un error en el aviso de estado.
pub fn log_path() -> PathBuf {
    data_dir().join("aetint.log")
}

pub fn log_event(msg: &str) {
    let p = log_path();
    let _ = fs::create_dir_all(data_dir());
    // no crece sin límite: pasado 1 MB se queda la mitad más reciente
    if let Ok(m) = fs::metadata(&p) {
        if m.len() > 1_000_000 {
            if let Ok(old) = fs::read(&p) {
                let keep = &old[old.len() / 2..];
                let start = keep.iter().position(|&c| c == 10).map_or(0, |i| i + 1);
                let _ = fs::write(&p, &keep[start..]);
            }
        }
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(&p) {
        let _ = writeln!(f, "[{}] {msg}", now_utc());
    }
}

/// Fecha y hora UTC "AAAA-MM-DD HH:MM:SS" (sin dependencias).
fn now_utc() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let (days, secs) = (t.div_euclid(86_400), t.rem_euclid(86_400));
    // días desde 1970-01-01 → fecha civil (algoritmo de Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02} UTC", secs / 3600, secs / 60 % 60, secs % 60)
}

fn load<T: for<'a> Deserialize<'a> + Default>(name: &str) -> T {
    fs::read(data_dir().join(name)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
fn save<T: Serialize>(name: &str, v: &T) {
    let _ = fs::create_dir_all(data_dir());
    if let Ok(s) = serde_json::to_vec_pretty(v) {
        let _ = fs::write(data_dir().join(name), s);
    }
}
/// Un tema guardado por el usuario en la biblioteca ("My themes").
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedTheme {
    pub name: String,
    pub palette: Palette,
    #[serde(default)]
    pub light: Option<Palette>,
    #[serde(default)]
    pub overrides: BTreeMap<String, String>,
}

pub fn load_themes() -> Vec<SavedTheme> {
    load("themes.json")
}
pub fn save_themes(t: &[SavedTheme]) {
    save("themes.json", &t.to_vec())
}

/// Archivo .aetint: un tema para compartir (el mismo contenido que en "My themes", con versión de formato).
#[derive(Serialize, Deserialize)]
struct ThemeFile {
    aetint: u32,
    #[serde(flatten)]
    theme: SavedTheme,
}

pub fn export_theme(t: &SavedTheme, path: &Path) -> Result<(), String> {
    let f = ThemeFile { aetint: 1, theme: t.clone() };
    let json = serde_json::to_vec_pretty(&f).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| tr!("couldn't save {}: {}", "no se pudo guardar {}: {}", path.display(), e))
}

/// Un tema de AeTint, o los de un editor o terminal (el primero es el que se carga).
pub fn import_themes(path: &Path) -> Result<Vec<SavedTheme>, String> {
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("aetint")) {
        return import_theme(path).map(|t| vec![t]);
    }
    crate::editors::read(path).ok_or_else(|| tr!("{} isn't a theme AeTint can read", "{} no es un tema que AeTint sepa leer", path.display()))
}

pub fn import_theme(path: &Path) -> Result<SavedTheme, String> {
    let b = fs::read(path).map_err(|e| tr!("couldn't read {}: {}", "no se pudo leer {}: {}", path.display(), e))?;
    let f: ThemeFile = serde_json::from_slice(&b).map_err(|_| tr!("{} isn't an AeTint theme", "{} no es un tema de AeTint", path.display()))?;
    // los colores tienen que ser válidos
    f.theme.palette.resolve()?;
    if let Some(l) = &f.theme.light {
        l.resolve()?;
    }
    let mut t = f.theme;
    if t.name.trim().is_empty() {
        t.name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Imported".into());
    }
    Ok(t)
}

/// Guarda una copia de la imagen del splash en la carpeta de datos (así no depende del archivo original).
pub fn store_splash(src: &Path) -> Result<String, String> {
    crate::splash::load(src)?;
    let ext = src.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_else(|| "png".into());
    let b = fs::read(src).map_err(|e| e.to_string())?;
    // el nombre sale del contenido: otra versión de AE puede seguir con la imagen anterior y hay que poder reaplicarla
    let dst = data_dir().join(format!("splash-{}.{ext}", &sha(&b)[..12]));
    let _ = fs::create_dir_all(data_dir());
    if !dst.is_file() {
        fs::write(&dst, &b).map_err(|e| e.to_string())?;
    }
    Ok(dst.display().to_string())
}

pub fn load_config() -> Config {
    let mut c: Config = load("config.json");
    if c.splash_file.is_none() {
        c.splash_file = c.splash.clone().filter(|p| Path::new(p).is_file());
    }
    c
}

/// El splash de Adobe de una versión, para la vista previa: de la copia guardada o, si aún no hay, de lo instalado.
pub fn splash_original(t: &Target) -> Option<image::RgbaImage> {
    let read = |f| fs::read(backup_path(t, f)).or_else(|_| fs::read(t.file(f))).ok();
    if t.app == App::AfterEffects {
        return crate::splash::original(&read(FileKind::AeLib)?);
    }
    // el último de la lista es el de más resolución
    let f = t.files().into_iter().rev().find(|f| matches!(f, FileKind::Splash(_)) && f.name() != ICON_INDEX)?;
    crate::splash::original_at(&read(f)?)
}
pub fn save_config(c: &Config) {
    save("config.json", c)
}
pub fn load_state() -> State {
    load("state.json")
}
fn save_state(s: &State) {
    save("state.json", s)
}

pub fn sha(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

pub fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

pub fn find_targets() -> Vec<Target> {
    let mut roots: Vec<PathBuf> = ["ProgramW6432", "ProgramFiles"].iter().filter_map(|v| std::env::var_os(v).map(PathBuf::from)).collect();
    roots.push(PathBuf::from(r"C:\Program Files"));
    let mut out: Vec<Target> = Vec::new();
    for root in roots {
        let Ok(rd) = fs::read_dir(root.join("Adobe")) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            // "Adobe After Effects 2024" → 24
            let major = name.rsplit(' ').next().and_then(|y| y.parse::<u32>().ok()).filter(|y| *y >= 2000).map(|y| y - 2000);
            let (app, support) = if name.starts_with("Adobe After Effects") {
                (App::AfterEffects, e.path().join("Support Files"))
            } else if name.starts_with("Adobe Premiere Pro") {
                (App::Premiere, e.path())
            } else if name.starts_with("Adobe Media Encoder") {
                (App::MediaEncoder, e.path())
            } else if name.starts_with("Adobe Photoshop") {
                (App::Photoshop, e.path())
            } else {
                continue;
            };
            let there = match app {
                App::AfterEffects => support.join("dvaui.dll").is_file() && support.join("AfterFXLib.dll").is_file(),
                // experimentales: solo desde 2026, que es lo probado
                App::Premiere => major >= Some(26) && support.join(PREMIERE_EXE).is_file(),
                App::MediaEncoder => major >= Some(26) && support.join("dvaui.dll").is_file(),
                App::Photoshop => major >= Some(26) && support.join("AdobeOwl.dll").is_file() && support.join("Required/UIColors.txt").is_file(),
            };
            if !there {
                continue;
            }
            let id = slug(&name);
            if out.iter().any(|t| t.id == id) {
                continue;
            }
            let shared_home = if app == App::AfterEffects { shared_home(&support, major) } else { None };
            out.push(Target { app, id, label: name.trim_start_matches("Adobe ").to_string(), support, shared_home });
        }
    }
    // la lista se enseña al revés: After Effects arriba, con la versión más nueva primero
    out.sort_by(|a, b| (a.app == App::AfterEffects, &a.label).cmp(&(b.app == App::AfterEffects, &b.label)));
    // una copia compartida la tematiza solo una versión (la primera), para no guardar como original un archivo
    // que ya tiene el tema de otra
    let mut seen = Vec::new();
    for t in &mut out {
        if let Some(h) = &t.shared_home {
            if seen.contains(h) {
                t.shared_home = None;
            } else {
                seen.push(h.clone());
            }
        }
    }
    out
}

/// Plugin de arranque que carga la DLL de los menús (crates/loader), instalado en "Plug-ins".
pub const AEX_NAME: &str = "AeTint.aex";

/// El mismo para Premiere y Media Encoder, que cargan importadores (crates/loader-pr).
pub const PRM_NAME: &str = "AeTint.prm";

/// Y para Photoshop, como plugin de automatización (es la misma DLL que la de Premiere).
pub const PS_NAME: &str = "AeTint.8li";

pub fn aex_path(t: &Target) -> PathBuf {
    match t.app {
        App::AfterEffects => t.support.join("Plug-ins").join(AEX_NAME),
        App::Photoshop => t.support.join("Plug-ins").join(PS_NAME),
        _ => t.support.join("PlugIns").join("Common").join(PRM_NAME),
    }
}

fn loader_bytes(t: &Target) -> Option<Vec<u8>> {
    let name = if t.app == App::AfterEffects { "aetint_loader.dll" } else { "aetint_loader_pr.dll" };
    fs::read(std::env::current_exe().ok()?.with_file_name(name)).ok()
}

/// Los archivos de la pantalla de inicio compartida van aparte ("<id>/shared/…"): su original no es el de la
/// copia propia de esa versión.
fn rel(t: &Target, f: FileKind) -> String {
    match (f, &t.shared_home) {
        (FileKind::Home(_), Some(_)) => format!("shared/{}", f.name()),
        _ => t.name(f).to_string(),
    }
}

fn backup_path(t: &Target, f: FileKind) -> PathBuf {
    data_dir().join("originals").join(&t.id).join(rel(t, f))
}

pub fn key(t: &Target, f: FileKind) -> String {
    format!("{}/{}", t.id, rel(t, f))
}

/// ¿Este contenido sirve como original?
/// ¿Mismo tamaño y misma sección de código? AeTint solo cambia datos (.rdata / .rsrc), nunca el código.
fn same_code(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && same_text(a, b)
}

/// La misma sección de código, aunque el archivo haya crecido.
fn same_text(a: &[u8], b: &[u8]) -> bool {
    let (Ok(pa), Ok(pb)) = (crate::pe::Pe::parse(a), crate::pe::Pe::parse(b)) else { return false };
    match (pa.sec(".text"), pb.sec(".text")) {
        (Some(x), Some(y)) => {
            let (xa, xb) = (x.raw as usize, (x.raw + x.raw_size) as usize);
            let (ya, yb) = (y.raw as usize, (y.raw + y.raw_size) as usize);
            xb <= a.len() && yb <= b.len() && a[xa..xb] == b[ya..yb]
        }
        _ => false,
    }
}

/// ¿El mismo build que la copia guardada, con otros colores? (un tema, no una actualización de Adobe)
fn same_build(f: FileKind, a: &[u8], b: &[u8]) -> bool {
    match f {
        FileKind::Dvaui | FileKind::AeLib => same_code(a, b),
        FileKind::Owl => crate::photoshop::same_owl(a, b),
        FileKind::UiColors => crate::photoshop::same_ui_colors(a, b),
        FileKind::HostCss | FileKind::Home(_) => crate::uxp::same_but_colors(a, b),
        // con nuestro splash puesto, la copia guardada es su original; sin él, lo instalado es de Adobe
        FileKind::Splash(_) if f.name() == ICON_INDEX => crate::splash::index_moved(a) && crate::splash::same_index(a, b),
        FileKind::Splash(_) if b.starts_with(b"MZ") => same_text(a, b) && crate::splash::is_ours(a),
        // el paquete de Photoshop, con el nuestro al final (o en su hueco, como hacía la primera versión)
        FileKind::Splash(_) if f.name().ends_with(".dat") => (a.starts_with(b) || a.len() == b.len()) && crate::splash::is_ours(a),
        FileKind::Splash(_) => crate::splash::is_ours(a),
    }
}

fn is_pristine(f: FileKind, b: &[u8]) -> bool {
    match f {
        FileKind::Dvaui => Dvaui::open(b).is_ok(),
        FileKind::AeLib => AeLib::open(b).is_ok_and(|a| a.looks_original(b)),
        // estilos de la Home: si no es lo último que escribió AeTint, es el de Adobe
        FileKind::Home(_) | FileKind::HostCss => true,
        FileKind::Owl => crate::photoshop::Owl::open(b).is_ok_and(|o| o.looks_original()),
        FileKind::UiColors => crate::photoshop::is_ui_colors(b),
        FileKind::Splash(_) if f.name() == ICON_INDEX => crate::splash::is_index(b) && !crate::splash::index_moved(b),
        FileKind::Splash(_) => !crate::splash::slots(b).is_empty() && !crate::splash::is_ours(b),
    }
}

/// El original de un archivo: la copia guardada si lo instalado es un tema nuestro; si no, lo instalado
/// (y se guarda como copia). Si lo instalado tiene un tema de otro programa, se busca su original.
pub fn original(t: &Target, f: FileKind, st: &State) -> Result<Vec<u8>, String> {
    let path = t.file(f);
    let cur = fs::read(&path).map_err(|e| tr!("couldn't read {}: {}", "no se pudo leer {}: {}", path.display(), e))?;
    let bk = backup_path(t, f);
    let cur_sha = sha(&cur);
    if st.written.get(&key(t, f)) == Some(&cur_sha) {
        if let Ok(b) = fs::read(&bk) {
            return Ok(b);
        }
        return Err(tr!("{} has an AeTint theme but its original backup is missing", "{} tiene un tema de AeTint pero falta la copia original", t.name(f)));
    }
    // Si lo instalado es la copia guardada con otros colores, es un tema (nuestro o de otro programa, aunque sus
    // grises parezcan los de Adobe): se conserva la copia. Solo una actualización de Adobe (otro contenido, otro
    // código) cuenta como original nuevo.
    if let Ok(b) = fs::read(&bk) {
        if same_build(f, &cur, &b) {
            return Ok(b);
        }
    }
    if is_pristine(f, &cur) {
        if fs::read(&bk).map(|b| sha(&b) != cur_sha).unwrap_or(true) {
            fs::create_dir_all(bk.parent().unwrap()).map_err(|e| e.to_string())?;
            fs::write(&bk, &cur).map_err(|e| tr!("couldn't save the original backup: {}", "no se pudo guardar la copia original: {}", e))?;
        }
        return Ok(cur);
    }
    // Tema de otro programa: nuestra copia, o el original que guardó Nothi Theme.
    let mut cands = vec![bk.clone()];
    if let Some(la) = std::env::var_os("LOCALAPPDATA") {
        cands.push(PathBuf::from(la).join("NothiTheme").join("Originals").join(&t.id).join(f.name()));
    }
    for c in cands {
        if let Ok(b) = fs::read(&c) {
            if b.len() == cur.len() && is_pristine(f, &b) {
                if c != bk {
                    fs::create_dir_all(bk.parent().unwrap()).map_err(|e| e.to_string())?;
                    fs::write(&bk, &b).map_err(|e| e.to_string())?;
                }
                return Ok(b);
            }
        }
    }
    if f == FileKind::AeLib && AeLib::open(&cur).is_ok() {
        // Colores de AE ya cambiados por otra herramienta y sin original a mano: se parte de lo que hay.
        fs::create_dir_all(bk.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::write(&bk, &cur).map_err(|e| e.to_string())?;
        return Ok(cur);
    }
    Err(format!(
        "{} de {} ya tiene un tema de otro programa y no hay original guardado. Restáuralo con ese programa primero.",
        t.name(f),
        t.label
    ))
}

fn running(app: App) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("tasklist")
            .args(["/FI", &format!("IMAGENAME eq {}", app.exe()), "/NH", "/FO", "CSV"])
            .creation_flags(0x0800_0000)
            .output();
        if let Ok(o) = out {
            return String::from_utf8_lossy(&o.stdout).to_lowercase().contains(&app.exe().to_lowercase());
        }
    }
    false
}

/// El primero de los programas de estas instalaciones que está abierto.
fn open_app<'a>(targets: impl Iterator<Item = &'a Target>) -> Option<&'static str> {
    let mut apps: Vec<App> = targets.map(|t| t.app).collect();
    apps.dedup();
    apps.into_iter().find(|a| running(*a)).map(App::name)
}

/// Versión de un ejecutable ("26.5.3.7") sin leerlo entero.
pub fn exe_version(p: &Path) -> Option<String> {
    #[cfg(windows)]
    unsafe {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO};
        let w: Vec<u16> = p.as_os_str().encode_wide().chain(Some(0)).collect();
        let size = GetFileVersionInfoSizeW(w.as_ptr(), std::ptr::null_mut());
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        let (mut at, mut len) = (std::ptr::null_mut(), 0u32);
        if GetFileVersionInfoW(w.as_ptr(), 0, size, data.as_mut_ptr() as *mut _) == 0 || VerQueryValueW(data.as_ptr() as *const _, [92u16, 0].as_ptr(), &mut at, &mut len) == 0 || at.is_null() {
            return None;
        }
        let v = &*(at as *const VS_FIXEDFILEINFO);
        return Some(format!("{}.{}.{}.{}", v.dwFileVersionMS >> 16, v.dwFileVersionMS & 0xffff, v.dwFileVersionLS >> 16, v.dwFileVersionLS & 0xffff));
    }
    #[cfg(not(windows))]
    None
}

/// Espacio libre en el disco de una carpeta.
fn free_space(dir: &Path) -> Option<u64> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let w: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut free = 0u64;
        let ok = unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(w.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
        return (ok != 0).then_some(free);
    }
    #[cfg(not(windows))]
    None
}

/// Premiere pesa: antes de empezar se mira que quepan la copia del original y la que se prepara para escribir.
fn check_space(targets: &[&Target]) -> Result<(), String> {
    let need: u64 = targets
        .iter()
        .filter(|t| t.app == App::Premiere)
        .map(|t| file_stamp(&t.file(FileKind::Dvaui)).map_or(0, |s| s.0) + t.big_backup().unwrap_or(0))
        .sum();
    if need == 0 {
        return Ok(());
    }
    let _ = fs::create_dir_all(data_dir());
    match free_space(&data_dir()) {
        Some(free) if free < need + 200_000_000 => {
            Err(tr!("Premiere Pro needs {} MB of free space for its backup.", "Premiere Pro necesita {} MB libres para su copia de seguridad.", (need + 200_000_000) / 1_000_000))
        }
        _ => Ok(()),
    }
}

/// Desarrollo: abre los DLL de una carpeta y prueba a aplicarles la paleta, contando qué encuentra.
pub fn probe(dir: &Path, cfg: &Config) {
    if std::env::var_os("AETINT_PROBE_RES").is_some() {
        for f in ["dvaui.dll", "AfterFXLib.dll"] {
            if let Ok(b) = std::fs::read(dir.join(f)) {
                if let Ok(p) = crate::pe::Pe::parse(&b) {
                    for r in p.resources(&b) {
                        let t = r.path.first().map(|k| k.to_string()).unwrap_or_default();
                        if !matches!(t.as_str(), "JSON" | "CSS" | "XML" | "PNG") { continue; }
                        let path: Vec<String> = r.path.iter().map(|k| k.to_string()).collect();
                        println!("  {f} res {} {} bytes @{:#x}", path.join("/"), r.size, r.off);
                    }
                }
            }
        }
    }
    let (Ok(pal), Ok(lpal)) = (cfg.palette.resolve(), cfg.light.resolve()) else { return };
    match std::fs::read(dir.join("dvaui.dll")) {
        Err(e) => println!("  dvaui.dll: {e}"),
        Ok(b) => match Dvaui::open(&b) {
            Err(e) => println!("  dvaui.dll: {e}"),
            Ok(d) => {
                let count = |k: Kind| d.tables.iter().filter(|t| t.kind == k).count();
                for k in [Kind::Darkest, Kind::Dark, Kind::Light] {
                    if let Some(t) = d.tone_for(&b, k) {
                        println!("  tone {k:?}: base {:.0} raised {:.0} panel {:.0} frame {:?}", t.base * 255.0, t.raised * 255.0, t.panel * 255.0, t.frame.map(|f| (f * 255.0).round()));
                    }
                }
                println!("  legacy {}", d.legacy.is_some());
                println!("  dvaui.dll {}: {} tokens, tables darkest {} dark {} light {}, dna {}, css {}", d.version, d.names.len(), count(Kind::Darkest), count(Kind::Dark), count(Kind::Light), d.dna.is_some(), d.css.len());
                match d.apply(&b, &pal, Some(&lpal)) {
                    Ok(n) => { if let Some(o) = std::env::var_os("AETINT_PROBE_OUT") { let _ = std::fs::write(Path::new(&o).join(format!("dvaui-{}.dll", d.version)), &n); } println!("  dvaui apply ok, {} bytes changed, reopen: {:?}", n.iter().zip(&b).filter(|(x, y)| x != y).count(), Dvaui::open(&n).err()) }
                    Err(e) => println!("  dvaui apply: {e}"),
                }
                match std::fs::read(dir.join("AfterFXLib.dll")) {
                    Err(e) => println!("  AfterFXLib.dll: {e}"),
                    Ok(a) => match AeLib::open(&a) {
                        Err(e) => println!("  AfterFXLib.dll: {e}"),
                        Ok(l) => {
                            let blocks = l.json(&a).map(|v| v.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()).unwrap_or_default());
                            println!("  AfterFXLib.dll {}: blocks {:?}, original {}, xml {}", l.version, blocks, l.looks_original(&a), l.xml.len());
                            let mut bl = Vec::new();
                            for (name, k) in [("darkest", Kind::Darkest), ("dark", Kind::Dark)] {
                                if let Some(t) = d.tone_for(&b, k) {
                                    bl.push((name, t, &pal));
                                }
                            }
                            if let Some(t) = d.tone_for(&b, Kind::Light) {
                                bl.push(("light", t, &lpal));
                            }
                            match l.apply(&a, &bl, &cfg.overrides) {
                                Ok(mut n) => {
                                    println!("  aelib apply ok, {} bytes changed", n.iter().zip(&a).filter(|(x, y)| x != y).count());
                                    // AETINT_PROBE_SPLASH=<imagen>: prueba la pantalla de inicio y comprueba que cada PNG se lee
                                    if let Some(img) = std::env::var_os("AETINT_PROBE_SPLASH") {
                                        let res = crate::pe::Pe::parse(&a).map(|p| p.resources(&a)).unwrap_or_default();
                                        match crate::splash::load(Path::new(&img)).and_then(|im| crate::splash::apply(&mut n, &res, &im, &pal, cfg.style(), cfg.splash_focus)) {
                                            Ok(k) => {
                                                println!("  splash: {k} images written, size {} (same: {})", n.len(), n.len() == a.len());
                                                for r in res.iter().filter(|r| crate::splash::NAMES.iter().any(|nm| r.is("PNG", nm))) {
                                                    let ok = image::load_from_memory(&n[r.off..r.off + r.size]).map(|i| format!("{}x{}", i.width(), i.height()));
                                                    println!("    {:?} {} bytes: {:?}", r.path.get(1).map(|k| k.to_string()), r.size, ok);
                                                    if let Some(o) = std::env::var_os("AETINT_PROBE_OUT") {
                                                        let nm = r.path.get(1).map(|k| k.to_string()).unwrap_or_default();
                                                        let _ = std::fs::write(Path::new(&o).join(format!("{}-{nm}.png", l.version)), &n[r.off..r.off + r.size]);
                                                    }
                                                }
                                            }
                                            Err(e) => println!("  splash: {e}"),
                                        }
                                    }
                                }
                                Err(e) => println!("  aelib apply: {e}"),
                            }
                        }
                    },
                }
            }
        },
    }
}

/// Fabrica los archivos con tema de una instalación (sin escribir nada todavía).
pub fn build(t: &Target, cfg: &Config, st: &State) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    let pal = cfg.palette.resolve()?;
    let lpal = cfg.light.resolve()?;
    if t.app != App::AfterEffects {
        // Premiere y Media Encoder: todo el color está en el framework (dvaui)
        let od = original(t, FileKind::Dvaui, st)?;
        let d = Dvaui::open(&od)?;
        let tone = |k| d.tone_for(&od, k);
        let mut out = vec![(t.file(FileKind::Dvaui), d.apply(&od, &pal, Some(&lpal))?)];
        if t.app == App::Photoshop {
            use crate::photoshop::{host_css, ui_colors, Levels, Owl};
            let lv = Levels::new(&pal, &lpal, cfg.neutral_canvas, cfg.splash.is_some());
            let owl = original(t, FileKind::Owl, st)?;
            out.push((t.file(FileKind::Owl), Owl::open(&owl)?.apply(&owl, &lv)));
            out.push((t.file(FileKind::UiColors), ui_colors(&original(t, FileKind::UiColors, st)?, &lv)?));
            if t.file(FileKind::HostCss).is_file() {
                let css = original(t, FileKind::HostCss, st)?;
                out.push((t.file(FileKind::HostCss), host_css(&css, &lv).unwrap_or(css)));
            }
        }
        out.extend(build_splash(t, cfg, st, &pal)?);
        out.extend(build_home(t, st, &pal, &lpal, [tone(Kind::Darkest), tone(Kind::Dark), tone(Kind::Light)])?);
        return Ok(out);
    }
    let oa = original(t, FileKind::AeLib, st)?;
    let a = AeLib::open(&oa)?;
    // AE 2024 y anteriores (temas XML, deslizador de brillo): no hay Darkest / Dark / Light que seguir, y la mitad
    // clara del deslizador con la paleta clara quedaba rota; las dos mitades llevan la paleta oscura
    let lpal = if a.xml.is_empty() { lpal } else { pal };
    // AE 2020 17.0: su dvaui.dll no trae tabla de colores (solo iconos); todo el color está en los temas XML
    // de AfterFXLib, que se recolorean solo con la paleta. Ese dvaui.dll no se toca (ni hace falta su copia).
    let tokenless = a.xml_only() && fs::read(t.file(FileKind::Dvaui)).is_ok_and(|b| Dvaui::open(&b).is_err());
    if tokenless {
        // una copia guardada de otro build (p. ej. una 2020 posterior, que sí trae colores) no es el original de
        // este: Restaurar la escribiría encima del dvaui.dll instalado
        let bk = backup_path(t, FileKind::Dvaui);
        if fs::read(&bk).is_ok_and(|b| Dvaui::open(&b).is_ok()) {
            let _ = fs::remove_file(&bk);
        }
    }
    let od = if tokenless { Vec::new() } else { original(t, FileKind::Dvaui, st)? };
    let d = if tokenless { None } else { Some(Dvaui::open(&od)?) };
    let nd = match &d {
        Some(d) => Some(d.apply(&od, &pal, Some(&lpal))?),
        None => None,
    };
    let mut tones = Vec::new();
    let light_tone = match &d {
        Some(d) => {
            if let Some(x) = d.tone_for(&od, Kind::Darkest) {
                tones.push(("darkest", x));
            }
            if let Some(x) = d.tone_for(&od, Kind::Dark) {
                tones.push(("dark", x));
            }
            d.tone_for(&od, Kind::Light)
        }
        None => {
            tones.push(("darkest", crate::remap::ToneRef::ae_darkest()));
            Some(crate::remap::ToneRef::ae_light())
        }
    };
    let mut blocks: Vec<(&str, crate::remap::ToneRef, &crate::remap::Pal)> = tones.iter().map(|(b, x)| (*b, *x, &pal)).collect();
    if let Some(lt) = light_tone {
        blocks.push(("light", lt, &lpal));
    }
    let mut na = a.apply(&oa, &blocks, &cfg.overrides)?;
    // pantalla de inicio propia
    if let Some(img) = crate::splash::source(cfg.splash.as_deref(), &pal) {
        let img = img?;
        let img = if cfg.splash_duo { crate::splash::duotone(&img, &pal) } else { img };
        let res = crate::pe::Pe::parse(&oa)?.resources(&oa);
        crate::splash::apply(&mut na, &res, &img, &pal, cfg.style(), cfg.splash_focus)?;
        crate::pe::fix_checksum(&mut na);
    }
    let mut out = Vec::new();
    if let Some(nd) = nd {
        out.push((t.file(FileKind::Dvaui), nd));
    }
    out.push((t.file(FileKind::AeLib), na));
    let find = |n: &str| tones.iter().find(|x| x.0 == n).map(|x| x.1);
    out.extend(build_home(t, st, &pal, &lpal, [find("darkest"), find("dark"), light_tone])?);
    Ok(out)
}

/// El splash de Premiere, Media Encoder y Photoshop. Sin splash elegido no se toca nada (ni se guarda copia), salvo
/// que haya uno puesto antes: entonces vuelve el de Adobe.
fn build_splash(t: &Target, cfg: &Config, st: &State, pal: &crate::remap::Pal) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    let img = match crate::splash::source(cfg.splash.as_deref(), pal) {
        Some(i) if cfg.splash_duo => Some(crate::splash::duotone(&i?, pal)),
        i => i.transpose()?,
    };
    let one = |f: FileKind| -> Result<Option<(PathBuf, Vec<u8>)>, String> {
        let path = t.file(f);
        if !path.is_file() || (img.is_none() && !backup_path(t, f).is_file()) {
            return Ok(None);
        }
        let mut b = original(t, f, st).map_err(|e| format!("splash: {e}"))?;
        if let Some(img) = img.as_ref().filter(|_| f.name() != ICON_INDEX) {
            b = crate::splash::rebuild(&b, img, pal, cfg.style(), cfg.splash_focus)?;
        }
        Ok(Some((path, b)))
    };
    let one = &one;
    // cada archivo en su hilo: comprimir un splash a 2× tarda segundos
    let made: Vec<_> = std::thread::scope(|sc| {
        let jobs: Vec<_> = t.files().into_iter().filter(|f| matches!(f, FileKind::Splash(_))).map(|f| sc.spawn(move || one(f))).collect();
        jobs.into_iter().map(|j| j.join().unwrap_or_else(|_| Err("splash".into()))).collect()
    });
    let mut out: Vec<(PathBuf, Vec<u8>)> = made.into_iter().filter_map(Result::transpose).collect::<Result<_, _>>()?;
    // el índice de Photoshop tiene que apuntar a los splash nuevos: los tres archivos van juntos o ninguno
    if img.is_some() && t.app == App::Photoshop {
        let linked = match &out[..] {
            [low, high, index] => crate::splash::link_index(&index.1, [&low.1, &high.1]),
            _ => None,
        };
        match linked {
            Some(b) => out[2].1 = b,
            None => return Err(tr!("splash: Photoshop's icon index isn't the expected one", "splash: el índice de iconos de Photoshop no es el esperado")),
        }
    }
    out.retain(|(p, b)| fs::read(p).map_or(true, |cur| cur != *b));
    Ok(out)
}

/// Pantalla de inicio (opcional: si esta versión no la tiene, se deja como está). `tones`: darkest, dark y light.
fn build_home(t: &Target, st: &State, pal: &crate::remap::Pal, lpal: &crate::remap::Pal, tones: [Option<crate::remap::ToneRef>; 3]) -> Result<Vec<(PathBuf, Vec<u8>)>, String> {
    let [darkest, dark, light_tone] = tones;
    let dark = dark.or(darkest);
    let mut out = Vec::new();
    if let (Some(td), Some(tk)) = (darkest, dark) {
        for f in t.files().into_iter().filter(|f| matches!(f, FileKind::Home(_))) {
            let path = t.file(f);
            if !path.is_file() {
                continue;
            }
            // si algo falla aquí no se salta en silencio: el error dice qué archivo y por qué
            let o = original(t, f, st).map_err(|e| tr!("Home screen: {}", "Pantalla de inicio: {}", e))?;
            let new = crate::uxp::theme_file(&o, pal, &td, &tk, light_tone.as_ref().map(|lt| (lpal, lt))).unwrap_or(o);
            // si no se puede leer lo instalado (en uso), se intenta escribir igual y la escritura lo explica
            if fs::read(&path).map(|cur| sha(&cur) != sha(&new)).unwrap_or(true) {
                out.push((path, new));
            }
        }
    }
    Ok(out)
}

pub fn apply(targets: &[Target], cfg: &Config) -> Result<String, String> {
    apply_each(&targets.iter().map(|t| (t.clone(), cfg.clone())).collect::<Vec<_>>())
}

/// Vuelve a poner en cada versión el tema que tenía.
pub fn reapply(targets: &[Target], now: &Config) -> Result<String, String> {
    let st = load_state();
    let jobs: Vec<_> = targets.iter().filter_map(|t| Some((t.clone(), st.applied.get(&t.id)?.config(now)))).collect();
    apply_each(&jobs)
}

/// Aplica a cada versión su configuración, con un solo permiso de administrador para todas.
fn apply_each(jobs: &[(Target, Config)]) -> Result<String, String> {
    if let Some(app) = open_app(jobs.iter().map(|j| &j.0)) {
        return Err(tr!("Close {} before applying the theme.", "Cierra {} antes de aplicar el tema.", app));
    }
    check_space(&jobs.iter().map(|j| &j.0).collect::<Vec<_>>())?;
    let mut st = load_state();
    for (t, _) in jobs {
        // Premiere: sin releer 745 MB si no ha cambiado desde la última vez
        if t.app == App::Premiere && (t.untouched(&st) || !st.applied.contains_key(&t.id)) {
            continue;
        }
        let gone = t.main_files().iter().any(|f| fs::read(t.file(*f)).is_ok_and(|b| lost_theme(t, *f, &b, &st)));
        if let Some(a) = st.applied.get_mut(&t.id).filter(|a| gone && !a.lost) {
            a.lost = true;
            save_state(&st);
        }
    }
    let mut plan = Vec::new();
    for (t, cfg) in jobs {
        for (dst, bytes) in build(t, cfg, &st).map_err(|e| format!("{}: {e}", t.label))? {
            plan.push((dst, bytes));
        }
        // con los menús activados, el plugin de arranque (sin vigilante ni inyección)
        if cfg.menus {
            if let Some(aex) = loader_bytes(t) {
                let dst = aex_path(t);
                if fs::read(&dst).map(|b| b != aex).unwrap_or(true) {
                    plan.push((dst, aex));
                }
            }
        }
    }
    if jobs.iter().any(|j| j.1.menus) {
        crate::menus::deploy_dll();
    }
    write_all(&plan)?;
    for (t, _) in jobs {
        for f in t.files() {
            if let Ok(b) = fs::read(t.file(f)) {
                st.written.insert(key(t, f), sha(&b));
            }
        }
    }
    for (t, cfg) in jobs {
        if let Some((size, mtime)) = file_stamp(&t.file(FileKind::Dvaui)) {
            let splash = Some(AppliedSplash { source: cfg.splash.clone(), style: Some(cfg.style().id().to_string()), duo: cfg.splash_duo, focus: cfg.splash_focus });
            let lib_size = file_stamp(&t.stamp_file()).map_or(0, |s| s.0);
            st.applied.insert(t.id.clone(), AppliedTheme { palette: cfg.palette.clone(), light: Some(cfg.light.clone()), overrides: cfg.overrides.clone(), size, mtime, lib_size, splash, lost: false });
        }
    }
    save_state(&st);
    let names: Vec<&str> = jobs.iter().map(|j| j.0.label.as_str()).collect();
    Ok(tr!("Theme applied to {}.", "Tema aplicado en {}.", names.join(", ")))
}

pub fn restore(targets: &[Target]) -> Result<String, String> {
    if let Some(app) = open_app(targets.iter()) {
        return Err(tr!("Close {} before restoring.", "Cierra {} antes de restaurar.", app));
    }
    let mut st = load_state();
    let mut plan = Vec::new();
    for t in targets {
        for f in FileKind::all() {
            let bk = backup_path(t, f);
            let Ok(b) = fs::read(&bk) else { continue };
            let cur = fs::read(t.file(f)).unwrap_or_default();
            // Adobe lo actualizó después: lo instalado ya es un original, y más nuevo que la copia
            let newer = match f {
                FileKind::Home(_) => st.written.get(&key(t, f)).is_some_and(|w| *w != sha(&cur)) && !crate::uxp::same_but_colors(&cur, &b),
                FileKind::Splash(_) => is_pristine(f, &cur),
                _ => lost_theme(t, f, &cur, &st),
            };
            if newer {
                continue;
            }
            if sha(&cur) != sha(&b) {
                plan.push((t.file(f), b));
            }
        }
    }
    if !plan.is_empty() {
        write_all(&plan)?;
    }
    let aexs: Vec<PathBuf> = targets.iter().map(aex_path).filter(|p| p.is_file()).collect();
    if !aexs.is_empty() {
        remove_all(&aexs)?;
    }
    for t in targets {
        for f in FileKind::all() {
            st.written.remove(&key(t, f));
        }
        st.applied.remove(&t.id);
        // la copia de Premiere ocupa mucho y ya está en su sitio, comprobada byte a byte por `write_all`
        if t.app == App::Premiere {
            let _ = fs::remove_file(backup_path(t, FileKind::Dvaui));
        }
        // y las de los splash: ya están en su sitio, y las de Photoshop ocupan 80 MB
        for f in t.files().into_iter().filter(|f| matches!(f, FileKind::Splash(_))) {
            let _ = fs::remove_file(backup_path(t, f));
        }
    }
    save_state(&st);
    Ok(if plan.is_empty() && aexs.is_empty() { crate::i18n::t("The originals were already in place.", "Ya estaban los originales.") } else { crate::i18n::t("Originals restored.", "Originales restaurados.") }.into())
}

// ── escritura

fn can_write(p: &Path) -> Result<bool, String> {
    if !p.exists() {
        // archivo nuevo: se intenta crear aquí; si no hay permiso, lo hace la copia con permisos de administrador
        return match fs::OpenOptions::new().write(true).create_new(true).open(p) {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Ok(false),
            Err(e) => Err(format!("{}: {e}", p.display())),
        };
    }
    match fs::OpenOptions::new().write(true).open(p) {
        Ok(_) => Ok(true),
        Err(e) if e.raw_os_error() == Some(32) || e.raw_os_error() == Some(33) => {
            Err(tr!("{} is in use (is an Adobe app or aerender open?)", "{} está en uso (¿hay algún programa de Adobe o aerender abierto?)", p.display()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Ok(false),
        Err(e) => Err(format!("{}: {e}", p.display())),
    }
}

fn write_in_place(dst: &Path, b: &[u8]) -> std::io::Result<()> {
    // se escribe encima (no se reemplaza el archivo) para conservar sus permisos
    let mut f = fs::OpenOptions::new().write(true).create(true).truncate(true).open(dst)?;
    f.write_all(b)?;
    f.sync_all()
}

fn verify(plan: &[(PathBuf, Vec<u8>)]) -> Result<(), String> {
    for (dst, b) in plan {
        let got = fs::read(dst).map_err(|e| e.to_string())?;
        if sha(&got) != sha(b) {
            return Err(tr!("{} was not written as expected", "{} no quedó como se esperaba", dst.display()));
        }
    }
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    items: Vec<(PathBuf, PathBuf)>,
    user: String,
    /// archivos que hay que borrar (el plugin al restaurar)
    #[serde(default)]
    delete: Vec<PathBuf>,
}

fn write_all(plan: &[(PathBuf, Vec<u8>)]) -> Result<(), String> {
    let mut direct = true;
    for (dst, _) in plan {
        if !can_write(dst)? {
            direct = false;
        }
    }
    if direct {
        for (dst, b) in plan {
            write_in_place(dst, b).map_err(|e| format!("{}: {e}", dst.display()))?;
        }
        return verify(plan);
    }
    // Sin permiso: se dejan los archivos en staging y una copia de AeTint con permisos de administrador los pone
    // en su sitio y da permiso de escritura a este usuario sobre esos archivos (las próximas veces no pregunta).
    let stage = data_dir().join("staging");
    let _ = fs::remove_dir_all(&stage);
    fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
    let mut items = Vec::new();
    for (i, (dst, b)) in plan.iter().enumerate() {
        let src = stage.join(format!("{i}.bin"));
        fs::write(&src, b).map_err(|e| e.to_string())?;
        items.push((src, dst.clone()));
    }
    let user = match (std::env::var("USERDOMAIN"), std::env::var("USERNAME")) {
        (Ok(d), Ok(u)) => format!("{d}\\{u}"),
        (_, Ok(u)) => u,
        _ => String::new(),
    };
    let man = stage.join("manifest.json");
    fs::write(&man, serde_json::to_vec(&Manifest { items, user, delete: Vec::new() }).unwrap()).map_err(|e| e.to_string())?;
    run_elevated(&man)?;
    let r = verify(plan);
    let _ = fs::remove_dir_all(&stage);
    r
}

/// Borra archivos de Program Files (el plugin al restaurar), con permisos de administrador si hace falta.
fn remove_all(paths: &[PathBuf]) -> Result<(), String> {
    let mut left = Vec::new();
    for p in paths {
        if fs::remove_file(p).is_err() {
            left.push(p.clone());
        }
    }
    if left.is_empty() {
        return Ok(());
    }
    let stage = data_dir().join("staging");
    let _ = fs::remove_dir_all(&stage);
    fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
    let man = stage.join("manifest.json");
    fs::write(&man, serde_json::to_vec(&Manifest { items: Vec::new(), user: String::new(), delete: left.clone() }).unwrap()).map_err(|e| e.to_string())?;
    run_elevated(&man)?;
    let _ = fs::remove_dir_all(&stage);
    if left.iter().any(|p| p.exists()) {
        return Err(tr!("Couldn't remove {}. Is the program still open?", "No se pudo quitar {}. ¿El programa sigue abierto?", left[0].file_name().unwrap_or_default().to_string_lossy()));
    }
    Ok(())
}

/// Modo `--install <manifest>` (proceso con permisos de administrador).
pub fn run_install(manifest: &Path) -> i32 {
    let Ok(b) = fs::read(manifest) else { return 2 };
    let Ok(m) = serde_json::from_slice::<Manifest>(&b) else { return 3 };
    for p in &m.delete {
        if fs::remove_file(p).is_err() && p.exists() {
            return 6;
        }
    }
    for (src, dst) in &m.items {
        let Ok(data) = fs::read(src) else { return 4 };
        if write_in_place(dst, &data).is_err() {
            return 5;
        }
        if !m.user.is_empty() {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                let _ = std::process::Command::new("icacls")
                    .arg(dst)
                    .args(["/grant", &format!("{}:(M)", m.user)])
                    .creation_flags(0x0800_0000)
                    .status();
            }
        }
    }
    0
}

#[cfg(windows)]
fn run_elevated(manifest: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    let w = |s: &std::ffi::OsStr| s.encode_wide().chain(Some(0)).collect::<Vec<u16>>();
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let exe_w = w(exe.as_os_str());
    let args_w = w(std::ffi::OsStr::new(&format!("--install \"{}\"", manifest.display())));
    let verb = w(std::ffi::OsStr::new("runas"));
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.lpVerb = verb.as_ptr();
        info.lpFile = exe_w.as_ptr();
        info.lpParameters = args_w.as_ptr();
        info.nShow = SW_HIDE;
        if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
            return Err(crate::i18n::t("Administrator permission is needed to write to Program Files (cancelled).", "Hace falta permiso de administrador para escribir en Program Files (cancelado).").into());
        }
        let ok = WaitForSingleObject(info.hProcess, INFINITE) == WAIT_OBJECT_0;
        let mut code = 1u32;
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        if !ok || code != 0 {
            return Err(tr!("Couldn't write the files (code {}). Is the program still open?", "No se pudieron escribir los archivos (código {}). ¿El programa sigue abierto?", code));
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn run_elevated(_: &Path) -> Result<(), String> {
    Err(crate::i18n::t("no write permission", "sin permiso de escritura").into())
}

#[cfg(test)]
mod theme_file_tests {
    use super::*;

    #[test]
    fn export_then_import_roundtrip() {
        let t = SavedTheme { name: "Test theme".into(), palette: Palette::default(), light: Some(Palette::light_default()), overrides: BTreeMap::from([("time-ruler-cti-comp".to_string(), "#FF0000".to_string())]) };
        let p = std::env::temp_dir().join("aetint-roundtrip-test.aetint");
        export_theme(&t, &p).unwrap();
        let back = import_theme(&p).unwrap();
        let _ = fs::remove_file(&p);
        assert_eq!(back.name, t.name);
        assert_eq!(back.palette, t.palette);
        assert_eq!(back.light, t.light);
        assert_eq!(back.overrides, t.overrides);
    }

    #[test]
    fn rejects_files_that_arent_themes() {
        let p = std::env::temp_dir().join("aetint-not-a-theme.aetint");
        fs::write(&p, b"{\"hello\": 1}").unwrap();
        assert!(import_theme(&p).is_err());
        let _ = fs::remove_file(&p);
    }

    /// Dos versiones con temas distintos, una "actualización" y reaplicar. Con los originales de dos versiones:
    /// `LOCALAPPDATA=<carpeta vacía> AETINT_ORIGINALS=…/originals cargo test --release adobe_update -- --ignored`
    #[test]
    #[ignore]
    fn adobe_update_is_detected_and_reapplied() {
        let from = PathBuf::from(std::env::var("AETINT_ORIGINALS").unwrap());
        assert!(!data_dir().join("originals").exists(), "LOCALAPPDATA must be an empty folder");
        let root = data_dir().join("fake");
        let make = |year: &str, files: &str| {
            let support = root.join(format!("Adobe After Effects {year}")).join("Support Files");
            fs::create_dir_all(&support).unwrap();
            for f in ["dvaui.dll", "AfterFXLib.dll"] {
                fs::copy(from.join(format!("adobe-after-effects-{files}")).join(f), support.join(f)).unwrap();
            }
            Target { app: App::AfterEffects, id: format!("adobe-after-effects-{year}"), label: format!("After Effects {year}"), support, shared_home: None }
        };
        let (a, b) = (make("2026", "2026"), make("2027", "2027"));
        let read = |t: &Target, f| fs::read(t.file(f)).unwrap();
        let lost = |t: &Target| [FileKind::Dvaui, FileKind::AeLib].iter().any(|f| lost_theme(t, *f, &read(t, *f), &load_state()));

        // cada una con su tema
        let one = Config { splash: Some("aurora".into()), splash_style: Some("prism".into()), menus: false, ..Config::default() };
        let mut two = Config { menus: false, ..Config::default() };
        two.palette.panel = "#102030".into();
        two.palette.accent = "#FF8800".into();
        apply(&[a.clone()], &one).unwrap();
        apply(&[b.clone()], &two).unwrap();
        assert_eq!(load_state().applied[&a.id].palette, one.palette);
        assert_eq!(load_state().applied[&b.id].palette, two.palette);
        assert!(!lost(&a) && !lost(&b));

        // el tema de otro programa (mismo build, otros colores) no es una actualización
        let mut other = read(&a, FileKind::Dvaui);
        let sec = crate::pe::Pe::parse(&other).unwrap().sec(".rsrc").map(|s| (s.raw + s.raw_size) as usize).unwrap();
        other[sec - 1] ^= 0xff;
        let ours = read(&a, FileKind::Dvaui);
        fs::write(a.file(FileKind::Dvaui), &other).unwrap();
        assert!(!lost(&a));
        fs::write(a.file(FileKind::Dvaui), &ours).unwrap();

        // Adobe reemplaza los archivos de la primera por los de otro build
        for f in ["dvaui.dll", "AfterFXLib.dll"] {
            fs::copy(from.join("adobe-after-effects-2027").join(f), a.support.join(f)).unwrap();
        }
        assert!(lost(&a) && !lost(&b));
        let size = load_state().applied[&a.id].lib_size;
        assert_ne!(size, read(&a, FileKind::AeLib).len() as u64);

        // si no se puede terminar (AE abierto, permiso cancelado…) se sigue ofreciendo
        let broken = Target { app: App::AfterEffects, id: "broken".into(), label: "Broken".into(), support: root.join("nothing"), shared_home: None };
        let mut st = load_state();
        st.applied.insert(broken.id.clone(), st.applied[&b.id].clone());
        save_state(&st);
        assert!(reapply(&[a.clone(), broken], &two).is_err());
        assert!(lost(&a) && !lost(&b));

        // reaplicar pone SU tema y SU splash, no lo que se esté editando, y sin tocar la otra
        let before = sha(&read(&b, FileKind::AeLib));
        reapply(&[a.clone()], &two).unwrap();
        let st = load_state();
        assert!(!lost(&a));
        assert_eq!(st.applied[&a.id].palette, one.palette);
        assert_eq!(st.applied[&a.id].splash.as_ref().unwrap().style.as_deref(), Some("prism"));
        assert_eq!(st.applied[&a.id].lib_size, read(&a, FileKind::AeLib).len() as u64);
        assert_eq!(before, sha(&read(&b, FileKind::AeLib)));
        // y es lo mismo que aplicarlo de cero sobre el build nuevo
        let again: Vec<String> = build(&a, &one, &st).unwrap().iter().map(|x| sha(&x.1)).collect();
        assert_eq!(again, [FileKind::Dvaui, FileKind::AeLib].map(|f| sha(&read(&a, f))));

        // los menús llevan un juego por versión
        crate::menus::write_colors(&Config { menus: true, ..Config::default() }).unwrap();
        let m: serde_json::Value = serde_json::from_slice(&fs::read(data_dir().join("menu.json")).unwrap()).unwrap();
        assert_eq!(m["versions"][&b.id]["popup"], "#102030");
        assert_eq!(m["versions"][&a.id]["popup"], one.palette.panel);

        // restaurar deja los archivos del build nuevo, no los de antes de la actualización
        restore(&[a.clone(), b.clone()]).unwrap();
        assert_eq!(sha(&read(&a, FileKind::AeLib)), sha(&fs::read(from.join("adobe-after-effects-2027/AfterFXLib.dll")).unwrap()));
        assert!(!load_state().applied.contains_key(&a.id) && !load_state().applied.contains_key(&b.id));
    }

    /// Un state.json de una versión anterior de AeTint se sigue leyendo.
    #[test]
    fn old_state_still_loads() {
        let p = serde_json::to_string(&Palette::default()).unwrap();
        let st: State = serde_json::from_str(&format!("{{\"written\":{{}},\"applied\":{{\"x\":{{\"palette\":{p},\"size\":1,\"mtime\":2}}}}}}")).unwrap();
        let now = Config { splash: Some("waves".into()), ..Config::default() };
        assert_eq!(st.applied["x"].lib_size, 0);
        assert_eq!(st.applied["x"].config(&now).splash.as_deref(), Some("waves"));
    }

    /// Aplicar y restaurar en copias de Premiere Pro y Media Encoder (`ProgramW6432` = carpeta con las copias,
    /// `LOCALAPPDATA` = carpeta vacía). Con AETINT_KEEP deja el tema puesto.
    #[test]
    #[ignore]
    fn other_apps() {
        // con AETINT_UPGRADE se parte de un tema ya puesto (con otra versión de AeTint) y sus copias
        let upgrade = std::env::var_os("AETINT_UPGRADE").is_some();
        assert!(upgrade || !data_dir().join("state.json").exists(), "LOCALAPPDATA no está vacía");
        let fake = std::env::var("ProgramW6432").unwrap().replace('/', "\\");
        let ts: Vec<Target> = find_targets().into_iter().filter(|t| t.app != App::AfterEffects && t.support.starts_with(&fake)).collect();
        assert!(!ts.is_empty());
        let hashes = || -> Vec<String> { ts.iter().flat_map(|t| t.files().into_iter().filter_map(|f| fs::read(t.file(f)).ok()).map(|b| sha(&b))).collect() };
        let before = if upgrade {
            ts.iter().flat_map(|t| t.files().into_iter().filter(|f| t.file(*f).is_file()).map(|f| sha(&original(t, f, &load_state()).unwrap()))).collect()
        } else {
            hashes()
        };
        let cfg = Config { neutral_canvas: std::env::var_os("AETINT_NEUTRAL").is_some(), splash: std::env::var("AETINT_SPLASH").ok(), splash_style: std::env::var("AETINT_STYLE").ok(), ..Config::default() };
        println!("{}", apply(&ts, &cfg).unwrap());
        let themed = hashes();
        assert!(before.iter().zip(&themed).filter(|(a, b)| a != b).count() > ts.len());
        for t in &ts {
            assert!(aex_path(t).is_file());
            assert!(matches!(installed_theme(t), Installed::Ours(_)));
        }
        // otra vez: se parte del original, así que sale idéntico
        apply(&ts, &cfg).unwrap();
        assert_eq!(hashes(), themed);
        if std::env::var_os("AETINT_KEEP").is_some() {
            crate::menus::write_colors(&cfg).unwrap();
            return;
        }
        // sin splash: vuelve el de Adobe y el resto del tema se queda
        if cfg.splash.is_some() {
            let splashes = || -> Vec<String> { ts.iter().flat_map(|t| t.files().into_iter().filter(|f| matches!(f, FileKind::Splash(_))).map(|f| sha(&fs::read(t.file(f)).unwrap()))).collect() };
            let ours = splashes();
            apply(&ts, &Config { splash: None, ..cfg.clone() }).unwrap();
            assert!(ours.iter().zip(splashes()).all(|(a, b)| *a != b && before.contains(&b)));
            assert_ne!(hashes(), before);
            apply(&ts, &cfg).unwrap();
            assert_eq!(hashes(), themed);
        }
        println!("{}", restore(&ts).unwrap());
        assert_eq!(hashes(), before);
        for t in &ts {
            assert!(!aex_path(t).exists());
        }
    }
}
