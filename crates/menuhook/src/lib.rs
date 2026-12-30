//! aetint_menu.dll — se carga dentro de After Effects y pinta con la paleta de AeTint lo que dibuja Windows:
//!   · la barra de menú (File, Edit, …): mensajes no documentados WM_UAHDRAWMENU / WM_UAHDRAWMENUITEM,
//!     los mismos que usa el modo oscuro de Notepad++;
//!   · los menús desplegables: se intercepta el dibujo de la clase "Menu" del tema de Windows
//!     (DrawThemeBackground / DrawThemeText / DrawThemeTextEx);
//!   · la barra de título: DwmSetWindowAttribute (colores de título, texto y borde, Windows 11).
//! Los colores se leen de %LOCALAPPDATA%\AeTint\menu.json y se recargan en vivo si el archivo cambia.
//! No modifica ningún archivo de Adobe.

#![allow(clippy::missing_safety_doc)]

use retour::RawDetour;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::{Duration, SystemTime};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::{DisableThreadLibraryCalls, GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::SystemServices::DLL_PROCESS_ATTACH;
use windows_sys::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODT_MENU, ODS_CHECKED, ODS_DISABLED, ODS_GRAYED, ODS_HOTLIGHT, ODS_INACTIVE, ODS_NOACCEL, ODS_SELECTED};
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, SystemParametersInfoForDpi};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

mod glass;
mod icons;
mod titlebar;

// ── colores

#[derive(Deserialize, Clone)]
struct Config {
    #[serde(default = "yes")]
    enabled: bool,
    /// fondo de vidrio en los menús (experimental)
    #[serde(default)]
    glass: bool,
    /// un icono en cada opción
    #[serde(default)]
    icons: bool,
    /// barra de título propia: de vidrio o plana
    #[serde(default)]
    glass_title: bool,
    #[serde(default)]
    flat_title: bool,
    /// acento del tema, para la opción señalada con vidrio
    #[serde(default)]
    accent: Option<String>,
    bar: String,
    bar_hover: String,
    text: String,
    text_disabled: String,
    #[serde(default)]
    text_hover: Option<String>,
    popup: String,
    popup_hover: String,
    border: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    title_text: Option<String>,
    /// colores para el brillo claro de AE (Light)
    #[serde(default)]
    light: Option<Box<Config>>,
    /// los de cada versión de AE con tema propio ("adobe-after-effects-2026")
    #[serde(default)]
    versions: std::collections::HashMap<String, Config>,
}
fn yes() -> bool {
    true
}

#[derive(Clone, Copy)]
struct Colors {
    enabled: bool,
    glass: bool,
    icons: bool,
    glass_title: bool,
    flat_title: bool,
    accent: u32,
    bar: u32,
    bar_hover: u32,
    text: u32,
    text_disabled: u32,
    text_hover: u32,
    popup: u32,
    popup_hover: u32,
    border: u32,
    title: Option<u32>,
    title_text: Option<u32>,
}

fn colorref(h: &str) -> Option<u32> {
    let h = h.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(h, 16).ok()?;
    let (r, g, b) = ((n >> 16) & 255, (n >> 8) & 255, n & 255);
    Some(r | (g << 8) | (b << 16))
}

impl Colors {
    fn from(c: &Config) -> Option<Colors> {
        Some(Colors {
            enabled: c.enabled,
            glass: c.glass,
            icons: c.icons,
            glass_title: c.glass_title,
            flat_title: c.flat_title,
            accent: colorref(c.accent.as_deref().unwrap_or(&c.popup_hover))?,
            bar: colorref(&c.bar)?,
            bar_hover: colorref(&c.bar_hover)?,
            text: colorref(&c.text)?,
            text_disabled: colorref(&c.text_disabled)?,
            text_hover: c.text_hover.as_deref().and_then(colorref).unwrap_or(colorref(&c.text)?),
            popup: colorref(&c.popup)?,
            popup_hover: colorref(&c.popup_hover)?,
            border: colorref(&c.border)?,
            title: c.title.as_deref().and_then(colorref),
            title_text: c.title_text.as_deref().and_then(colorref),
        })
    }
}

/// (colores oscuros, colores claros)
static COLORS: RwLock<Option<(Colors, Option<Colors>)>> = RwLock::new(None);

/// Los colores del menú oscuro de Windows 11 (para opciones owner-draw cuando no hay tema).
fn native_colors() -> Colors {
    let c = |h: &str| colorref(h).unwrap_or(0);
    Colors {
        enabled: true,
        glass: false,
        icons: false,
        glass_title: false,
        flat_title: false,
        accent: c("#4C4C4C"),
        bar: c("#202020"),
        bar_hover: c("#2D2D2D"),
        text: c("#FFFFFF"),
        text_disabled: c("#6D6D6D"),
        text_hover: c("#FFFFFF"),
        popup: c("#2C2C2C"),
        popup_hover: c("#414141"),
        border: c("#3E3E3E"),
        title: None,
        title_text: None,
    }
}
/// After Effects está en su brillo claro (Light)
static LIGHT_MODE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn colors() -> Option<Colors> {
    let (dark, light) = COLORS.read().ok().and_then(|c| *c)?;
    if !dark.enabled {
        return None;
    }
    if LIGHT_MODE.load(std::sync::atomic::Ordering::Relaxed) {
        if let Some(l) = light {
            return Some(l);
        }
    }
    Some(dark)
}

/// El brillo cambió desde el hilo de la interfaz: el hilo de trabajo repinta títulos y menús.
static LIGHT_CHANGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Mensaje vacío que manda el hilo de trabajo a las ventanas del programa: al recibirlo, en su propio hilo, se le pregunta
/// el brillo (sus funciones no son para otros hilos).
const ASK_LIGHT: usize = 0xAE71;

/// ¿Interfaz clara? Se lo dicen las propias funciones de Adobe: Media Encoder (dvaui.dll) y Photoshop (AdobeOwl.dll) no
/// guardan el brillo en disco hasta que se cierran. Premiere lleva dvaui dentro de su .exe y no hay a quién preguntar:
/// se queda con los colores oscuros.
unsafe fn ask_light() -> Option<bool> {
    let find = |dll: &str, name: &std::ffi::CStr| {
        let m = GetModuleHandleW(wide(dll).as_ptr());
        if m.is_null() { None } else { GetProcAddress(m, name.as_ptr() as *const u8) }
    };
    if is_photoshop() {
        type Get = unsafe extern "C" fn() -> f32;
        let get: Get = std::mem::transmute(find("AdobeOwl.dll", c"OWLThemeGetUIBrightness")?);
        let v = get();
        return (v >= 0.0).then_some(v > 0.5); // −1: aún no hay tema
    }
    type Provider = unsafe extern "C" fn() -> *const c_void;
    type IsLight = unsafe extern "C" fn(*const c_void) -> bool;
    let provider: Provider = std::mem::transmute(find("dvaui.dll", c"?GetDefaultThemeProvider@ui@dvaui@@YAPEBVThemeProvider@12@XZ")?);
    let light: IsLight = std::mem::transmute(find("dvaui.dll", c"?GetIsLightTheme@utilities@skins@dvaui@@YA_NPEBVThemeProvider@ui@3@@Z")?);
    let p = provider();
    (!p.is_null()).then(|| light(p))
}

/// Archivo de preferencias de la versión de AE que está corriendo:
/// %APPDATA%\Adobe\After Effects\<mayor>.<menor>\Adobe After Effects <mayor>.<menor> Prefs-indep-general.txt
fn ae_prefs_path() -> Option<std::path::PathBuf> {
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO};
    unsafe {
        let mut buf = [0u16; 1024];
        let n = windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW(std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32) as usize;
        let exe = &buf[..=n.min(buf.len() - 1)];
        let size = GetFileVersionInfoSizeW(exe.as_ptr(), std::ptr::null_mut());
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        if GetFileVersionInfoW(exe.as_ptr(), 0, size, data.as_mut_ptr() as *mut c_void) == 0 {
            return None;
        }
        let mut p: *mut c_void = std::ptr::null_mut();
        let mut len = 0u32;
        if VerQueryValueW(data.as_ptr() as *const c_void, wide("\\").as_ptr(), &mut p, &mut len) == 0 || p.is_null() {
            return None;
        }
        let fi = &*(p as *const VS_FIXEDFILEINFO);
        let ver = format!("{}.{}", fi.dwFileVersionMS >> 16, fi.dwFileVersionMS & 0xffff);
        let appdata = std::env::var_os("APPDATA")?;
        Some(std::path::PathBuf::from(appdata).join("Adobe").join("After Effects").join(&ver).join(format!("Adobe After Effects {ver} Prefs-indep-general.txt")))
    }
}

/// Brillo de la interfaz que eligió el usuario en AE (0 Darkest … 1 Light).
fn ae_brightness(p: &std::path::Path) -> Option<f32> {
    let s = std::fs::read_to_string(p).ok()?;
    let line = s.lines().find(|l| l.contains("User Interface Brightness"))?;
    let v = line.rsplit('=').next()?.trim().trim_matches('"');
    v.parse().ok()
}

/// Cambia de juego de colores cuando AE cambia de brillo; devuelve true si cambió.
fn set_light_mode(light: bool) -> bool {
    let was = LIGHT_MODE.swap(light, std::sync::atomic::Ordering::Relaxed);
    if was != light {
        log(&format!("brillo: {}", if light { "claro" } else { "oscuro" }));
    }
    was != light
}

fn config_path() -> std::path::PathBuf {
    let base = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_default();
    base.join("AeTint").join("menu.json")
}

// ── utilidades GDI

unsafe fn fill(hdc: HDC, rc: &RECT, c: u32) {
    let b = CreateSolidBrush(c);
    FillRect(hdc, rc, b);
    DeleteObject(b as HGDIOBJ);
}

/// Fondo de un menú desplegable: liso o de vidrio. `menu`: el menú, si se sabe (si no, 0).
unsafe fn fill_popup(hdc: HDC, rc: &RECT, c: &Colors, menu: isize) {
    if !c.glass || !glass::fill(hdc, rc, menu) {
        fill(hdc, rc, c.popup);
    }
}

/// La opción señalada.
unsafe fn fill_hover(hdc: HDC, rc: &RECT, c: &Colors, menu: isize, dpi: i32) {
    if !c.glass || !glass::hover(hdc, rc, menu, c, dpi as f32 / 96.0) {
        fill(hdc, rc, c.popup_hover);
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Fuente del menú para el DPI de la ventana (cacheada por DPI).
unsafe fn menu_font(hwnd: HWND) -> HFONT {
    static FONTS: Mutex<Vec<(u32, isize)>> = Mutex::new(Vec::new());
    let dpi = GetDpiForWindow(hwnd).max(96);
    let mut f = FONTS.lock().unwrap();
    if let Some((_, h)) = f.iter().find(|(d, _)| *d == dpi) {
        return *h as HFONT;
    }
    let mut ncm: NONCLIENTMETRICSW = std::mem::zeroed();
    ncm.cbSize = std::mem::size_of::<NONCLIENTMETRICSW>() as u32;
    SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS, ncm.cbSize, &mut ncm as *mut _ as *mut c_void, 0, dpi);
    let h = CreateFontIndirectW(&ncm.lfMenuFont);
    f.push((dpi, h as isize));
    h
}

// ── barra de menú (UAH)

const WM_UAHDRAWMENU: u32 = 0x0091;
const WM_UAHDRAWMENUITEM: u32 = 0x0092;

#[repr(C)]
struct UahMenu {
    hmenu: HMENU,
    hdc: HDC,
    flags: u32,
}

#[repr(C)]
struct UahMenuItem {
    position: i32,
    metrics: [u32; 8],
    flags: u32,
}

#[repr(C)]
struct UahDrawMenuItem {
    dis: DRAWITEMSTRUCT,
    um: UahMenu,
    umi: UahMenuItem,
}

static OLD_PROCS: Mutex<Option<HashMap<isize, isize>>> = Mutex::new(None);
static TOP_PROCS: Mutex<Option<HashMap<isize, isize>>> = Mutex::new(None);

fn old_proc(hwnd: HWND) -> Option<isize> {
    OLD_PROCS.lock().ok()?.as_ref()?.get(&(hwnd as isize)).copied()
}

/// La barra de menú en coordenadas de ventana.
unsafe fn bar_rect(hwnd: HWND) -> Option<RECT> {
    let mut mbi: MENUBARINFO = std::mem::zeroed();
    mbi.cbSize = std::mem::size_of::<MENUBARINFO>() as u32;
    if GetMenuBarInfo(hwnd, OBJID_MENU, 0, &mut mbi) == 0 {
        return None;
    }
    let mut wr: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut wr);
    let mut r = mbi.rcBar;
    r.left -= wr.left;
    r.right -= wr.left;
    r.top -= wr.top;
    r.bottom -= wr.top;
    Some(r)
}

/// Fondo de la barra de menús: liso, o de vidrio con la barra de título de vidrio (entonces devuelve su tono).
unsafe fn fill_bar(hwnd: HWND, hdc: HDC, r: &RECT, c: &Colors) -> Option<Vec<[f32; 3]>> {
    let tone = titlebar::fill_bar(hwnd, hdc, r, c);
    if tone.is_none() {
        fill(hdc, r, c.bar);
    }
    tone
}

/// La línea de 1 px que Windows deja debajo de la barra de menú (clara en modo claro).
unsafe fn paint_bar_line(hwnd: HWND, c: &Colors) {
    let Some(mut r) = bar_rect(hwnd) else { return };
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut cr);
    let mut wr: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut wr);
    let mut pt = POINT { x: 0, y: 0 };
    ClientToScreen(hwnd, &mut pt);
    let client_top = pt.y - wr.top;
    r.top = r.bottom;
    r.bottom = client_top.max(r.top + 1);
    let hdc = GetWindowDC(hwnd);
    fill_bar(hwnd, hdc, &r, c);
    ReleaseDC(hwnd, hdc);
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match old_proc(hwnd) {
        Some(old) => {
            if let Some(r) = titlebar::before(hwnd, msg, wp, lp) {
                return r;
            }
            let r = handle(hwnd, msg, wp, lp, old, &OLD_PROCS);
            titlebar::after(hwnd, msg, wp);
            r
        }
        None => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// Segundo nivel, para ventanas que cambian su procedimiento después de que pusiéramos el nuestro (Premiere y Media
/// Encoder). Es otra función con su propia tabla: aunque el procedimiento nuevo llame a `wndproc`, no hay bucle.
unsafe extern "system" fn wndproc_top(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let old = TOP_PROCS.lock().ok().and_then(|g| g.as_ref()?.get(&(hwnd as isize)).copied());
    match old {
        Some(old) => handle(hwnd, msg, wp, lp, old, &TOP_PROCS),
        None => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn handle(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM, old: isize, procs: &Mutex<Option<HashMap<isize, isize>>>) -> LRESULT {
    let call_old = |m, w, l| CallWindowProcW(Some(std::mem::transmute::<isize, WndProcFn>(old)), hwnd, m, w, l);
    let Some(c) = colors() else {
        // pintado desactivado (o tema original de AE) con AE abierto: las opciones que ya pasamos a owner-draw
        // se siguen dibujando, con los colores del menú oscuro de Windows, hasta reiniciar AE
        match msg {
            WM_MEASUREITEM => {
                let mis = &mut *(lp as *mut MEASUREITEMSTRUCT);
                if let Some(it) = od_item(mis.itemID, mis.itemData).filter(|_| mis.CtlType == ODT_MENU) {
                    od_measure(hwnd, mis, it);
                    return 1;
                }
            }
            WM_DRAWITEM => {
                let d = &*(lp as *const DRAWITEMSTRUCT);
                if let Some(it) = od_item(d.itemID, d.itemData).filter(|_| d.CtlType == ODT_MENU) {
                    od_draw(hwnd, d, it, &native_colors());
                    return 1;
                }
            }
            _ => {}
        }
        return call_old(msg, wp, lp);
    };
    match msg {
        WM_UAHDRAWMENU => {
            log("UAHDRAWMENU");
            let um = &*(lp as *const UahMenu);
            if let Some(r) = bar_rect(hwnd) {
                fill_bar(hwnd, um.hdc, &r, &c);
            }
            1
        }
        WM_UAHDRAWMENUITEM => {
            let it = &*(lp as *const UahDrawMenuItem);
            let dis = &it.dis;
            let st = dis.itemState;
            let hot = st & (ODS_HOTLIGHT | ODS_SELECTED) != 0;
            let disabled = st & (ODS_GRAYED | ODS_DISABLED | ODS_INACTIVE) != 0;
            let tone = fill_bar(hwnd, dis.hDC, &dis.rcItem, &c);
            if hot && (c.glass || tone.is_some()) {
                glass::bar_item(dis.hDC, &dis.rcItem, &c, GetDpiForWindow(hwnd).max(96) as f32 / 96.0, tone);
            } else if hot {
                fill(dis.hDC, &dis.rcItem, c.bar_hover);
            }

            let mut buf = [0u16; 256];
            let mut mii: MENUITEMINFOW = std::mem::zeroed();
            mii.cbSize = std::mem::size_of::<MENUITEMINFOW>() as u32;
            mii.fMask = MIIM_STRING;
            mii.dwTypeData = buf.as_mut_ptr();
            mii.cch = buf.len() as u32 - 1;
            if GetMenuItemInfoW(it.um.hmenu, it.umi.position as u32, 1, &mut mii) != 0 {
                let old_font = SelectObject(dis.hDC, menu_font(hwnd) as HGDIOBJ);
                SetBkMode(dis.hDC, TRANSPARENT as i32);
                SetTextColor(dis.hDC, if disabled { c.text_disabled } else { c.text });
                let mut flags = DT_CENTER | DT_SINGLELINE | DT_VCENTER;
                if st & ODS_NOACCEL != 0 {
                    flags |= DT_HIDEPREFIX;
                }
                let mut rc = dis.rcItem;
                DrawTextW(dis.hDC, buf.as_ptr(), mii.cch as i32, &mut rc, flags);
                SelectObject(dis.hDC, old_font);
            }
            1
        }
        WM_INITMENUPOPUP => {
            // AE rellena y activa las opciones primero; luego, si tiene columnas, pasa a owner-draw
            let r = call_old(msg, wp, lp);
            own_menu(wp as HMENU, &c, hwnd);
            r
        }
        WM_MEASUREITEM => {
            let mis = &mut *(lp as *mut MEASUREITEMSTRUCT);
            match od_item(mis.itemID, mis.itemData) {
                Some(it) if mis.CtlType == ODT_MENU => {
                    od_measure(hwnd, mis, it);
                    if DIAG {
                        log(&format!("medir {:#x}: opción {} datos {:#x} → nuestra, {}x{}", hwnd as isize, mis.itemID, mis.itemData, mis.itemWidth, mis.itemHeight));
                    }
                    1
                }
                _ => {
                    if DIAG && mis.CtlType == ODT_MENU {
                        log(&format!("medir {:#x}: opción {} datos {:#x} → no es nuestra, la mide AE", hwnd as isize, mis.itemID, mis.itemData));
                    }
                    call_old(msg, wp, lp)
                }
            }
        }
        WM_DRAWITEM => {
            let d = &*(lp as *const DRAWITEMSTRUCT);
            if DIAG && d.CtlType == ODT_MENU {
                let r = d.rcItem;
                log(&format!("dibujar {:#x}: opción {} datos {:#x} estado {:#x} acción {:#x} rect {},{} {}x{} → {}", hwnd as isize, d.itemID, d.itemData, d.itemState, d.itemAction,
                    r.left, r.top, r.right - r.left, r.bottom - r.top, if od_item(d.itemID, d.itemData).is_some() { "nuestra" } else { "la dibuja AE" }));
            }
            match od_item(d.itemID, d.itemData) {
                Some(it) if d.CtlType == ODT_MENU => {
                    od_draw(hwnd, d, it, &c);
                    1
                }
                // opción de menú que dibuja AE (submenús con ✓): que la dibuje y luego se cambia su fondo gris
                _ if d.CtlType == ODT_MENU && is_photoshop() => photoshop_item(d, &c, |own| call_old(msg, wp, own as *const DRAWITEMSTRUCT as LPARAM)),
                _ if d.CtlType == ODT_MENU => {
                    let r = call_old(msg, wp, lp);
                    recolor_ae_item(d, &c);
                    r
                }
                _ => call_old(msg, wp, lp),
            }
        }
        // Windows también repinta la línea (gris oscuro fijo) al activar la ventana
        WM_NCPAINT | WM_NCACTIVATE | WM_ACTIVATE => {
            let r = call_old(msg, wp, lp);
            paint_bar_line(hwnd, &c);
            r
        }
        WM_NCDESTROY => {
            if let Ok(mut m) = procs.lock() {
                if let Some(m) = m.as_mut() {
                    m.remove(&(hwnd as isize));
                }
            }
            SetWindowLongPtrW(hwnd, GWLP_WNDPROC, old);
            call_old(msg, wp, lp)
        }
        _ => call_old(msg, wp, lp),
    }
}

type WndProcFn = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

/// Si el programa cambió el procedimiento de la ventana y nos dejó fuera, volver a ponerse encima (una vez).
unsafe fn subclass_top(hwnd: HWND) {
    let mut g = TOP_PROCS.lock().unwrap();
    let m = g.get_or_insert_with(HashMap::new);
    let cur = GetWindowLongPtrW(hwnd, GWLP_WNDPROC);
    if cur == 0 || cur == wndproc as *const () as usize as isize || m.contains_key(&(hwnd as isize)) {
        return;
    }
    // anotado antes de cambiarlo: el primer mensaje puede llegar en cuanto se cambia
    m.insert(hwnd as isize, cur);
    drop(g);
    SetWindowLongPtrW(hwnd, GWLP_WNDPROC, wndproc_top as *const () as usize as isize);
    log(&format!("subclass_top {:#x} old {cur:#x}", hwnd as isize));
    DrawMenuBar(hwnd);
}

unsafe fn subclass(hwnd: HWND) {
    let mut g = OLD_PROCS.lock().unwrap();
    let m = g.get_or_insert_with(HashMap::new);
    if m.contains_key(&(hwnd as isize)) {
        drop(g);
        if !is_ae() {
            subclass_top(hwnd);
        }
        return;
    }
    let old = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, wndproc as *const () as usize as isize);
    log(&format!("subclass {:#x} old {old:#x} err {}", hwnd as isize, GetLastError()));
    if old != 0 {
        m.insert(hwnd as isize, old);
    }
}

// ── opciones de los menús desplegables, pintadas por nosotros (owner-draw)
// · Si el tema del menú se abrió antes de cargar la DLL, Windows pinta las opciones por un camino interno
//   que no pasa por DrawThemeBackground: saldrían con el gris de Windows.
// · Los menús con columnas (Effect) los dibuja el kernel sin tema, con aspecto de Windows clásico.
// Por eso, al abrirse cada menú (WM_INITMENUPOPUP), sus opciones pasan a owner-draw.

const OD_MAGIC: u32 = 0xAE71_0D00;

struct OdItem {
    magic: u32,
    label: Vec<u16>,
    accel: Vec<u16>,
    sep: bool,
    sub: bool,
    /// menú al que pertenece (para la altura compacta de los menús con columnas)
    menu: isize,
    /// el icono de la opción, si están encendidos
    icon: u16,
}

/// Nombre de cada submenú, para el icono de las opciones que no tienen uno propio.
static SUB_NAMES: Mutex<Option<HashMap<isize, Vec<u16>>>> = Mutex::new(None);

/// Nombre de la opción que abre el menú `m`: el de un submenú ya visto o el de la barra.
unsafe fn menu_name(m: HMENU, hwnd: HWND) -> Vec<u16> {
    if let Some(n) = SUB_NAMES.lock().unwrap().as_ref().and_then(|g| g.get(&(m as isize))) {
        return n.clone();
    }
    let bar = GetMenu(hwnd);
    if bar.is_null() || IsMenu(bar) == 0 {
        return Vec::new();
    }
    let mut buf = [0u16; 128];
    for i in 0..GetMenuItemCount(bar).max(0) {
        if GetSubMenu(bar, i) == m {
            let n = GetMenuStringW(bar, i as u32, buf.as_mut_ptr(), buf.len() as i32, MF_BYPOSITION).max(0) as usize;
            return buf[..n].to_vec();
        }
    }
    Vec::new()
}

/// Altura de opción por menú con columnas, calculada para que cada columna quepa en la pantalla.
static COL_HEIGHT: Mutex<Option<HashMap<isize, i32>>> = Mutex::new(None);

/// AE reparte las categorías en columnas pensando en la altura clásica de Windows; con opciones más
/// altas la columna se saldría de la pantalla. Se calcula la altura que hace caber la columna más larga.
unsafe fn fit_columns(m: HMENU, hwnd: HWND) {
    let mut cols: Vec<(i32, i32)> = vec![(0, 0)]; // (opciones, separadores) por columna
    for i in 0..GetMenuItemCount(m).max(0) {
        let mut mii: MENUITEMINFOW = std::mem::zeroed();
        mii.cbSize = std::mem::size_of::<MENUITEMINFOW>() as u32;
        mii.fMask = MIIM_FTYPE;
        if GetMenuItemInfoW(m, i as u32, 1, &mut mii) == 0 {
            continue;
        }
        if mii.fType & (MFT_MENUBREAK | MFT_MENUBARBREAK) != 0 && cols.last().map(|c| c.0 + c.1 > 0).unwrap_or(false) {
            cols.push((0, 0));
        }
        let c = cols.last_mut().unwrap();
        if mii.fType & MFT_SEPARATOR != 0 {
            c.1 += 1;
        } else {
            c.0 += 1;
        }
    }
    let dpi = GetDpiForWindow(hwnd).max(96) as i32;
    let sc = |v: i32| v * dpi / 96;
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut mi);
    let avail = (mi.rcWork.bottom - mi.rcWork.top) - sc(12);
    let dc = GetDC(std::ptr::null_mut());
    let old = SelectObject(dc, menu_font(hwnd) as HGDIOBJ);
    let (_, fh) = text_size(dc, &wide("Ag")[..2]);
    SelectObject(dc, old);
    ReleaseDC(std::ptr::null_mut(), dc);
    let k = metrics(colors().as_ref());
    let normal = fh + sc(k.pad);
    let mut h = normal;
    for (n, sp) in &cols {
        if *n > 0 {
            h = h.min((avail - sp * sc(k.sep)) / n);
        }
    }
    let h = h.clamp(fh + sc(1), normal);
    log(&format!("menú {:#x}: {} columnas, opción de {h}px (normal {normal}px)", m as isize, cols.len()));
    COL_HEIGHT.lock().unwrap().get_or_insert_with(HashMap::new).insert(m as isize, h);
}

fn col_height(m: isize) -> Option<i32> {
    COL_HEIGHT.lock().ok()?.as_ref()?.get(&m).copied()
}

static OD_ITEMS: Mutex<Option<HashSet<usize>>> = Mutex::new(None);
/// Menús con columnas: además se pinta el borde de su ventana (que no tiene tema).
static OD_MENUS: Mutex<Option<HashSet<isize>>> = Mutex::new(None);
static CWP_THREADS: Mutex<Option<HashSet<u32>>> = Mutex::new(None);
static MODULE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// Opciones con datos propios de AE (dwItemData ocupado): se reconocen por (identificador, datos de AE),
/// así sus datos quedan intactos.
static OD_KEYED: Mutex<Option<HashMap<(u32, usize), usize>>> = Mutex::new(None);

/// La opción owner-draw nuestra que corresponde a un WM_MEASUREITEM / WM_DRAWITEM (por su id y sus datos).
fn od_item(id: u32, data: usize) -> Option<&'static OdItem> {
    let ptr = if data != 0 && OD_ITEMS.lock().ok()?.as_ref()?.contains(&data) {
        data
    } else {
        *OD_KEYED.lock().ok()?.as_ref()?.get(&(id, data))?
    };
    let it = unsafe { &*(ptr as *const OdItem) };
    (it.magic == OD_MAGIC).then_some(it)
}

fn is_od_menu(m: HMENU) -> bool {
    OD_MENUS.lock().ok().and_then(|g| g.as_ref().map(|s| s.contains(&(m as isize)))).unwrap_or(false)
}

unsafe fn popup_brush(c: u32) -> HBRUSH {
    static BR: Mutex<(u32, isize)> = Mutex::new((u32::MAX, 0));
    let mut g = BR.lock().unwrap();
    if g.0 != c {
        if g.1 != 0 {
            DeleteObject(g.1 as HGDIOBJ);
        }
        *g = (c, CreateSolidBrush(c) as isize);
    }
    g.1 as HBRUSH
}

unsafe fn has_columns(m: HMENU) -> bool {
    for i in 0..GetMenuItemCount(m).max(0) {
        let mut mii: MENUITEMINFOW = std::mem::zeroed();
        mii.cbSize = std::mem::size_of::<MENUITEMINFOW>() as u32;
        mii.fMask = MIIM_FTYPE;
        if GetMenuItemInfoW(m, i as u32, 1, &mut mii) != 0 && mii.fType & (MFT_MENUBREAK | MFT_MENUBARBREAK) != 0 {
            return true;
        }
    }
    false
}

unsafe fn own_menu(m: HMENU, c: &Colors, hwnd: HWND) {
    if m.is_null() || IsMenu(m) == 0 {
        return;
    }
    let cols = has_columns(m);
    if cols {
        fit_columns(m, hwnd);
        let mut mi: MENUINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MENUINFO>() as u32;
        mi.fMask = MIM_BACKGROUND;
        mi.hbrBack = popup_brush(c.popup);
        SetMenuInfo(m, &mi);
    }
    let mut n_done = 0;
    let name = menu_name(m, hwnd);
    for i in 0..GetMenuItemCount(m).max(0) {
        let mut buf = [0u16; 512];
        let mut mii: MENUITEMINFOW = std::mem::zeroed();
        mii.cbSize = std::mem::size_of::<MENUITEMINFOW>() as u32;
        mii.fMask = MIIM_FTYPE | MIIM_STRING | MIIM_SUBMENU | MIIM_DATA | MIIM_BITMAP | MIIM_ID;
        mii.dwTypeData = buf.as_mut_ptr();
        mii.cch = buf.len() as u32 - 1;
        if GetMenuItemInfoW(m, i as u32, 1, &mut mii) == 0 {
            continue;
        }
        // ya es owner-draw (nuestro o de AE), lleva icono de AE o es un bitmap: no se toca,
        // salvo la línea clásica entre columnas (MFT_MENUBARBREAK → MFT_MENUBREAK)
        if mii.fType & (MFT_OWNERDRAW | MFT_BITMAP) != 0 || !mii.hbmpItem.is_null() {
            log(&format!("menú {:#x} opción {i}: se deja (owner-draw de AE {}, bitmap {}, icono {}, datos {:#x})", m as isize,
                mii.fType & MFT_OWNERDRAW != 0, mii.fType & MFT_BITMAP != 0, !mii.hbmpItem.is_null(), mii.dwItemData));
            if mii.fType & MFT_MENUBARBREAK != 0 {
                let mut set: MENUITEMINFOW = std::mem::zeroed();
                set.cbSize = std::mem::size_of::<MENUITEMINFOW>() as u32;
                set.fMask = MIIM_FTYPE;
                set.fType = (mii.fType & !MFT_MENUBARBREAK) | MFT_MENUBREAK;
                SetMenuItemInfoW(m, i as u32, 1, &set);
            }
            continue;
        }
        let text = &buf[..(mii.cch as usize).min(buf.len())];
        let (label, accel) = match text.iter().position(|&ch| ch == b'\t' as u16) {
            Some(p) => (text[..p].to_vec(), text[p + 1..].to_vec()),
            None => (text.to_vec(), Vec::new()),
        };
        if !mii.hSubMenu.is_null() {
            // un submenú sin icono propio («MoBar») pasa a los suyos el del menú en que está
            let known = icons::known(&label);
            SUB_NAMES.lock().unwrap().get_or_insert_with(HashMap::new).insert(mii.hSubMenu as isize, if known { label.clone() } else { name.clone() });
        }
        // se anota aunque los iconos estén apagados: se pueden encender con AE abierto
        let icon = icons::icon(&label, &name);
        let it = Box::into_raw(Box::new(OdItem { icon, magic: OD_MAGIC, label, accel, sep: mii.fType & MFT_SEPARATOR != 0, sub: !mii.hSubMenu.is_null(), menu: m as isize })) as usize;
        let mut set: MENUITEMINFOW = std::mem::zeroed();
        set.cbSize = std::mem::size_of::<MENUITEMINFOW>() as u32;
        // la columna se separa con el fondo, sin la línea clásica en relieve
        let brk = if mii.fType & MFT_MENUBARBREAK != 0 { MFT_MENUBREAK } else { 0 };
        set.fType = (mii.fType & !MFT_MENUBARBREAK) | brk | MFT_OWNERDRAW;
        if mii.dwItemData == 0 {
            // sin datos de AE: la opción guarda la referencia a la nuestra
            OD_ITEMS.lock().unwrap().get_or_insert_with(HashSet::new).insert(it);
            set.fMask = MIIM_FTYPE | MIIM_DATA;
            set.dwItemData = it;
        } else {
            // con datos de AE (p. ej. los submenús de los menús contextuales): se dejan intactos
            OD_KEYED.lock().unwrap().get_or_insert_with(HashMap::new).insert((mii.wID, mii.dwItemData), it);
            set.fMask = MIIM_FTYPE;
        }
        if SetMenuItemInfoW(m, i as u32, 1, &set) != 0 {
            n_done += 1;
        }
    }
    if cols {
        OD_MENUS.lock().unwrap().get_or_insert_with(HashSet::new).insert(m as isize);
    }
    log(&format!("menú {:#x} (columnas: {cols}, dueña {:#x}): {n_done} de {} opciones pasan a owner-draw", m as isize, hwnd as isize, GetMenuItemCount(m)));
}

/// Cambia el fondo de una opción de menú que ha dibujado AE por el nuestro, conservando lo que hay encima
/// (texto, ✓, atajo): cada píxel se desplaza del fondo de AE al nuestro según lo parecido que sea a ese fondo.
unsafe fn recolor_ae_item(d: &DRAWITEMSTRUCT, c: &Colors) {
    let r = d.rcItem;
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || h <= 0 || w > 4000 || h > 400 {
        return;
    }
    let mdc = CreateCompatibleDC(d.hDC);
    if mdc.is_null() {
        return;
    }
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = -h;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    let mut bits: *mut c_void = std::ptr::null_mut();
    let bmp = CreateDIBSection(mdc, &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
    if bmp.is_null() || bits.is_null() {
        DeleteDC(mdc);
        return;
    }
    let old = SelectObject(mdc, bmp as HGDIOBJ);
    BitBlt(mdc, 0, 0, w, h, d.hDC, r.left, r.top, SRCCOPY);
    let px = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
    // el fondo de AE: el píxel más repetido de la fila (lo que no es texto)
    let mut counts: HashMap<u32, u32> = HashMap::new();
    for p in px.chunks_exact(4).step_by(3) {
        *counts.entry(u32::from_le_bytes([p[0], p[1], p[2], 0])).or_insert(0) += 1;
    }
    let bg = counts.into_iter().max_by_key(|e| e.1).map(|e| e.0).unwrap_or(0);
    let (bb, bg_g, br) = ((bg & 0xff) as f32, ((bg >> 8) & 0xff) as f32, ((bg >> 16) & 0xff) as f32);
    // el nuestro (COLORREF es 0x00BBGGRR)
    let ours = if d.itemState & ODS_SELECTED != 0 { c.popup_hover } else { c.popup };
    let (or, og, ob) = ((ours & 0xff) as f32, ((ours >> 8) & 0xff) as f32, ((ours >> 16) & 0xff) as f32);
    for p in px.chunks_exact_mut(4) {
        let (b, g, rr) = (p[0] as f32, p[1] as f32, p[2] as f32);
        let dist = ((b - bb).abs() + (g - bg_g).abs() + (rr - br).abs()) / 3.0;
        // 0 = fondo puro, 1 = lejos del fondo (texto): solo se desplaza lo que se parece al fondo
        let k = 1.0 - (dist / 120.0).min(1.0);
        p[0] = (b + (ob - bb) * k).clamp(0.0, 255.0) as u8;
        p[1] = (g + (og - bg_g) * k).clamp(0.0, 255.0) as u8;
        p[2] = (rr + (or - br) * k).clamp(0.0, 255.0) as u8;
    }
    BitBlt(d.hDC, r.left, r.top, w, h, mdc, 0, 0, SRCCOPY);
    SelectObject(mdc, old);
    DeleteObject(bmp as HGDIOBJ);
    DeleteDC(mdc);
    log(&format!("opción de AE {} recoloreada (fondo {:#08x})", d.itemID, bg));
}

/// Una opción de menú de Photoshop. La dibuja él, pero en una imagen en memoria; ahí se cambian los colores y se copia a
/// la pantalla de una vez. (Leerla de la pantalla después de dibujada hacía que los menús fueran a tirones, porque cada
/// lectura espera a la tarjeta gráfica, y se veía un instante en claro.)
unsafe fn photoshop_item(d: &DRAWITEMSTRUCT, c: &Colors, draw: impl Fn(&DRAWITEMSTRUCT) -> LRESULT) -> LRESULT {
    // la ventana está enganchada en dos niveles (ver subclass_top) y la petición pasa por los dos: solo la trabaja el de
    // fuera. Hacerlo en ambos duplicaba el tiempo de cada menú.
    thread_local!(static INSIDE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    if INSIDE.get() {
        return draw(d);
    }
    let draw = |d: &DRAWITEMSTRUCT| {
        INSIDE.set(true);
        let r = draw(d);
        INSIDE.set(false);
        r
    };
    let r = d.rcItem;
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    (bi.bmiHeader.biWidth, bi.bmiHeader.biHeight, bi.bmiHeader.biPlanes, bi.bmiHeader.biBitCount) = (w, -h, 1, 32);
    let mdc = CreateCompatibleDC(d.hDC);
    let mut bits: *mut c_void = std::ptr::null_mut();
    let bmp = if mdc.is_null() || w <= 0 || h <= 0 || w > 4000 || h > 400 { std::ptr::null_mut() } else { CreateDIBSection(mdc, &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0) };
    if bmp.is_null() || bits.is_null() {
        DeleteDC(mdc);
        return draw(d);
    }
    let old = SelectObject(mdc, bmp as HGDIOBJ);
    let start = SaveDC(mdc);
    // las mismas coordenadas, letra y colores que tendría en la ventana
    SetViewportOrgEx(mdc, -r.left, -r.top, std::ptr::null_mut());
    SelectObject(mdc, GetCurrentObject(d.hDC, OBJ_FONT as u32));
    SetTextColor(mdc, GetTextColor(d.hDC));
    SetBkColor(mdc, GetBkColor(d.hDC));
    SetBkMode(mdc, GetBkMode(d.hDC));
    let mut own = *d;
    own.hDC = mdc;
    let res = draw(&own);
    RestoreDC(mdc, start);
    GdiFlush();
    let px = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
    let bg = common_colour(px);
    recolor_light_item(px, [(bg & 0xff) as f32, ((bg >> 8) & 0xff) as f32, ((bg >> 16) & 0xff) as f32], d, c);
    BitBlt(d.hDC, r.left, r.top, w, h, mdc, 0, 0, SRCCOPY);
    // que Windows no pinte encima su flecha de submenú
    ExcludeClipRect(d.hDC, r.left, r.top, r.right, r.bottom);
    SelectObject(mdc, old);
    DeleteObject(bmp as HGDIOBJ);
    DeleteDC(mdc);
    res
}

/// El color más repetido (el fondo; lo demás es texto), como 0x00RRGGBB.
fn common_colour(px: &[u8]) -> u32 {
    let mut v: Vec<u32> = px.chunks_exact(4).step_by(3).map(|p| u32::from_le_bytes([p[0], p[1], p[2], 0])).collect();
    v.sort_unstable();
    v.chunk_by(|a, b| a == b).max_by_key(|g| g.len()).map_or(0, |g| g[0])
}

/// Photoshop dibuja sus opciones en claro: fondo y texto pasan a los nuestros, y cada píxel intermedio (los bordes
/// suaves de las letras) al punto que le toca entre los dos. `bg`: el fondo que ha dibujado, en azul, verde y rojo.
fn recolor_light_item(px: &mut [u8], bg: [f32; 3], d: &DRAWITEMSTRUCT, c: &Colors) {
    let sel = d.itemState & ODS_SELECTED != 0;
    let spread = bg.iter().fold(0f32, |m, v| m.max(*v)) - bg.iter().fold(255f32, |m, v| m.min(*v));
    // opción con un color puesto por el usuario (Edit > Menus…): se queda con el suyo
    let (popup, hover) = (bgr(c.popup), bgr(c.popup_hover));
    if !sel && spread > 24.0 && bg != popup && bg != hover {
        return;
    }
    let dist = |p: &[u8]| ((p[0] as f32 - bg[0]).abs() + (p[1] as f32 - bg[1]).abs() + (p[2] as f32 - bg[2]).abs()) / 3.0;
    let far = px.chunks_exact(4).map(dist).fold(40.0, f32::max);
    let to = if sel { hover } else { popup };
    let fg = bgr(if d.itemID == 0 {
        c.border // separador
    } else if d.itemState & (ODS_GRAYED | ODS_DISABLED) != 0 {
        c.text_disabled
    } else if sel {
        c.text_hover
    } else {
        c.text
    });
    // casi todo es fondo: el resultado del píxel anterior suele valer
    let mut last = ([0u8; 3], [0u8; 3]);
    let mut first = true;
    for p in px.chunks_exact_mut(4) {
        let from = [p[0], p[1], p[2]];
        if first || from != last.0 {
            let t = (dist(p) / far).min(1.0);
            last = (from, std::array::from_fn(|k| (to[k] + (fg[k] - to[k]) * t).round().clamp(0.0, 255.0) as u8));
            first = false;
        }
        p[..3].copy_from_slice(&last.1);
    }
}

/// COLORREF (0x00BBGGRR) → azul, verde y rojo, como en un mapa de bits.
fn bgr(c: u32) -> [f32; 3] {
    [((c >> 16) & 0xff) as f32, ((c >> 8) & 0xff) as f32, (c & 0xff) as f32]
}

unsafe fn text_size(hdc: HDC, s: &[u16]) -> (i32, i32) {
    if s.is_empty() {
        return (0, 0);
    }
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    DrawTextW(hdc, s.as_ptr(), s.len() as i32, &mut r, DT_CALCRECT | DT_SINGLELINE);
    (r.right - r.left, r.bottom - r.top)
}

/// Medidas de una opción, a 96 ppp.
struct Metrics {
    /// aire por encima y por debajo del texto, sumados
    pad: i32,
    sep: i32,
    /// dónde empieza el texto
    text: i32,
    /// hueco mínimo entre el nombre y el atajo
    gap: i32,
    /// margen derecho, donde va la flecha
    right: i32,
}

/// Con vidrio o iconos, menús compactos: filas como las que Windows da a los de clic derecho.
fn metrics(c: Option<&Colors>) -> Metrics {
    match c {
        Some(c) if c.icons => Metrics { pad: 4, sep: 5, text: 40, gap: 22, right: 21 },
        Some(c) if c.glass => Metrics { pad: 4, sep: 5, text: 26, gap: 22, right: 21 },
        _ => Metrics { pad: 8, sep: 7, text: 28, gap: 32, right: 26 },
    }
}

/// Lado del icono de una opción.
fn icon_side(dpi: i32) -> i32 {
    (13 * dpi / 96).max(16)
}

unsafe fn od_measure(hwnd: HWND, mis: &mut MEASUREITEMSTRUCT, it: &OdItem) {
    let dpi = GetDpiForWindow(hwnd).max(96) as i32;
    let sc = |v: i32| v * dpi / 96;
    let k = metrics(colors().as_ref());
    if it.sep {
        mis.itemWidth = sc(20) as u32;
        mis.itemHeight = sc(k.sep) as u32;
        return;
    }
    let dc = GetDC(std::ptr::null_mut());
    let old = SelectObject(dc, menu_font(hwnd) as HGDIOBJ);
    let (lw, lh) = text_size(dc, &it.label);
    let (aw, _) = text_size(dc, &it.accel);
    let (_, fh) = text_size(dc, &wide("Ag")[..2]);
    SelectObject(dc, old);
    ReleaseDC(std::ptr::null_mut(), dc);
    let w = sc(k.text) + lw + if aw > 0 { sc(k.gap) + aw } else { 0 } + sc(k.right + 2);
    // Windows suma el ancho de la casilla de verificación a cada opción owner-draw
    mis.itemWidth = (w - GetSystemMetrics(SM_CXMENUCHECK)).max(sc(40)) as u32;
    mis.itemHeight = col_height(it.menu).unwrap_or(lh.max(fh) + sc(k.pad)) as u32;
}

unsafe fn poly(hdc: HDC, pts: &[POINT], color: u32, width: i32) {
    let pen = CreatePen(PS_SOLID, width, color);
    let old = SelectObject(hdc, pen as HGDIOBJ);
    Polyline(hdc, pts.as_ptr(), pts.len() as i32);
    SelectObject(hdc, old);
    DeleteObject(pen as HGDIOBJ);
}

thread_local!(
    /// sitios de las opciones dibujadas en la última imagen en memoria (`render_popup`)
    static DRAWN: std::cell::RefCell<Vec<RECT>> = const { std::cell::RefCell::new(Vec::new()) };
);

unsafe fn od_draw(hwnd: HWND, d: &DRAWITEMSTRUCT, it: &OdItem, c: &Colors) {
    if RectVisible(d.hDC, &d.rcItem) == 0 {
        // fuera de lo que toca redibujar
    } else if c.glass || c.icons {
        glass::buffered(d.hDC, &d.rcItem, it.menu, |hdc| {
            let mut own = *d;
            own.hDC = hdc;
            od_paint(hwnd, &own, it, c);
        });
    } else {
        od_paint(hwnd, d, it, c);
    }
    // que Windows no pinte encima su flecha clásica de submenú
    let r = d.rcItem;
    if WindowFromDC(d.hDC).is_null() {
        DRAWN.with(|d| d.borrow_mut().push(r));
    }
    ExcludeClipRect(d.hDC, r.left, r.top, r.right, r.bottom);
}

unsafe fn od_paint(hwnd: HWND, d: &DRAWITEMSTRUCT, it: &OdItem, c: &Colors) {
    let dpi = GetDpiForWindow(hwnd).max(96) as i32;
    let sc = |v: i32| v * dpi / 96;
    let r = d.rcItem;
    let hdc = d.hDC;
    fill_popup(hdc, &r, c, it.menu);
    if it.sep {
        let mid = (r.top + r.bottom) / 2;
        fill(hdc, &RECT { left: r.left + sc(10), top: mid, right: r.right - sc(10), bottom: mid + 1 }, if c.glass { glass::line(c) } else { c.border });
    } else {
        let k = metrics(Some(c));
        let sel = d.itemState & ODS_SELECTED != 0;
        let disabled = d.itemState & (ODS_GRAYED | ODS_DISABLED) != 0;
        if sel {
            fill_hover(hdc, &RECT { left: r.left + sc(3), top: r.top + 1, right: r.right - sc(3), bottom: r.bottom - 1 }, c, it.menu, dpi);
        }
        let col = if disabled { if c.glass { glass::disabled(c) } else { c.text_disabled } } else if sel && c.glass { glass::on_accent(c) } else if sel { c.text_hover } else { c.text };
        let old = SelectObject(hdc, menu_font(hwnd) as HGDIOBJ);
        SetBkMode(hdc, TRANSPARENT as i32);
        SetTextColor(hdc, col);
        let prefix = if d.itemState & ODS_NOACCEL != 0 { DT_HIDEPREFIX } else { 0 };
        let mut tr = RECT { left: r.left + sc(k.text), top: r.top, right: r.right - sc(k.right), bottom: r.bottom };
        if !it.label.is_empty() {
            DrawTextW(hdc, it.label.as_ptr(), it.label.len() as i32, &mut tr, DT_SINGLELINE | DT_VCENTER | DT_LEFT | prefix);
        }
        if !it.accel.is_empty() {
            if c.glass && !sel && !disabled {
                SetTextColor(hdc, glass::accel(c));
            }
            DrawTextW(hdc, it.accel.as_ptr(), it.accel.len() as i32, &mut tr, DT_SINGLELINE | DT_VCENTER | DT_RIGHT | DT_NOPREFIX);
        }
        SelectObject(hdc, old);
        let cy = (r.top + r.bottom) / 2;
        if c.glass || c.icons {
            // con vidrio o iconos, la ✓ y la flecha también son iconos: las líneas de GDI salen escalonadas
            let at = |l: i32, w: i32| RECT { left: l, top: r.top, right: l + w, bottom: r.bottom };
            if d.itemState & ODS_CHECKED != 0 {
                glass::draw_icon(hdc, &at(r.left + sc(if c.icons { 4 } else { 6 }), sc(14)), 0xE73E, col, sc(13));
            }
            if c.icons && !it.label.is_empty() {
                glass::draw_icon(hdc, &at(r.left + sc(19), sc(16)), it.icon, col, icon_side(dpi));
            }
            if it.sub {
                glass::draw_icon(hdc, &at(r.right - sc(17), sc(13)), 0xE76C, col, sc(11).max(12));
            }
        } else if d.itemState & ODS_CHECKED != 0 {
            let x = r.left + sc(10);
            poly(hdc, &[POINT { x, y: cy }, POINT { x: x + sc(3), y: cy + sc(3) }, POINT { x: x + sc(9), y: cy - sc(4) }], col, sc(2).max(1));
        }
        if it.sub && !c.glass && !c.icons {
            let x = r.right - sc(13);
            poly(hdc, &[POINT { x, y: cy - sc(4) }, POINT { x: x + sc(4), y: cy }, POINT { x, y: cy + sc(4) + 1 }], col, sc(1).max(1));
        }
    }
}

/// ¿`hdc` dibuja sobre una imagen de 32 bits (DIB)? Para los registros: tipo de DC y alfa en (x, y) lógicos.
unsafe fn dc_info(hdc: HDC, x: i32, y: i32) -> (bool, String) {
    let bmp = GetCurrentObject(hdc, OBJ_BITMAP as u32);
    let mut ds: DIBSECTION = std::mem::zeroed();
    if bmp.is_null() || GetObjectW(bmp, std::mem::size_of::<DIBSECTION>() as i32, &mut ds as *mut _ as *mut c_void) != std::mem::size_of::<DIBSECTION>() as i32 {
        return (false, format!("DC sin DIB (ventana {:#x})", WindowFromDC(hdc) as isize));
    }
    let bm = ds.dsBm;
    if bm.bmBitsPixel != 32 || bm.bmBits.is_null() {
        return (false, format!("DIB de {} bits", bm.bmBitsPixel));
    }
    GdiFlush();
    let mut p = [POINT { x, y }];
    LPtoDP(hdc, p.as_mut_ptr(), 1);
    let (w, h) = (bm.bmWidth, bm.bmHeight.abs());
    let px = if p[0].x >= 0 && p[0].y >= 0 && p[0].x < w && p[0].y < h {
        let row = if ds.dsBmih.biHeight < 0 { p[0].y } else { h - 1 - p[0].y } as isize;
        let q = (bm.bmBits as *const u8).offset(row * bm.bmWidthBytes as isize + p[0].x as isize * 4);
        format!("bgra {},{},{},{}", *q, *q.add(1), *q.add(2), *q.add(3))
    } else {
        "fuera".into()
    };
    (true, format!("DIB 32 bits {w}x{h} (ventana {:#x}), píxel {px}", WindowFromDC(hdc) as isize))
}

// Ventana del menú (#32768) de un menú con columnas: el kernel la dibuja sin tema (borde clásico, huecos
// grises bajo las columnas cortas). Se subclasifica en cuanto se crea, antes de su primer dibujo, y se
// pinta también lo que Windows captura con WM_PRINT para la animación de apertura.

unsafe fn popup_menu(hwnd: HWND) -> Option<HMENU> {
    let m = SendMessageW(hwnd, MN_GETHMENU_, 0, 0) as HMENU;
    (!m.is_null() && is_od_menu(m)).then_some(m)
}

/// Origen del área cliente dentro de la ventana.
unsafe fn client_origin(hwnd: HWND) -> (i32, i32) {
    let mut wr: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut wr);
    let mut pt = POINT { x: 0, y: 0 };
    ClientToScreen(hwnd, &mut pt);
    (pt.x - wr.left, pt.y - wr.top)
}

/// Borde de la ventana (coordenadas de ventana en `hdc`).
unsafe fn paint_popup_frame(hwnd: HWND, hdc: HDC, c: &Colors) {
    let mut wr: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut wr);
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut cr);
    let (ox, oy) = client_origin(hwnd);
    let full = RECT { left: 0, top: 0, right: wr.right - wr.left, bottom: wr.bottom - wr.top };
    let saved = SaveDC(hdc);
    ExcludeClipRect(hdc, ox, oy, ox + cr.right, oy + cr.bottom);
    if c.glass {
        // las franjas de las flechas las pinta enteras `paint_scroll_arrows`: borrarlas aquí las hacía parpadear
        let tall = 10 * GetDpiForWindow(hwnd).max(96) as i32 / 96;
        for (y0, y1) in [(1, oy), (oy + cr.bottom, full.bottom - 1)] {
            if y1 - y0 >= tall {
                ExcludeClipRect(hdc, 1, y0, full.right - 1, y1);
            }
        }
    }
    glass::whole(hwnd, || fill_popup(hdc, &full, c, 0));
    // el vidrio ya lleva su canto
    if !c.glass {
        let b = CreateSolidBrush(c.border);
        FrameRect(hdc, &full, b);
        DeleteObject(b as HGDIOBJ);
    }
    RestoreDC(hdc, saved);
}

/// Huecos del área cliente que no son opciones (bajo las columnas cortas, entre columnas).
/// `(ox, oy)`: dónde empieza el área cliente dentro de `hdc`.
unsafe fn paint_popup_gaps(hwnd: HWND, hdc: HDC, m: HMENU, ox: i32, oy: i32, c: &Colors) {
    let saved = SaveDC(hdc);
    let mut origin = POINT { x: 0, y: 0 };
    ClientToScreen(hwnd, &mut origin);
    for i in 0..GetMenuItemCount(m).max(0) {
        let mut ir: RECT = std::mem::zeroed();
        if GetMenuItemRect(std::ptr::null_mut(), m, i as u32, &mut ir) != 0 {
            ExcludeClipRect(hdc, ir.left - origin.x + ox, ir.top - origin.y + oy, ir.right - origin.x + ox, ir.bottom - origin.y + oy);
        }
    }
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut cr);
    fill_popup(hdc, &RECT { left: ox, top: oy, right: ox + cr.right, bottom: oy + cr.bottom }, c, m as isize);
    RestoreDC(hdc, saved);
}

/// Flechas de desplazamiento de un menú que no cabe en la pantalla. Windows las pone en el marco de la ventana
/// (fuera del área de las opciones: la ventana crece por arriba y por abajo) y las dibuja con el aspecto clásico,
/// un cuadro claro con la flecha gris. Se repintan con el tema: fondo del menú y flecha del color del texto
/// (atenuada si ya no hay más en esa dirección). `hdc`: DC de la ventana entera (origen en su esquina).
unsafe fn paint_scroll_arrows(hwnd: HWND, hdc: HDC, c: &Colors) {
    let mut wr: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut wr);
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut cr);
    let (ox, oy) = client_origin(hwnd);
    let (fw, fh) = (wr.right - wr.left, wr.bottom - wr.top);
    let dpi = GetDpiForWindow(hwnd).max(96) as i32;
    let sc = |v: i32| v * dpi / 96;
    // franjas: entre el borde de la ventana y el área de las opciones
    let (top_h, bot_y) = (oy - 1, oy + cr.bottom);
    let bot_h = fh - 1 - bot_y;
    if top_h < sc(10) && bot_h < sc(10) {
        return;
    }
    watch_arrows(hwnd);
    // ¿queda algo arriba o abajo?
    let m = SendMessageW(hwnd, MN_GETHMENU_, 0, 0) as HMENU;
    let (mut above, mut below) = (false, false);
    if !m.is_null() {
        let mut origin = POINT { x: 0, y: 0 };
        ClientToScreen(hwnd, &mut origin);
        for i in 0..GetMenuItemCount(m).max(0) {
            let mut ir: RECT = std::mem::zeroed();
            if GetMenuItemRect(std::ptr::null_mut(), m, i as u32, &mut ir) != 0 {
                above |= ir.top < origin.y;
                below |= ir.bottom > origin.y + cr.bottom;
            }
        }
        if let Some((first, last)) = in_sight(hwnd, m) {
            (above, below) = (first > 0, last < GetMenuItemCount(m) - 1);
        }
    }
    let _ = ox;
    for (y0, h, on, point_up) in [(1, top_h, above, true), (bot_y, bot_h, below, false)] {
        if h < sc(10) {
            continue;
        }
        let strip = RECT { left: 1, top: y0, right: fw - 1, bottom: y0 + h };
        let (cx, cy) = (fw / 2, y0 + h / 2);
        let (w, t) = (sc(4), sc(2));
        let pts = if point_up {
            [POINT { x: cx - w, y: cy + t }, POINT { x: cx, y: cy - t }, POINT { x: cx + w, y: cy + t }]
        } else {
            [POINT { x: cx - w, y: cy - t }, POINT { x: cx, y: cy + t }, POINT { x: cx + w, y: cy - t }]
        };
        let draw = |hdc: HDC| {
            glass::whole(hwnd, || fill_popup(hdc, &strip, c, m as isize));
            poly(hdc, &pts, if on { c.text } else { c.text_disabled }, sc(1).max(1) + 1);
        };
        // se repinta cada poco: de una vez, para que no se vea la franja sin su flecha
        if c.glass { glass::buffered(hdc, &strip, m as isize, draw) } else { draw(hdc) }
    }
}

/// Menús largos abiertos: Windows vuelve a dibujar sus flechas clásicas desde el núcleo (win32k), sin pasar por
/// nada que se pueda interceptar. Mientras haya uno abierto, un temporizador del hilo repinta las nuestras cada
/// ~30 ms (los temporizadores del hilo siguen llegando con el menú abierto).
/// (ventana, menú al que se le puso el pincel de fondo (0 = aún no), cuándo se vio por primera vez)
static ARROW_WINS: Mutex<Vec<(isize, isize, u32)>> = Mutex::new(Vec::new());
static ARROW_TIMER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Milisegundos desde que se cargó la DLL.
fn now_ms() -> u32 {
    static T0: OnceLock<std::time::Instant> = OnceLock::new();
    T0.get_or_init(std::time::Instant::now).elapsed().as_millis() as u32
}

unsafe extern "system" fn arrow_tick(_: HWND, _: u32, _: usize, _: u32) {
    let wins: Vec<(isize, isize, u32)> = ARROW_WINS.lock().map(|g| g.clone()).unwrap_or_default();
    let mut alive = Vec::new();
    for (h, m, t0) in wins {
        let w = h as HWND;
        if IsWindow(w) != 0 && IsWindowVisible(w) != 0 {
            let mut m = m;
            if let Some(c) = colors() {
                // el pincel, una vez abierto y dibujado el menú (puesto al abrirse, Windows lo redibujaba por el
                // camino sin tema: unos fotogramas en gris)
                if m == 0 && now_ms().wrapping_sub(t0) > 200 {
                    m = set_arrow_brush(w, &c);
                }
                still_glass(w, &c);
                repaint_scroll_arrows(w, &c);
            }
            alive.push((h, m, t0));
        } else {
            drop_arrow_brush(m);
        }
    }
    if let Ok(mut g) = ARROW_WINS.lock() {
        g.retain(|x| alive.iter().any(|a| a.0 == x.0));
        for x in g.iter_mut() {
            if let Some(a) = alive.iter().find(|a| a.0 == x.0) {
                x.1 = a.1;
            }
        }
        if g.is_empty() {
            let id = ARROW_TIMER.swap(0, std::sync::atomic::Ordering::Relaxed);
            if id != 0 {
                KillTimer(std::ptr::null_mut(), id);
            }
        }
    }
}

/// Pone el pincel de fondo del tema en el menú de la ventana (si no tenía uno propio). Devuelve el menú, o -1 si
/// no se puso (para no volver a intentarlo).
unsafe fn set_arrow_brush(hwnd: HWND, c: &Colors) -> isize {
    let m = SendMessageW(hwnd, MN_GETHMENU_, 0, 0) as HMENU;
    if m.is_null() {
        return -1;
    }
    let mut mi: MENUINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MENUINFO>() as u32;
    mi.fMask = MIM_BACKGROUND;
    GetMenuInfo(m, &mut mi);
    // los menús con columnas tienen el nuestro a propósito
    if !mi.hbrBack.is_null() {
        return -1;
    }
    mi.fMask = MIM_BACKGROUND;
    mi.hbrBack = popup_brush(c.popup);
    SetMenuInfo(m, &mi);
    m as isize
}

/// Quita el pincel de fondo puesto para las flechas. Si se quedara, la próxima vez Windows crearía la ventana
/// del menú por el camino sin tema (un instante en blanco y luego gris) antes de que la DLL lo corrija.
unsafe fn drop_arrow_brush(m: isize) {
    if m <= 0 {
        return;
    }
    let m = m as HMENU;
    if m.is_null() || IsMenu(m) == 0 {
        return;
    }
    let mut mi: MENUINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MENUINFO>() as u32;
    mi.fMask = MIM_BACKGROUND;
    mi.hbrBack = std::ptr::null_mut();
    SetMenuInfo(m, &mi);
}

/// Al cerrarse un menú largo: fuera de la lista y sin el pincel.
unsafe fn forget_arrows(hwnd: HWND) {
    let gone: Vec<isize> = ARROW_WINS.lock().map(|mut g| {
        let out = g.iter().filter(|x| x.0 == hwnd as isize).map(|x| x.1).collect();
        g.retain(|x| x.0 != hwnd as isize);
        out
    }).unwrap_or_default();
    for m in gone {
        drop_arrow_brush(m);
    }
}

/// Apunta un menú largo para el repintado periódico de sus flechas. Windows rellena el cuadro de su flecha con el
/// pincel de fondo del menú (si no tiene, con el gris claro del sistema): el del tema se le pone un poco después
/// de abrirse (arrow_tick) y se quita al cerrarse (drop_arrow_brush).
unsafe fn watch_arrows(hwnd: HWND) {
    if let Ok(mut g) = ARROW_WINS.lock() {
        if !g.iter().any(|x| x.0 == hwnd as isize) {
            g.push((hwnd as isize, 0, now_ms()));
        }
    }
    if ARROW_TIMER.load(std::sync::atomic::Ordering::Relaxed) == 0 {
        let id = SetTimer(std::ptr::null_mut(), 0, 30, Some(arrow_tick));
        ARROW_TIMER.store(id, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Repinta las flechas con un DC de la ventana entera (fuera de WM_NCPAINT).
unsafe fn repaint_scroll_arrows(hwnd: HWND, c: &Colors) {
    let hdc = GetWindowDC(hwnd);
    paint_scroll_arrows(hwnd, hdc, c);
    ReleaseDC(hwnd, hdc);
}

unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(old) = old_proc(hwnd) else { return DefWindowProcW(hwnd, msg, wp, lp) };
    let call_old = |m, w, l| {
        let before = glass::PAINTING.with(|p| p.replace(hwnd as isize));
        let r = CallWindowProcW(Some(std::mem::transmute::<isize, WndProcFn>(old)), hwnd, m, w, l);
        glass::PAINTING.with(|p| p.set(before));
        r
    };
    if msg == WM_NCDESTROY || (msg == WM_SHOWWINDOW && wp == 0) {
        forget_arrows(hwnd);
    }
    if msg == WM_NCDESTROY {
        glass::forget(hwnd);
        forget_first(hwnd);
        if let Some(g) = SCROLL.lock().ok().as_mut().and_then(|g| g.as_mut()) {
            g.remove(&(hwnd as isize));
        }
        if let Ok(mut m) = OLD_PROCS.lock() {
            if let Some(m) = m.as_mut() {
                m.remove(&(hwnd as isize));
            }
        }
        SetWindowLongPtrW(hwnd, GWLP_WNDPROC, old);
        return call_old(msg, wp, lp);
    }
    let Some(c) = colors() else { return call_old(msg, wp, lp) };
    // menú con columnas (owner-draw completo): además del marco, los huecos del área cliente
    let cols = popup_menu(hwnd);
    let print = |hdc: HDC| {
        call_old(WM_PRINTCLIENT, hdc as WPARAM, PRF_CLIENT as LPARAM);
    };
    match msg {
        // a punto de aparecer: el último momento en que se ve lo que hay detrás
        WM_WINDOWPOSCHANGING if c.glass => {
            let place = || {
                let p = &*(lp as *const WINDOWPOS);
                let mut wr: RECT = std::mem::zeroed();
                GetWindowRect(hwnd, &mut wr);
                let (x, y) = if p.flags & SWP_NOMOVE != 0 { (wr.left, wr.top) } else { (p.x, p.y) };
                let (w, h) = if p.flags & SWP_NOSIZE != 0 { (wr.right - wr.left, wr.bottom - wr.top) } else { (p.cx, p.cy) };
                (p.flags & SWP_SHOWWINDOW != 0 && IsWindowVisible(hwnd) == 0).then_some((x, y, w, h))
            };
            // antes de pasarle el mensaje: al atenderlo, Windows ya dibuja el menú entero (WM_PRINT) para la animación con
            // que aparece, y esa imagen es la que se queda hasta que algo se redibuja
            let before = place();
            if let Some((x, y, w, h)) = before {
                glass::capture(hwnd, x, y, w, h, &c);
                if windows_build() >= 22000 {
                    prepare_first(hwnd, cols, &c, &print);
                }
            }
            let r = call_old(msg, wp, lp);
            // por si Windows lo cambió de sitio
            if let Some((x, y, w, h)) = place().filter(|p| Some(*p) != before) {
                glass::capture(hwnd, x, y, w, h, &c);
            }
            r
        }
        // marco exterior de todos los menús: sin el gris ni la línea clara de Windows
        WM_NCPAINT => {
            let hdc = GetWindowDC(hwnd);
            paint_popup_frame(hwnd, hdc, &c);
            paint_scroll_arrows(hwnd, hdc, &c);
            ReleaseDC(hwnd, hdc);
            0
        }
        // en la ventana de verdad no se borra nada: `paint_popup` lo cambia todo de una vez
        // (salvo la primera vez, que aún no hay nada: la imagen que ya estaba hecha)
        WM_ERASEBKGND if c.glass && windows_build() >= 22000 && WindowFromDC(wp as HDC) == hwnd => {
            if let Some((dc, bmp)) = take_first(hwnd) {
                let mut cr: RECT = std::mem::zeroed();
                GetClientRect(hwnd, &mut cr);
                if dc != 0 {
                    BitBlt(wp as HDC, 0, 0, cr.right, cr.bottom, dc as HDC, 0, 0, SRCCOPY);
                    drop_render((dc as HDC, bmp as HBITMAP));
                } else {
                    fill_popup(wp as HDC, &cr, &c, 0);
                }
            }
            1
        }
        WM_ERASEBKGND if cols.is_some() || c.glass => {
            let mut cr: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut cr);
            fill_popup(wp as HDC, &cr, &c, 0);
            1
        }
        // en Windows 10 se queda el camino de siempre
        WM_PAINT if c.glass && windows_build() >= 22000 && paint_popup(hwnd, cols, &c, &print) => {
            repaint_scroll_arrows(hwnd, &c);
            0
        }
        WM_PAINT => {
            let r = call_old(msg, wp, lp);
            if let Some(m) = cols {
                let hdc = GetDC(hwnd);
                paint_popup_gaps(hwnd, hdc, m, 0, 0, &c);
                ReleaseDC(hwnd, hdc);
            }
            repaint_scroll_arrows(hwnd, &c);
            r
        }
        WM_PRINTCLIENT => {
            let r = call_old(msg, wp, lp);
            if let Some(m) = cols {
                paint_popup_gaps(hwnd, wp as HDC, m, 0, 0, &c);
            }
            r
        }
        // con el teclado, la lista se desplaza al señalar la opción
        MN_SELECTITEM if c.glass => {
            let r = call_old(msg, wp, lp);
            still_glass(hwnd, &c);
            r
        }
        // la lista larga se puede desplazar aquí dentro: Windows corre lo ya pintado (vidrio incluido) y dibuja sus flechas
        // negras, todo a la vista. Con el dibujo parado solo se ve el resultado
        _ if scrolls(msg, wp) && c.glass && windows_build() >= 22000 && has_arrows(hwnd) => {
            DefWindowProcW(hwnd, WM_SETREDRAW, 0, 0);
            let r = call_old(msg, wp, lp);
            // la tecla o el clic han podido cerrarlo
            if IsWindow(hwnd) != 0 && old_proc(hwnd).is_some() {
                DefWindowProcW(hwnd, WM_SETREDRAW, 1, 0);
                InvalidateRect(hwnd, std::ptr::null(), 0);
                UpdateWindow(hwnd);
                repaint_scroll_arrows(hwnd, &c);
            }
            r
        }
        // al desplazarse (temporizador mientras el ratón está sobre una flecha) Windows vuelve a dibujar las suyas
        WM_TIMER | WM_MOUSEMOVE | WM_KEYDOWN | WM_MOUSEWHEEL => {
            let r = call_old(msg, wp, lp);
            still_glass(hwnd, &c);
            repaint_scroll_arrows(hwnd, &c);
            r
        }
        // aparece de golpe: con todo ya puesto, sin esperar a que Windows lo mande dibujar
        WM_WINDOWPOSCHANGED if c.glass => {
            let r = call_old(msg, wp, lp);
            if (*(lp as *const WINDOWPOS)).flags & SWP_SHOWWINDOW != 0 && IsWindowVisible(hwnd) != 0 {
                let hdc = GetDC(hwnd);
                show_first(hwnd, hdc, 0, 0);
                ReleaseDC(hwnd, hdc);
            }
            r
        }
        WM_PRINT => {
            // la animación de apertura captura la ventana entera con WM_PRINT
            let hdc = wp as HDC;
            let nc = lp as u32 & PRF_NONCLIENT as u32 != 0;
            let at = if nc { client_origin(hwnd) } else { (0, 0) };
            if c.glass && lp as u32 & PRF_CLIENT as u32 != 0 && show_first(hwnd, hdc, at.0, at.1) {
                if nc {
                    paint_popup_frame(hwnd, hdc, &c);
                    paint_scroll_arrows(hwnd, hdc, &c);
                }
                return 0;
            }
            let r = call_old(msg, wp, lp);
            if nc {
                paint_popup_frame(hwnd, hdc, &c);
            }
            let (ox, oy) = if nc { client_origin(hwnd) } else { (0, 0) };
            if let Some(m) = cols {
                let gaps = || paint_popup_gaps(hwnd, hdc, m, ox, oy, &c);
                if nc { glass::whole(hwnd, gaps) } else { gaps() }
            }
            if nc {
                paint_scroll_arrows(hwnd, hdc, &c);
            }
            r
        }
        _ => call_old(msg, wp, lp),
    }
}

/// Dibuja en memoria lo que hay en `r` del menú (coordenadas del área cliente; la imagen es de toda ella).
unsafe fn render_popup(hwnd: HWND, cols: Option<HMENU>, c: &Colors, r: &RECT, draw: &dyn Fn(HDC)) -> Option<(HDC, HBITMAP)> {
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut cr);
    let screen = GetDC(hwnd);
    let mdc = CreateCompatibleDC(screen);
    let bmp = if mdc.is_null() || cr.right <= 0 || cr.bottom <= 0 { std::ptr::null_mut() } else { glass::dib(screen, cr.right, cr.bottom).map_or(std::ptr::null_mut(), |b| b.0) };
    ReleaseDC(hwnd, screen);
    if bmp.is_null() {
        DeleteDC(mdc);
        return None;
    }
    SelectObject(mdc, bmp as HGDIOBJ);
    let before = glass::PAINTING.with(|p| p.replace(hwnd as isize));
    let outer = glass::WHOLE_DC.replace(mdc as isize);
    IntersectClipRect(mdc, r.left, r.top, r.right, r.bottom);
    fill_popup(mdc, &cr, c, 0);
    let saved = SaveDC(mdc);
    DRAWN.with(|d| d.borrow_mut().clear());
    draw(mdc);
    RestoreDC(mdc, saved);
    if let Some(m) = cols {
        // antes de que el menú aparezca, Windows no dice dónde está cada opción y los huecos las taparían
        DRAWN.with(|d| d.borrow().iter().for_each(|q| {
            ExcludeClipRect(mdc, q.left, q.top, q.right, q.bottom);
        }));
        paint_popup_gaps(hwnd, mdc, m, 0, 0, c);
    }
    glass::WHOLE_DC.set(outer);
    glass::PAINTING.with(|p| p.set(before));
    Some((mdc, bmp))
}

unsafe fn drop_render((mdc, bmp): (HDC, HBITMAP)) {
    DeleteDC(mdc);
    DeleteObject(bmp as HGDIOBJ);
}

/// Dibuja el menú en memoria y lo pone de una vez. Windows lo hace a la vista: borra, va opción por opción y raya las
/// separaciones entre columnas en blanco; en los menús largos se veía cómo se iba llenando.
/// `false` si no se pudo (y no se ha tocado nada).
unsafe fn paint_popup(hwnd: HWND, cols: Option<HMENU>, c: &Colors, draw: &dyn Fn(HDC)) -> bool {
    if scrolled(hwnd) {
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
    let mut r: RECT = std::mem::zeroed();
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    if GetUpdateRect(hwnd, &mut r, 0) == 0 {
        // Windows insiste sin que haya nada pendiente, y volvía a dibujarlo todo a la vista
        BeginPaint(hwnd, &mut ps);
        EndPaint(hwnd, &ps);
        return true;
    }
    let Some(img) = render_popup(hwnd, cols, c, &r, draw) else { return false };
    forget_first(hwnd);
    let hdc = BeginPaint(hwnd, &mut ps);
    BitBlt(hdc, r.left, r.top, r.right - r.left, r.bottom - r.top, img.0, r.left, r.top, SRCCOPY);
    EndPaint(hwnd, &ps);
    drop_render(img);
    true
}

/// ¿Se ha desplazado la lista desde el último dibujo? Windows mueve lo ya pintado y solo pide las opciones nuevas, pero el
/// vidrio no se mueve con ellas: hay que rehacerlo todo.
unsafe fn scrolled(hwnd: HWND) -> bool {
    let m = SendMessageW(hwnd, MN_GETHMENU_, 0, 0) as HMENU;
    let Some((top, _)) = in_sight(hwnd, m) else { return false };
    SCROLL.lock().ok().and_then(|mut g| g.get_or_insert_with(HashMap::new).insert(hwnd as isize, top)).is_some_and(|t| t != top)
}

/// Primera y última opción a la vista. Las posiciones de `GetMenuItemRect` no cambian al desplazar la lista.
unsafe fn in_sight(hwnd: HWND, m: HMENU) -> Option<(i32, i32)> {
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut cr);
    let at = |y: i32| {
        let mut p = POINT { x: cr.right / 2, y };
        ClientToScreen(hwnd, &mut p);
        MenuItemFromPoint(std::ptr::null_mut(), m, p)
    };
    let (a, b) = (at(2), at(cr.bottom - 3));
    (!m.is_null() && a >= 0 && b >= 0).then_some((a, b))
}

/// ¿Es un menú largo abierto?
fn has_arrows(hwnd: HWND) -> bool {
    ARROW_WINS.lock().is_ok_and(|g| g.iter().any(|x| x.0 == hwnd as isize))
}

/// Mensajes con los que la lista se puede desplazar: el clic o el temporizador en sus flechas, la rueda y las teclas de
/// moverse (página, inicio, fin, arriba y abajo). Los demás temporizadores (abrir un submenú) no se tocan.
fn scrolls(msg: u32, wp: WPARAM) -> bool {
    const MN_BUTTONDOWN: u32 = 0x01ED;
    const WM_SYSTIMER: u32 = 0x0118;
    match msg {
        // -3 y -4: flechas de arriba y de abajo
        MN_BUTTONDOWN | WM_TIMER | WM_SYSTIMER => matches!(wp as u32, 0xFFFF_FFFC | 0xFFFF_FFFD),
        WM_KEYDOWN => matches!(wp, 0x21..=0x24 | 0x26 | 0x28),
        _ => msg == WM_MOUSEWHEEL,
    }
}

/// Rehace el menú si su lista se acaba de desplazar.
unsafe fn still_glass(hwnd: HWND, c: &Colors) {
    if c.glass && scrolled(hwnd) {
        InvalidateRect(hwnd, std::ptr::null(), 0);
        UpdateWindow(hwnd);
    }
}

static SCROLL: Mutex<Option<HashMap<isize, i32>>> = Mutex::new(None);

/// Primera imagen de un menú que aparece sin animación, hecha antes de que se vea (ventana → DC y mapa de bits).
/// Sin imagen (0, 0): solo el fondo.
static FIRST: Mutex<Option<HashMap<isize, (isize, isize)>>> = Mutex::new(None);

unsafe fn take_first(hwnd: HWND) -> Option<(isize, isize)> {
    FIRST.lock().ok()?.as_mut()?.remove(&(hwnd as isize))
}

/// Pone la primera imagen en `hdc`, con el área cliente en `(ox, oy)`. `false` si no hay.
unsafe fn show_first(hwnd: HWND, hdc: HDC, ox: i32, oy: i32) -> bool {
    let Some((dc, _)) = FIRST.lock().ok().and_then(|g| g.as_ref()?.get(&(hwnd as isize)).copied()).filter(|f| f.0 != 0) else { return false };
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut cr);
    // el recorte con que se dibujó no estorba para leer
    BitBlt(hdc, ox, oy, cr.right, cr.bottom, dc as HDC, 0, 0, SRCCOPY) != 0
}

unsafe fn forget_first(hwnd: HWND) {
    if let Some((dc, bmp)) = take_first(hwnd).filter(|f| f.0 != 0) {
        drop_render((dc as HDC, bmp as HBITMAP));
    }
}

/// Los menús con columnas aparecen de golpe, y los demás también si las animaciones de Windows están apagadas.
unsafe fn prepare_first(hwnd: HWND, cols: Option<HMENU>, c: &Colors, draw: &dyn Fn(HDC)) {
    let mut fades: BOOL = 0;
    SystemParametersInfoW(SPI_GETMENUANIMATION, 0, &mut fades as *mut BOOL as *mut c_void, 0);
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut cr);
    let img = if cols.is_some() || fades == 0 { render_popup(hwnd, cols, c, &cr, draw) } else { None };
    forget_first(hwnd);
    if let Ok(mut g) = FIRST.lock() {
        g.get_or_insert_with(HashMap::new).insert(hwnd as isize, img.map_or((0, 0), |(d, b)| (d as isize, b as isize)));
    }
}

/// Borde que Windows 11 pone alrededor de cada menú: con vidrio, ninguno.
fn popup_edge(c: &Colors) -> u32 {
    if c.glass { 0xFFFF_FFFE } else { c.border }
}

/// Subclasifica la ventana de un menú (#32768) si aún no lo está.
unsafe fn hook_popup_window(hwnd: HWND) -> bool {
    let mut cls = [0u16; 16];
    let n = GetClassNameW(hwnd, cls.as_mut_ptr(), cls.len() as i32);
    if String::from_utf16_lossy(&cls[..n.max(0) as usize]) != "#32768" {
        return false;
    }
    if let Some(c) = colors() {
        // Windows 11 dibuja un borde claro alrededor de cada menú: del color de los marcos
        DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &popup_edge(&c) as *const u32 as *const c_void, 4);
        // fondo de la clase de ventana del menú: es lo que se ve un instante antes del primer dibujo
        static CLASS_BG: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(u32::MAX);
        if CLASS_BG.swap(c.popup, std::sync::atomic::Ordering::Relaxed) != c.popup {
            SetClassLongPtrW(hwnd, GCLP_HBRBACKGROUND, popup_brush(c.popup) as isize);
        }
        menu_background(hwnd, &c);
    }
    let mut g = OLD_PROCS.lock().unwrap();
    let map = g.get_or_insert_with(HashMap::new);
    if map.contains_key(&(hwnd as isize)) {
        return false;
    }
    let old = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, popup_proc as *const () as usize as isize);
    if old != 0 {
        map.insert(hwnd as isize, old);
    }
    true
}

const MN_GETHMENU_: u32 = 0x01E1;
const MN_SELECTITEM: u32 = 0x01E5;

/// Un menú con pincel de fondo propio (AE se lo pone a algunos submenús) no usa el tema de Windows: sale con el
/// gris oscuro del sistema y los enganches del tema no lo ven. Se le quita, y vuelve a dibujarse con el tema
/// (que lleva nuestros colores). Los menús con columnas son la excepción: su fondo es nuestro a propósito.
unsafe fn menu_background(hwnd: HWND, c: &Colors) {
    let m = SendMessageW(hwnd, MN_GETHMENU_, 0, 0) as HMENU;
    clear_backgrounds(m, 0);
    if is_ae() {
        let mut gi: GUITHREADINFO = std::mem::zeroed();
        gi.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
        if GetGUIThreadInfo(GetWindowThreadProcessId(hwnd, std::ptr::null_mut()), &mut gi) != 0 && !gi.hwndMenuOwner.is_null() {
            own_columns(m, c, gi.hwndMenuOwner, 0);
        }
    }
}

/// Los submenús con columnas (clic derecho en una capa → Effect) pasan a owner-draw en cuanto se abre el menú que los
/// contiene. AE abre los de clic derecho sin WM_INITMENUPOPUP, y Windows los dibujaba con su aspecto clásico: el texto
/// en cajas blancas.
unsafe fn own_columns(m: HMENU, c: &Colors, owner: HWND, depth: u32) {
    if m.is_null() || depth > 8 || IsMenu(m) == 0 {
        return;
    }
    if has_columns(m) {
        if !is_od_menu(m) || !all_owner_draw(m) {
            subclass(owner);
            own_menu(m, c, owner);
        }
    } else if is_od_menu(m) {
        // Windows ha reutilizado el número de un menú ya destruido
        if let Some(g) = OD_MENUS.lock().unwrap().as_mut() {
            g.remove(&(m as isize));
        }
        if let Some(g) = COL_HEIGHT.lock().unwrap().as_mut() {
            g.remove(&(m as isize));
        }
    }
    for i in 0..GetMenuItemCount(m).max(0) {
        own_columns(GetSubMenu(m, i), c, owner, depth + 1);
    }
}

unsafe fn all_owner_draw(m: HMENU) -> bool {
    (0..GetMenuItemCount(m).max(0)).all(|i| {
        let mut mii: MENUITEMINFOW = std::mem::zeroed();
        mii.cbSize = std::mem::size_of::<MENUITEMINFOW>() as u32;
        mii.fMask = MIIM_FTYPE;
        GetMenuItemInfoW(m, i as u32, 1, &mut mii) == 0 || mii.fType & MFT_OWNERDRAW != 0
    })
}

/// Quita el fondo propio a un menú y a todos sus submenús. Hay que hacerlo antes de que se cree la ventana de
/// cada submenú (Windows decide cómo dibujarlo al crearla): al abrirse el menú, AE ya tiene montado el árbol entero.
unsafe fn clear_backgrounds(m: HMENU, depth: u32) {
    if m.is_null() || depth > 8 || IsMenu(m) == 0 {
        return;
    }
    if !is_od_menu(m) {
        let mut mi: MENUINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MENUINFO>() as u32;
        mi.fMask = MIM_BACKGROUND;
        GetMenuInfo(m, &mut mi);
        if !mi.hbrBack.is_null() {
            mi.fMask = MIM_BACKGROUND;
            mi.hbrBack = std::ptr::null_mut();
            SetMenuInfo(m, &mi);
            log(&format!("menú {:#x}: sin el fondo propio de AE", m as isize));
        }
    }
    for i in 0..GetMenuItemCount(m).max(0) {
        clear_backgrounds(GetSubMenu(m, i), depth + 1);
    }
}

unsafe extern "system" fn on_popup_start(_: HWINEVENTHOOK, _ev: u32, hwnd: HWND, _: i32, _: i32, _: u32, _: u32) {
    if hwnd.is_null() || colors().is_none() {
        return;
    }
    // al mostrarse, Windows puede restablecer el borde: se vuelve a fijar
    if let Some(c) = colors() {
        DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &popup_edge(&c) as *const u32 as *const c_void, 4);
    }
    // si la ventana no se enganchó al crearse, ahora (y se repinta su marco)
    if hook_popup_window(hwnd) {
        RedrawWindow(hwnd, std::ptr::null(), std::ptr::null_mut(), RDW_FRAME | RDW_INVALIDATE);
    } else if let Some(c) = colors() {
        // ya enganchada: el fondo, por si el menú aún no estaba listo al crearse la ventana
        let m = SendMessageW(hwnd, MN_GETHMENU_, 0, 0) as HMENU;
        let before = if m.is_null() { 0 } else { let mut mi: MENUINFO = std::mem::zeroed(); mi.cbSize = std::mem::size_of::<MENUINFO>() as u32; mi.fMask = MIM_BACKGROUND; GetMenuInfo(m, &mut mi); mi.hbrBack as isize };
        menu_background(hwnd, &c);
        if before != 0 && !is_od_menu(m) {
            RedrawWindow(hwnd, std::ptr::null(), std::ptr::null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_FRAME);
        }
    }
}

unsafe extern "system" fn cwp_ret(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 {
        let m = &*(lp as *const CWPRETSTRUCT);
        if m.message == WM_NULL && m.wParam == ASK_LIGHT {
            if let Some(l) = ask_light() {
                if set_light_mode(l) {
                    LIGHT_CHANGED.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
        }
        if m.message == WM_CREATE && colors().is_some() {
            hook_popup_window(m.hwnd);
        }
        if m.message == WM_INITMENUPOPUP {
            if DIAG {
                let mut cls = [0u16; 64];
                let n = GetClassNameW(m.hwnd, cls.as_mut_ptr(), cls.len() as i32);
                log(&format!("WM_INITMENUPOPUP: menú {:#x} en ventana {:#x} ({}) hilo {} colores {}", m.wParam, m.hwnd as isize,
                    String::from_utf16_lossy(&cls[..n.max(0) as usize]), GetCurrentThreadId(), colors().is_some()));
            }
            if let Some(c) = colors() {
                // la ventana dueña recibe WM_MEASUREITEM / WM_DRAWITEM: hay que subclasificarla
                subclass(m.hwnd);
                clear_backgrounds(m.wParam as HMENU, 0);
                own_menu(m.wParam as HMENU, &c, m.hwnd);
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wp, lp)
}

/// Un hook WH_CALLWNDPROCRET por cada hilo con ventanas de AE.
unsafe fn hook_thread(hwnd: HWND) {
    hook_tid(GetWindowThreadProcessId(hwnd, std::ptr::null_mut()));
}

unsafe fn hook_tid(tid: u32) {
    let mut g = CWP_THREADS.lock().unwrap();
    let set = g.get_or_insert_with(HashSet::new);
    if tid == 0 || set.contains(&tid) {
        return;
    }
    let module = MODULE.load(std::sync::atomic::Ordering::Relaxed) as HINSTANCE;
    let h = SetWindowsHookExW(WH_CALLWNDPROCRET, Some(cwp_ret), module, tid);
    if !h.is_null() {
        log(&format!("hook de hilo {tid}"));
        set.insert(tid);
    }
}

/// Engancha ya todos los hilos de AE (los que no tienen ventanas simplemente fallan): así los menús que se
/// abran en los primeros instantes también salen pintados, sin esperar a encontrar la ventana principal.
unsafe fn hook_all_threads() {
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32};
    let pid = GetCurrentProcessId();
    let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
    if snap == INVALID_HANDLE_VALUE {
        return;
    }
    let mut e: THREADENTRY32 = std::mem::zeroed();
    e.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
    let mut ok = Thread32First(snap, &mut e);
    while ok != 0 {
        if e.th32OwnerProcessID == pid {
            hook_tid(e.th32ThreadID);
        }
        ok = Thread32Next(snap, &mut e);
    }
    CloseHandle(snap);
}

/// Ventana de menú recién creada (aún sin mostrar): se engancha ya, para que su marco y la animación de
/// apertura salgan con nuestros colores desde el primer fotograma. Las ventanas de menú las crea el núcleo
/// de Windows y su WM_CREATE no pasa por los hooks de mensajes; este aviso sí llega.
unsafe extern "system" fn on_object_create(ev_hook: HWINEVENTHOOK, ev: u32, hwnd: HWND, id_object: i32, child: i32, th: u32, t: u32) {
    if id_object != 0 || hwnd.is_null() || colors().is_none() {
        return; // solo ventanas (OBJID_WINDOW)
    }
    if !hook_popup_window(hwnd) {
        // ventana principal recién creada: barra de menús y título antes de que se vea
        on_window_event(ev_hook, ev, hwnd, id_object, child, th, t);
    }
}

unsafe fn install_popup_hook() {
    let module = MODULE.load(std::sync::atomic::Ordering::Relaxed) as HINSTANCE;
    let pid = GetCurrentProcessId();
    let h = SetWinEventHook(EVENT_SYSTEM_MENUPOPUPSTART, EVENT_SYSTEM_MENUPOPUPSTART, module, Some(on_popup_start), pid, 0, WINEVENT_INCONTEXT);
    let h2 = SetWinEventHook(EVENT_OBJECT_CREATE, EVENT_OBJECT_CREATE, module, Some(on_object_create), pid, 0, WINEVENT_INCONTEXT);
    // ventanas principales: en cuanto se muestran (o cambian de menú), sin esperar al sondeo
    SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, module, Some(on_window_event), pid, 0, WINEVENT_INCONTEXT);
    log(&format!("win event hooks {:?} {:?}", h, h2));
}

// ── menús desplegables (tema "Menu")

const MENU_BARBACKGROUND: i32 = 7;
const MENU_BARITEM: i32 = 8;
const MENU_POPUPBACKGROUND: i32 = 9;
const MENU_POPUPBORDERS: i32 = 10;
const MENU_POPUPCHECK: i32 = 11;
const MENU_POPUPCHECKBACKGROUND: i32 = 12;
const MENU_POPUPGUTTER: i32 = 13;
const MENU_POPUPITEM: i32 = 14;
const MENU_POPUPSEPARATOR: i32 = 15;
// Windows 11
const MENU_POPUPITEMKBFOCUS: i32 = 26;
const MENU_POPUPITEM_FOCUSABLE: i32 = 27;

fn is_menu_part(p: i32) -> bool {
    (MENU_BARBACKGROUND..=MENU_POPUPSEPARATOR).contains(&p) || p == MENU_POPUPITEMKBFOCUS || p == MENU_POPUPITEM_FOCUSABLE
}
fn is_item_part(p: i32) -> bool {
    p == MENU_POPUPITEM || p == MENU_POPUPITEM_FOCUSABLE || p == MENU_BARITEM
}

type FnOpen = unsafe extern "system" fn(HWND, *const u16) -> isize;
type FnOpenDpi = unsafe extern "system" fn(HWND, *const u16, u32) -> isize;
type FnOpenEx = unsafe extern "system" fn(HWND, *const u16, u32) -> isize;
type FnBg = unsafe extern "system" fn(isize, HDC, i32, i32, *const RECT, *const RECT) -> i32;
type FnText = unsafe extern "system" fn(isize, HDC, i32, i32, *const u16, i32, u32, u32, *const RECT) -> i32;
type FnBgEx = unsafe extern "system" fn(isize, HDC, i32, i32, *const RECT, *const c_void) -> i32;
type FnColor = unsafe extern "system" fn(isize, i32, i32, i32, *mut u32) -> i32;
type FnTextEx = unsafe extern "system" fn(isize, HDC, i32, i32, *const u16, i32, u32, *mut RECT, *const Dttopts) -> i32;

#[repr(C)]
#[derive(Clone, Copy)]
struct Dttopts {
    size: u32,
    flags: u32,
    cr_text: u32,
    cr_border: u32,
    cr_shadow: u32,
    text_shadow_type: i32,
    shadow_offset: POINT,
    border_size: i32,
    font_prop_id: i32,
    color_prop_id: i32,
    state_id: i32,
    apply_overlay: BOOL,
    glow_size: i32,
    callback: *const c_void,
    lparam: LPARAM,
}
const DTT_TEXTCOLOR: u32 = 1;

struct Hooks {
    open: Option<RawDetour>,
    open_dpi: Option<RawDetour>,
    open_ex: Option<RawDetour>,
    bg: Option<RawDetour>,
    text: Option<RawDetour>,
    text_ex: Option<RawDetour>,
    text_ex_raw: Option<FnTextEx>,
    bg_ex: Option<RawDetour>,
    color: Option<RawDetour>,
    dwm: Option<RawDetour>,
    fill: Option<RawDetour>,
    patblt: Option<RawDetour>,
    frame_ctl: Option<RawDetour>,
}
unsafe impl Send for Hooks {}
unsafe impl Sync for Hooks {}

static HOOKS: OnceLock<Hooks> = OnceLock::new();
static MENU_THEMES: Mutex<Option<HashSet<isize>>> = Mutex::new(None);

unsafe fn is_menu_class(list: *const u16) -> bool {
    if list.is_null() {
        return false;
    }
    let mut n = 0;
    while *list.add(n) != 0 && n < 256 {
        n += 1;
    }
    let s = String::from_utf16_lossy(std::slice::from_raw_parts(list, n)).to_lowercase();
    s.split(';').any(|c| c.trim() == "menu" || c.trim().ends_with("::menu"))
}

fn remember(h: isize) {
    if h != 0 {
        if let Ok(mut g) = MENU_THEMES.lock() {
            g.get_or_insert_with(HashSet::new).insert(h);
        }
    }
}

unsafe fn is_menu_theme(h: isize, hdc: HDC) -> bool {
    if MENU_THEMES.lock().ok().and_then(|g| g.as_ref().map(|s| s.contains(&h))).unwrap_or(false) {
        return true;
    }
    // tema abierto antes de cargar la DLL: se reconoce por la ventana del menú ("#32768")
    let w = WindowFromDC(hdc);
    if w.is_null() {
        return false;
    }
    let mut cls = [0u16; 16];
    let n = GetClassNameW(w, cls.as_mut_ptr(), cls.len() as i32);
    let yes = String::from_utf16_lossy(&cls[..n.max(0) as usize]) == "#32768";
    if yes {
        remember(h);
    }
    yes
}

/// ¿Este hilo está dentro de un menú abierto? Sirve para reconocer temas del menú que se abrieron antes
/// de cargar la DLL y que Windows usa con un búfer en memoria (WindowFromDC no da la ventana del menú).
unsafe fn menu_mode() -> bool {
    let mut g: GUITHREADINFO = std::mem::zeroed();
    g.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
    GetGUIThreadInfo(GetCurrentThreadId(), &mut g) != 0 && g.flags & (GUI_INMENUMODE | GUI_POPUPMENUMODE) != 0
}

fn is_popup_part(p: i32) -> bool {
    matches!(p, MENU_POPUPBACKGROUND | MENU_POPUPBORDERS | MENU_POPUPGUTTER | MENU_POPUPITEM | MENU_POPUPSEPARATOR | MENU_POPUPITEMKBFOCUS | MENU_POPUPITEM_FOCUSABLE)
}

/// Llamada de dibujo que pertenece a un menú.
unsafe fn menu_call(th: isize, hdc: HDC, part: i32) -> bool {
    if is_menu_theme(th, hdc) {
        return true;
    }
    if is_popup_part(part) && menu_mode() {
        log(&format!("tema {th:#x} reconocido por modo menú (part {part})"));
        remember(th);
        return true;
    }
    false
}

unsafe extern "system" fn h_open(hwnd: HWND, list: *const u16) -> isize {
    let f: FnOpen = std::mem::transmute(HOOKS.get().unwrap().open.as_ref().unwrap().trampoline());
    let h = f(hwnd, list);
    if is_menu_class(list) {
        remember(h);
    }
    h
}
unsafe extern "system" fn h_open_dpi(hwnd: HWND, list: *const u16, dpi: u32) -> isize {
    let f: FnOpenDpi = std::mem::transmute(HOOKS.get().unwrap().open_dpi.as_ref().unwrap().trampoline());
    let h = f(hwnd, list, dpi);
    if is_menu_class(list) {
        remember(h);
    }
    h
}
unsafe extern "system" fn h_open_ex(hwnd: HWND, list: *const u16, flags: u32) -> isize {
    let f: FnOpenEx = std::mem::transmute(HOOKS.get().unwrap().open_ex.as_ref().unwrap().trampoline());
    let h = f(hwnd, list, flags);
    if is_menu_class(list) {
        remember(h);
    }
    h
}

/// En la imagen en memoria de un menú largo, lo que queda fuera de la vista: Windows pide todas las opciones.
unsafe fn hidden(hdc: HDC, r: &RECT) -> bool {
    glass::WHOLE_DC.get() == hdc as isize && RectVisible(hdc, r) == 0
}

unsafe extern "system" fn h_bg(th: isize, hdc: HDC, part: i32, state: i32, rc: *const RECT, clip: *const RECT) -> i32 {
    let orig: FnBg = std::mem::transmute(HOOKS.get().unwrap().bg.as_ref().unwrap().trampoline());
    let Some(c) = colors() else { return orig(th, hdc, part, state, rc, clip) };
    if rc.is_null() || !is_menu_part(part) || !menu_call(th, hdc, part) {
        if !rc.is_null() && is_menu_part(part) {
            log(&format!("bg sin reconocer: tema {th:#x} part {part} state {state}"));
        }
        return orig(th, hdc, part, state, rc, clip);
    }
    // Windows 10 vuelve a pedir el fondo del menú entero antes de cada opción, con un recorte a la zona de esa
    // opción. Sin respetarlo, el relleno borraba el texto de todas las opciones ya dibujadas (solo quedaba la
    // resaltada, la última en dibujarse).
    if !clip.is_null() {
        let cl = *clip;
        if DIAG {
            let r = *rc;
            log(&format!("  recorte en part {part}: rect {},{} {}x{} → recorte {},{} {}x{}", r.left, r.top, r.right - r.left, r.bottom - r.top, cl.left, cl.top, cl.right - cl.left, cl.bottom - cl.top));
        }
        let saved = SaveDC(hdc);
        IntersectClipRect(hdc, cl.left, cl.top, cl.right, cl.bottom);
        let res = h_bg(th, hdc, part, state, rc, std::ptr::null());
        RestoreDC(hdc, saved);
        return res;
    }
    let r = *rc;
    if hidden(hdc, &r) {
        return S_OK;
    }
    log(&format!("bg part {part} state {state}"));
    match part {
        MENU_POPUPITEM | MENU_POPUPITEM_FOCUSABLE | MENU_POPUPITEMKBFOCUS => {
            THEME_ITEM.set((r.left, false));
            THEME_KEY.set(part == MENU_POPUPITEMKBFOCUS);
        }
        MENU_POPUPCHECK | MENU_POPUPCHECKBACKGROUND => THEME_ITEM.set((THEME_ITEM.get().0, true)),
        _ => {}
    }
    match part {
        MENU_POPUPBACKGROUND | MENU_POPUPGUTTER => fill_popup(hdc, &r, &c, 0),
        MENU_POPUPBORDERS if c.glass => fill_popup(hdc, &r, &c, 0),
        MENU_POPUPBORDERS => {
            fill(hdc, &r, c.border);
            let inner = RECT { left: r.left + 1, top: r.top + 1, right: r.right - 1, bottom: r.bottom - 1 };
            fill(hdc, &inner, c.popup);
        }
        // con las flechas del teclado, Windows solo pide este contorno: con vidrio, la misma pastilla que con el ratón
        MENU_POPUPITEMKBFOCUS if c.glass => fill_hover(hdc, &r, &c, 0, 96),
        MENU_POPUPITEMKBFOCUS => {
            // contorno del foco de teclado: un borde fino del color de hover
            let b = CreateSolidBrush(c.popup_hover);
            FrameRect(hdc, &r, b);
            DeleteObject(b as HGDIOBJ);
        }
        MENU_POPUPITEM | MENU_POPUPITEM_FOCUSABLE => {
            SetTextColor(hdc, text_color(&c, part, state));
            // 1 normal, 2 hot, 3 disabled, 4 disabled hot
            if state == 2 || state == 4 {
                fill_hover(hdc, &r, &c, 0, 96);
            } else {
                fill_popup(hdc, &r, &c, 0);
            }
            if DIAG {
                log(&format!("  fondo de opción state {state} rect {},{} {}x{}: {}", r.left, r.top, r.right - r.left, r.bottom - r.top, dc_info(hdc, r.left + 2, r.top + 2).1));
            }
        }
        // fondo de la casilla de las opciones marcables (✓ Audio…): en Windows 11 ocupa la fila
        MENU_POPUPCHECKBACKGROUND => fill_popup(hdc, &r, &c, 0),
        MENU_POPUPSEPARATOR => {
            fill_popup(hdc, &r, &c, 0);
            let mid = (r.top + r.bottom) / 2;
            fill(hdc, &RECT { left: r.left, top: mid, right: r.right, bottom: mid + 1 }, c.border);
        }
        MENU_BARBACKGROUND => fill(hdc, &r, c.bar),
        MENU_BARITEM if c.glass && (state == 2 || state == 3) => glass::bar_item(hdc, &r, &c, GetDeviceCaps(hdc, LOGPIXELSY as i32).max(96) as f32 / 96.0, None),
        MENU_BARITEM => fill(hdc, &r, if state == 2 || state == 3 { c.bar_hover } else { c.bar }),
        _ => return orig(th, hdc, part, state, rc, clip),
    }
    S_OK
}

fn text_color(c: &Colors, part: i32, state: i32) -> u32 {
    let (disabled, hot) = if part == MENU_BARITEM { (state >= 4, state == 2 || state == 3) } else { (state == 3 || state == 4, state == 2) };
    if disabled && c.glass && part != MENU_BARITEM {
        glass::disabled(c)
    } else if disabled {
        c.text_disabled
    } else if c.glass && part != MENU_BARITEM && (hot || THEME_KEY.get()) {
        glass::on_accent(c)
    } else if hot {
        c.text_hover
    } else {
        c.text
    }
}

unsafe fn call_text_ex(th: isize, hdc: HDC, part: i32, state: i32, s: *const u16, n: i32, flags: u32, rc: *mut RECT, opts: *const Dttopts) -> i32 {
    let h = HOOKS.get().unwrap();
    let f: FnTextEx = match &h.text_ex {
        Some(d) => std::mem::transmute(d.trampoline()),
        None => h.text_ex_raw.unwrap(),
    };
    f(th, hdc, part, state, s, n, flags, rc, opts)
}

thread_local!(
    /// opción de menú que se está dibujando con el tema: su lado izquierdo y si lleva ✓
    static THEME_ITEM: std::cell::Cell<(i32, bool)> = const { std::cell::Cell::new((i32::MAX, false)) };
    /// esa opción es la señalada con el teclado
    static THEME_KEY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
);

/// Icono de una opción que dibuja Windows con el tema. AE abre los menús de clic derecho sin avisar a su ventana
/// (no hay WM_INITMENUPOPUP), así que sus opciones no pasan a owner-draw: el icono va en el hueco que Windows deja a
/// la izquierda del texto. Las opciones con ✓ se quedan con ella, que ocupa ese mismo sitio.
unsafe fn theme_icon(hdc: HDC, c: &Colors, part: i32, state: i32, s: *const u16, n: i32, flags: u32, rc: *const RECT) {
    let (left, checked) = THEME_ITEM.get();
    if !c.icons || checked || part == MENU_BARITEM || s.is_null() || rc.is_null() || flags & DT_CALCRECT != 0 {
        return;
    }
    let r = *rc;
    let dpi = GetDeviceCaps(hdc, LOGPIXELSY as i32).max(96);
    let sc = |v: i32| v * dpi / 96;
    // el atajo se dibuja aparte, más a la derecha
    if r.left < left.saturating_add(sc(20)) || r.left > left.saturating_add(sc(60)) {
        return;
    }
    let n = if n >= 0 { n as usize } else { (0..512).take_while(|i| *s.add(*i) != 0).count() };
    if n == 0 {
        return;
    }
    let at = RECT { left: r.left - sc(25), top: r.top, right: r.left - sc(7), bottom: r.bottom };
    glass::draw_icon(hdc, &at, icons::icon(std::slice::from_raw_parts(s, n), &[]), text_color(c, part, state), icon_side(dpi));
}

unsafe extern "system" fn h_text(th: isize, hdc: HDC, part: i32, state: i32, s: *const u16, n: i32, f1: u32, f2: u32, rc: *const RECT) -> i32 {
    let orig: FnText = std::mem::transmute(HOOKS.get().unwrap().text.as_ref().unwrap().trampoline());
    match colors() {
        Some(c) if is_item_part(part) && !rc.is_null() && menu_call(th, hdc, part) => {
            let mut o: Dttopts = std::mem::zeroed();
            o.size = std::mem::size_of::<Dttopts>() as u32;
            o.flags = DTT_TEXTCOLOR;
            o.cr_text = text_color(&c, part, state);
            let mut r = *rc;
            if f1 & DT_CALCRECT == 0 && hidden(hdc, &r) {
                return S_OK;
            }
            if DIAG {
                log(&format!("texto de menú (DrawThemeText) part {part} state {state} color {:#08x}: {}", o.cr_text, dc_info(hdc, r.left + 1, r.top + 1).1));
            }
            theme_icon(hdc, &c, part, state, s, n, f1, rc);
            call_text_ex(th, hdc, part, state, s, n, f1, &mut r, &o)
        }
        _ => {
            if DIAG && is_item_part(part) {
                log(&format!("texto de menú sin reconocer (DrawThemeText): tema {th:#x} part {part} state {state}"));
            }
            orig(th, hdc, part, state, s, n, f1, f2, rc)
        }
    }
}

unsafe extern "system" fn h_text_ex(th: isize, hdc: HDC, part: i32, state: i32, s: *const u16, n: i32, flags: u32, rc: *mut RECT, opts: *const Dttopts) -> i32 {
    match colors() {
        Some(c) if is_item_part(part) && menu_call(th, hdc, part) => {
            if !rc.is_null() && flags & DT_CALCRECT == 0 && hidden(hdc, &*rc) {
                return S_OK;
            }
            let mut o: Dttopts = if opts.is_null() {
                let mut z: Dttopts = std::mem::zeroed();
                z.size = std::mem::size_of::<Dttopts>() as u32;
                z
            } else {
                *opts
            };
            o.flags |= DTT_TEXTCOLOR;
            o.cr_text = text_color(&c, part, state);
            if DIAG && !rc.is_null() {
                log(&format!("texto de menú (DrawThemeTextEx) part {part} state {state} opciones {:#x} color {:#08x}: {}", o.flags, o.cr_text, dc_info(hdc, (*rc).left + 1, (*rc).top + 1).1));
            }
            theme_icon(hdc, &c, part, state, s, n, flags, rc);
            call_text_ex(th, hdc, part, state, s, n, flags, rc, &o)
        }
        _ => {
            if DIAG && is_item_part(part) {
                log(&format!("texto de menú sin reconocer (DrawThemeTextEx): tema {th:#x} part {part} state {state}"));
            }
            call_text_ex(th, hdc, part, state, s, n, flags, rc, opts)
        }
    }
}

const TMT_TEXTCOLOR: i32 = 3803;

unsafe extern "system" fn h_color(th: isize, part: i32, state: i32, prop: i32, out: *mut u32) -> i32 {
    let orig: FnColor = std::mem::transmute(HOOKS.get().unwrap().color.as_ref().unwrap().trampoline());
    if prop == TMT_TEXTCOLOR { log(&format!("color part {part} state {state}")); }
    if let Some(c) = colors() {
        if prop == TMT_TEXTCOLOR && is_item_part(part) && !out.is_null() {
            let known = MENU_THEMES.lock().ok().and_then(|g| g.as_ref().map(|s| s.contains(&th))).unwrap_or(false) || (part != MENU_BARITEM && menu_mode());
            if known {
                *out = text_color(&c, part, state);
                return S_OK;
            }
        }
    }
    orig(th, part, state, prop, out)
}

unsafe extern "system" fn h_bg_ex(th: isize, hdc: HDC, part: i32, state: i32, rc: *const RECT, opts: *const c_void) -> i32 {
    let orig: FnBgEx = std::mem::transmute(HOOKS.get().unwrap().bg_ex.as_ref().unwrap().trampoline());
    if colors().is_some() && !rc.is_null() && is_menu_part(part) && menu_call(th, hdc, part) {
        // DTBGOPTS: el recorte va dentro de las opciones (DTBG_CLIPRECT)
        #[repr(C)]
        struct BgOpts { size: u32, flags: u32, clip: RECT }
        let clip = if !opts.is_null() && (*(opts as *const BgOpts)).flags & 1 != 0 { &(*(opts as *const BgOpts)).clip as *const RECT } else { std::ptr::null() };
        return h_bg(th, hdc, part, state, rc, clip);
    }
    orig(th, hdc, part, state, rc, opts)
}

type FnDwmSet = unsafe extern "system" fn(HWND, u32, *const c_void, u32) -> i32;

/// AE fija él mismo el modo oscuro y los colores de la barra de título; aquí siempre ganan los nuestros.
unsafe extern "system" fn h_dwm_set(hwnd: HWND, attr: u32, pv: *const c_void, cb: u32) -> i32 {
    let orig: FnDwmSet = std::mem::transmute(HOOKS.get().unwrap().dwm.as_ref().unwrap().trampoline());
    if let Some(c) = colors() {
        let ours = match attr {
            DWMWA_CAPTION_COLOR | DWMWA_BORDER_COLOR => Some(title_colour(&c)),
            DWMWA_TEXT_COLOR => Some(c.title_text.unwrap_or(c.text)),
            _ => None,
        };
        if let Some(v) = ours {
            if cb == 4 && GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION {
                return orig(hwnd, attr, &v as *const u32 as *const c_void, 4);
            }
        }
        let r = orig(hwnd, attr, pv, cb);
        // al cambiar el modo oscuro Windows vuelve a sus colores: se reponen los nuestros
        if (attr == 19 || attr == 20) && GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION {
            for (a, v) in [(DWMWA_CAPTION_COLOR, title_colour(&c)), (DWMWA_TEXT_COLOR, c.title_text.unwrap_or(c.text)), (DWMWA_BORDER_COLOR, title_colour(&c))] {
                orig(hwnd, a, &v as *const u32 as *const c_void, 4);
            }
        }
        return r;
    }
    orig(hwnd, attr, pv, cb)
}

type FnFill = unsafe extern "system" fn(HDC, *const RECT, HBRUSH) -> i32;

/// Color de un pincel: los índices de color del sistema (COLOR_x + 1) o un pincel sólido.
unsafe fn brush_color(hbr: HBRUSH) -> Option<u32> {
    let v = hbr as usize;
    if v != 0 && v <= 31 {
        return Some(GetSysColor((v - 1) as i32));
    }
    let mut lb: LOGBRUSH = std::mem::zeroed();
    if GetObjectW(hbr as HGDIOBJ, std::mem::size_of::<LOGBRUSH>() as i32, &mut lb as *mut LOGBRUSH as *mut c_void) == 0 || lb.lbStyle != BS_SOLID {
        return None;
    }
    Some(lb.lbColor)
}

/// Windows 11 en modo oscuro rellena las opciones de algunos menús sin pasar por el tema, con sus propios grises
/// (#2B2B2B/#2C2C2C de fondo, #3D3D3D–#424242 al pasar el ratón). Dentro de una ventana de menú se cambian por los nuestros.
/// Relleno de Windows (sin pasar por el tema) que es el fondo de un menú: un gris suyo o el pincel que se le pone a los
/// menús largos por sus flechas. Con vidrio va el vidrio; si no, saldría un cuadro liso detrás del texto.
unsafe fn glass_instead(hdc: HDC, rc: &RECT, col: u32) -> bool {
    let Some(c) = colors().filter(|c| c.glass) else { return false };
    (if col == c.popup { in_menu(hdc) } else { menu_grey_swap(hdc, col) == Some(c.popup) }) && glass::fill(hdc, rc, 0)
}

/// Nuestro color en lugar de un gris de menú de Windows, si se dibuja en una ventana de menú.
unsafe fn menu_grey_swap(hdc: HDC, col: u32) -> Option<u32> {
    let c = colors()?;
    let (r, g, b) = ((col & 0xff) as i32, ((col >> 8) & 0xff) as i32, ((col >> 16) & 0xff) as i32);
    if (r - g).abs() > 2 || (g - b).abs() > 2 {
        return None;
    }
    let t = if (36..=50).contains(&r) {
        c.popup
    } else if (58..=72).contains(&r) {
        c.popup_hover
    } else {
        return None;
    };
    in_menu(hdc).then_some(t)
}

unsafe fn in_menu(hdc: HDC) -> bool {
    let w = WindowFromDC(hdc);
    if w.is_null() {
        return menu_mode();
    }
    let mut cls = [0u16; 16];
    let n = GetClassNameW(w, cls.as_mut_ptr(), cls.len() as i32);
    String::from_utf16_lossy(&cls[..n.max(0) as usize]) == "#32768"
}

unsafe extern "system" fn h_fill(hdc: HDC, rc: *const RECT, hbr: HBRUSH) -> i32 {
    let orig: FnFill = std::mem::transmute(HOOKS.get().unwrap().fill.as_ref().unwrap().trampoline());
    let col = brush_color(hbr);
    if !rc.is_null() && col.is_some_and(|col| glass_instead(hdc, &*rc, col)) {
        return 1;
    }
    if let Some(t) = col.and_then(|col| menu_grey_swap(hdc, col)) {
        return orig(hdc, rc, popup_brush_any(t));
    }
    orig(hdc, rc, hbr)
}

type FnPatBlt = unsafe extern "system" fn(HDC, i32, i32, i32, i32, u32) -> i32;

/// La franja junto al borde derecho de algunos submenús se rellena con PatBlt y el pincel del DC.
unsafe extern "system" fn h_patblt(hdc: HDC, x: i32, y: i32, w: i32, h: i32, rop: u32) -> i32 {
    let orig: FnPatBlt = std::mem::transmute(HOOKS.get().unwrap().patblt.as_ref().unwrap().trampoline());
    if rop == PATCOPY {
        let cur = GetCurrentObject(hdc, OBJ_BRUSH as u32) as HBRUSH;
        let col = brush_color(cur);
        if col.is_some_and(|col| glass_instead(hdc, &RECT { left: x, top: y, right: x + w, bottom: y + h }, col)) {
            return 1;
        }
        if let Some(t) = col.and_then(|col| menu_grey_swap(hdc, col)) {
            let old = SelectObject(hdc, popup_brush_any(t) as HGDIOBJ);
            let r = orig(hdc, x, y, w, h, rop);
            SelectObject(hdc, old);
            return r;
        }
    }
    orig(hdc, x, y, w, h, rop)
}

/// Pinceles sólidos de nuestros colores (se crean una vez por color).
unsafe fn popup_brush_any(c: u32) -> HBRUSH {
    static BR: Mutex<Option<HashMap<u32, isize>>> = Mutex::new(None);
    let mut g = BR.lock().unwrap();
    let m = g.get_or_insert_with(HashMap::new);
    *m.entry(c).or_insert_with(|| CreateSolidBrush(c) as isize) as HBRUSH
}

unsafe fn fill_hook() -> Option<RawDetour> {
    let name = wide("user32.dll");
    let m = GetModuleHandleW(name.as_ptr());
    if m.is_null() {
        return None;
    }
    let f = GetProcAddress(m, c"FillRect".as_ptr() as *const u8)?;
    RawDetour::new(f as *const (), h_fill as *const ()).ok()
}

type FnFrameCtl = unsafe extern "system" fn(HDC, *mut RECT, u32, u32) -> i32;

/// Flechas de desplazamiento de los menús largos: Windows las dibuja con DrawFrameControl (aspecto clásico, un
/// cuadro claro con la flecha gris), a veces fuera de los mensajes de la ventana. Se dibujan con el tema.
unsafe extern "system" fn h_frame_ctl(hdc: HDC, rc: *mut RECT, kind: u32, state: u32) -> i32 {
    let orig: FnFrameCtl = std::mem::transmute(HOOKS.get().unwrap().frame_ctl.as_ref().unwrap().trampoline());
    const DFC_MENU_: u32 = 2;
    const UP: u32 = 0x0008;
    const DOWN: u32 = 0x0010;
    const INACTIVE: u32 = 0x0100;
    if kind != DFC_MENU_ || state & (UP | DOWN) == 0 || rc.is_null() {
        return orig(hdc, rc, kind, state);
    }
    let Some(c) = colors() else { return orig(hdc, rc, kind, state) };
    // solo en las ventanas de menú
    let w = WindowFromDC(hdc);
    let mut cls = [0u16; 16];
    let n = if w.is_null() { 0 } else { GetClassNameW(w, cls.as_mut_ptr(), cls.len() as i32) };
    // a veces Windows dibuja el menú en un búfer en memoria y el DC no da la ventana: vale estar dentro de un menú
    if String::from_utf16_lossy(&cls[..n.max(0) as usize]) != "#32768" && !menu_mode() {
        return orig(hdc, rc, kind, state);
    }
    let r = *rc;
    fill(hdc, &r, c.popup);
    // tamaño según el cuadro de la flecha (sigue la escala de la pantalla sin necesitar la ventana)
    let side = (r.bottom - r.top).min(r.right - r.left).max(8);
    let sc = |v: i32| v * side / 16;
    let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
    let (hw, t) = (sc(4), sc(2));
    let pts = if state & UP != 0 {
        [POINT { x: cx - hw, y: cy + t }, POINT { x: cx, y: cy - t }, POINT { x: cx + hw, y: cy + t }]
    } else {
        [POINT { x: cx - hw, y: cy - t }, POINT { x: cx, y: cy + t }, POINT { x: cx + hw, y: cy - t }]
    };
    poly(hdc, &pts, if state & INACTIVE != 0 { c.text_disabled } else { c.text }, sc(1).max(1) + 1);
    log(&format!("flecha DrawFrameControl {state:#x}"));
    1
}

unsafe fn frame_ctl_hook() -> Option<RawDetour> {
    let name = wide("user32.dll");
    let m = GetModuleHandleW(name.as_ptr());
    if m.is_null() {
        return None;
    }
    let f = GetProcAddress(m, c"DrawFrameControl".as_ptr() as *const u8)?;
    RawDetour::new(f as *const (), h_frame_ctl as *const ()).ok()
}

unsafe fn patblt_hook() -> Option<RawDetour> {
    let name = wide("gdi32.dll");
    let m = GetModuleHandleW(name.as_ptr());
    if m.is_null() {
        return None;
    }
    let f = GetProcAddress(m, c"PatBlt".as_ptr() as *const u8)?;
    RawDetour::new(f as *const (), h_patblt as *const ()).ok()
}

unsafe fn dwm_hook() -> Option<RawDetour> {
    let name = wide("dwmapi.dll");
    let mut m = GetModuleHandleW(name.as_ptr());
    if m.is_null() {
        m = LoadLibraryW(name.as_ptr());
    }
    let f = GetProcAddress(m, c"DwmSetWindowAttribute".as_ptr() as *const u8)?;
    RawDetour::new(f as *const (), h_dwm_set as *const ()).ok()
}

unsafe fn install_hooks() {
    let name = wide("uxtheme.dll");
    let mut m = GetModuleHandleW(name.as_ptr());
    if m.is_null() {
        m = LoadLibraryW(name.as_ptr());
    }
    if m.is_null() {
        return;
    }
    let addr = |n: &str| -> Option<*const ()> {
        let c = std::ffi::CString::new(n).ok()?;
        GetProcAddress(m, c.as_ptr() as *const u8).map(|f| f as *const ())
    };
    let det = |n: &str, to: *const ()| -> Option<RawDetour> {
        let d = RawDetour::new(addr(n)?, to).ok()?;
        Some(d)
    };
    let hooks = Hooks {
        open: det("OpenThemeData", h_open as *const ()),
        open_dpi: det("OpenThemeDataForDpi", h_open_dpi as *const ()),
        open_ex: det("OpenThemeDataEx", h_open_ex as *const ()),
        bg: det("DrawThemeBackground", h_bg as *const ()),
        text: det("DrawThemeText", h_text as *const ()),
        text_ex: det("DrawThemeTextEx", h_text_ex as *const ()),
        text_ex_raw: addr("DrawThemeTextEx").map(|p| std::mem::transmute::<*const (), FnTextEx>(p)),
        bg_ex: det("DrawThemeBackgroundEx", h_bg_ex as *const ()),
        color: det("GetThemeColor", h_color as *const ()),
        dwm: dwm_hook(),
        fill: fill_hook(),
        patblt: patblt_hook(),
        frame_ctl: frame_ctl_hook(),
    };
    if HOOKS.set(hooks).is_err() {
        return;
    }
    let h = HOOKS.get().unwrap();
    for d in [&h.open, &h.open_dpi, &h.open_ex, &h.bg, &h.text, &h.text_ex, &h.bg_ex, &h.color, &h.dwm, &h.fill, &h.patblt, &h.frame_ctl].into_iter().flatten() {
        let _ = d.enable();
    }
}

// ── barra de título

const DWMWA_BORDER_COLOR: u32 = 34;
const DWMWA_CAPTION_COLOR: u32 = 35;
const DWMWA_TEXT_COLOR: u32 = 36;
const DWMWA_COLOR_DEFAULT: u32 = 0xFFFF_FFFF;

/// Color de la barra de título. Photoshop dibuja la suya con el tono de los paneles y solo deja a Windows la zona de los
/// botones: con otro tono se veía un recuadro.
fn title_colour(c: &Colors) -> u32 {
    if is_photoshop() { c.popup } else { c.title.unwrap_or(c.bar) }
}

unsafe fn paint_title(hwnd: HWND, c: Option<&Colors>) {
    let (cap, txt, brd) = match c {
        Some(c) => (title_colour(c), c.title_text.unwrap_or(c.text), title_colour(c)),
        None => (DWMWA_COLOR_DEFAULT, DWMWA_COLOR_DEFAULT, DWMWA_COLOR_DEFAULT),
    };
    for (a, v) in [(DWMWA_CAPTION_COLOR, cap), (DWMWA_TEXT_COLOR, txt), (DWMWA_BORDER_COLOR, brd)] {
        let hr = DwmSetWindowAttribute(hwnd, a, &v as *const u32 as *const c_void, 4);
        log(&format!("dwm attr {a} = {v:#x} -> {hr:#x}"));
    }
}

// ── bucle: ventanas nuevas y cambios de colores

unsafe extern "system" fn enum_cb(hwnd: HWND, lp: LPARAM) -> BOOL {
    let v = &mut *(lp as *mut Vec<isize>);
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == GetCurrentProcessId() && IsWindowVisible(hwnd) != 0 {
        v.push(hwnd as isize);
    }
    1
}

fn load_config() -> Option<(Colors, Option<Colors>)> {
    let b = std::fs::read(config_path()).ok()?;
    let mut c: Config = serde_json::from_slice(&b).ok()?;
    // esta versión de AE puede llevar un tema distinto del de las demás
    if let Some(own) = ae_id().and_then(|id| c.versions.remove(id)) {
        // el vidrio y los iconos son ajustes de AeTint, no del tema
        let (glass, icons, glass_title, flat_title) = (c.glass, c.icons, c.glass_title, c.flat_title);
        c = own;
        (c.glass, c.icons, c.glass_title, c.flat_title) = (glass, icons, glass_title, flat_title);
    }
    // de momento, solo en After Effects
    if !is_ae() {
        (c.glass, c.icons, c.glass_title, c.flat_title) = (false, false, false, false);
    }
    let dark = Colors::from(&c)?;
    let light = c.light.as_deref().and_then(Colors::from).map(|mut l| {
        l.enabled = dark.enabled;
        l.glass = dark.glass;
        l.icons = dark.icons;
        l.glass_title = dark.glass_title;
        l.flat_title = dark.flat_title;
        l
    });
    Some((dark, light))
}

fn exe_name() -> String {
    std::env::current_exe().ok().and_then(|p| Some(p.file_name()?.to_string_lossy().to_lowercase())).unwrap_or_default()
}

/// ¿After Effects? (si no, Premiere Pro, Media Encoder o Photoshop)
fn is_ae() -> bool {
    static AE: OnceLock<bool> = OnceLock::new();
    *AE.get_or_init(|| !exe_name().starts_with("adobe ") && !is_photoshop())
}

fn is_photoshop() -> bool {
    static PS: OnceLock<bool> = OnceLock::new();
    *PS.get_or_init(|| exe_name() == "photoshop.exe")
}

/// Carpeta del programa ("Support Files" en After Effects).
fn support_dir() -> Option<std::path::PathBuf> {
    std::env::current_exe().ok()?.parent().map(|p| p.to_path_buf())
}

/// El mismo identificador que usa AeTint: "Adobe After Effects 2026" → "adobe-after-effects-2026".
fn ae_id() -> Option<&'static str> {
    static ID: OnceLock<Option<String>> = OnceLock::new();
    ID.get_or_init(|| {
        let dir = support_dir()?;
        // Premiere y Media Encoder no tienen "Support Files": el ejecutable está en la carpeta de la versión
        let dir = if is_ae() { dir.parent()?.to_path_buf() } else { dir };
        let name = dir.file_name()?.to_string_lossy().to_lowercase();
        Some(name.split(|c: char| !c.is_ascii_alphanumeric()).filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-"))
    })
    .as_deref()
}

/// Si Adobe actualizó esta versión y se llevó el tema, lo dice una vez y ofrece abrir AeTint. Un tema no cambia
/// el tamaño de AfterFXLib.dll; una actualización sí.
fn update_notice() -> Option<()> {
    let json = |n: &str| serde_json::from_slice::<serde_json::Value>(&std::fs::read(config_path().with_file_name(n)).ok()?).ok();
    let id = ae_id()?;
    let (lib, name) = match exe_name().as_str() {
        "adobe premiere pro.exe" => ("Adobe Premiere Pro.exe", "Premiere Pro"),
        "adobe media encoder.exe" => ("dvaui.dll", "Media Encoder"),
        "photoshop.exe" => ("Required/UIColors.txt", "Photoshop"),
        _ => ("AfterFXLib.dll", "After Effects"),
    };
    let was = json("state.json")?["applied"][id]["lib_size"].as_u64().filter(|n| *n > 0)?;
    let now = std::fs::metadata(support_dir()?.join(lib)).ok()?.len();
    let app = dll_dir()?.join("AeTint.exe");
    if was == now || !app.is_file() {
        return None;
    }
    // una sola vez por actualización
    let seen = config_path().with_file_name("update-notice.txt");
    let mark = format!("{id} {now}");
    let old = std::fs::read_to_string(&seen).unwrap_or_default();
    if old.lines().any(|l| l == mark) {
        return None;
    }
    std::fs::write(&seen, format!("{old}{mark}\n")).ok()?;
    let es = json("config.json").is_some_and(|c| c["lang"] == "es");
    let text = if es {
        format!("Adobe actualizó {name} y se perdió tu tema.\n\n¿Abrir AeTint para volver a ponerlo? Después cierra {name} y pulsa Reaplicar.")
    } else {
        format!("Adobe updated {name}, so your theme is gone.\n\nOpen AeTint to put it back? Then close {name} and press Reapply.")
    };
    let r = unsafe { MessageBoxW(std::ptr::null_mut(), wide(&text).as_ptr(), wide("AeTint").as_ptr(), MB_YESNO | MB_ICONINFORMATION | MB_SETFOREGROUND) };
    if r == IDYES {
        let _ = std::process::Command::new(app).spawn();
    }
    Some(())
}

fn log(msg: &str) {
    static ON: OnceLock<bool> = OnceLock::new();
    // se activa con la variable AETINT_MENU_LOG o con el archivo %LOCALAPPDATA%\AeTint\debug.flag; la versión de
    // diagnóstico (compilada con AETINT_DIAG) registra siempre, junto a la propia DLL (menu-log.txt)
    if !*ON.get_or_init(|| DIAG || std::env::var_os("AETINT_MENU_LOG").is_some() || config_path().with_file_name("debug.flag").is_file()) {
        return;
    }
    use std::io::Write;
    let path = if DIAG { dll_dir().map(|d| d.join("menu-log.txt")).unwrap_or_else(|| config_path().with_file_name("menu.log")) } else { config_path().with_file_name("menu.log") };
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let t = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_millis() % 100_000_000).unwrap_or(0);
        let _ = writeln!(f, "{t:>8} [{}] {msg}", unsafe { GetCurrentThreadId() });
    }
}

/// Versión de diagnóstico: registra siempre y deja el registro junto a la DLL.
const DIAG: bool = option_env!("AETINT_DIAG").is_some();

/// Carpeta de esta DLL.
fn dll_dir() -> Option<std::path::PathBuf> {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT};
    unsafe {
        let mut h = std::ptr::null_mut();
        if GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, dll_dir as *const () as *const u16, &mut h) == 0 {
            return None;
        }
        let mut buf = [0u16; 1024];
        let n = GetModuleFileNameW(h, buf.as_mut_ptr(), buf.len() as u32) as usize;
        std::path::PathBuf::from(String::from_utf16_lossy(&buf[..n])).parent().map(|p| p.to_path_buf())
    }
}

/// Versión real de Windows (RtlGetVersion no miente como GetVersionEx).
fn windows_build() -> u32 {
    static BUILD: OnceLock<u32> = OnceLock::new();
    *BUILD.get_or_init(|| windows_version().split("build ").nth(1).and_then(|s| s.split(' ').next()?.parse().ok()).unwrap_or(0))
}

fn windows_version() -> String {
    #[repr(C)]
    struct Osv { size: u32, major: u32, minor: u32, build: u32, platform: u32, csd: [u16; 128] }
    unsafe {
        let ntdll = GetModuleHandleW(wide("ntdll.dll").as_ptr());
        let Some(f) = GetProcAddress(ntdll, c"RtlGetVersion".as_ptr() as *const u8) else { return "?".into() };
        let f: unsafe extern "system" fn(*mut Osv) -> i32 = std::mem::transmute(f);
        let mut v: Osv = std::mem::zeroed();
        v.size = std::mem::size_of::<Osv>() as u32;
        f(&mut v);
        format!("{}.{} build {}{}", v.major, v.minor, v.build, if v.build >= 22000 { " (Windows 11)" } else { " (Windows 10)" })
    }
}

/// Título y barra de menús de una ventana de AE. Se llama en cuanto Windows avisa de que la ventana se crea o se
/// muestra (antes de su primer dibujo: sin el destello de la barra nativa) y, como respaldo, desde el sondeo.
unsafe fn setup_window(hwnd: HWND, c: Option<&Colors>) {
    let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
    if style & WS_CAPTION == WS_CAPTION {
        paint_title(hwnd, c);
    }
    hook_thread(hwnd);
    let menu = GetMenu(hwnd);
    if !menu.is_null() {
        subclass(hwnd);
        DrawMenuBar(hwnd);
        if is_ae() {
            // la tira tiene que nacer en el hilo de la ventana
            PostMessageW(hwnd, WM_NULL, titlebar::ASK, 0);
        }
    }
}

/// Ventana de AE creada o mostrada: se prepara al momento (fuera del sondeo, que tarda hasta 250 ms).
unsafe extern "system" fn on_window_event(_: HWINEVENTHOOK, _ev: u32, hwnd: HWND, id_object: i32, _: i32, _: u32, _: u32) {
    if id_object != 0 || hwnd.is_null() || !GetParent(hwnd).is_null() {
        return;
    }
    let Some(c) = colors() else { return };
    if GetMenu(hwnd).is_null() && GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION != WS_CAPTION {
        return;
    }
    setup_window(hwnd, Some(&c));
}

fn worker() {
    if WORKER_STARTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    log(&format!("worker: inicia (pid {}), Windows {}, diagnóstico {DIAG}", unsafe { GetCurrentProcessId() }, windows_version()));
    unsafe {
        install_hooks();
        log("worker: enganches de tema instalados");
        // los nombres de las opciones en el idioma de AE, para sus iconos
        if let Some(l) = support_dir().filter(|_| is_ae()).and_then(|d| icons::load_language(&d)) {
            log(&format!("idioma de los menús: {l}"));
        }
        install_popup_hook();
    }
    log(&format!("hooks: {}", HOOKS.get().map(|h| format!("open={} dpi={} ex={} bg={} text={} textex={}", h.open.is_some(), h.open_dpi.is_some(), h.open_ex.is_some(), h.bg.is_some(), h.text.is_some(), h.text_ex.is_some())).unwrap_or_default()));
    let mut last_mtime: Option<SystemTime> = None;
    let mut seen: HashSet<isize> = HashSet::new();
    let mut seen_title: HashSet<isize> = HashSet::new();
    let mut tick: u32 = 0;
    let prefs = if is_ae() { ae_prefs_path() } else { None };
    log(&format!("preferencias de AE: {:?}", prefs));
    let mut prefs_mtime: Option<SystemTime> = None;
    loop {
        // brillo de AE (Light → colores claros); se relee si AE guarda sus preferencias
        let mut brightness_changed = false;
        if let Some(p) = &prefs {
            let m = std::fs::metadata(p).and_then(|m| m.modified()).ok();
            if m != prefs_mtime {
                prefs_mtime = m;
                if let Some(b) = ae_brightness(p) {
                    brightness_changed = set_light_mode(b > 0.5);
                    if brightness_changed {
                        seen_title.clear();
                    }
                }
            }
        }
        if !is_ae() {
            brightness_changed |= LIGHT_CHANGED.swap(false, std::sync::atomic::Ordering::Relaxed);
            if brightness_changed {
                seen_title.clear();
            }
        }
        let mtime = std::fs::metadata(config_path()).and_then(|m| m.modified()).ok();
        let changed = mtime != last_mtime;
        if changed {
            last_mtime = mtime;
            if let Ok(mut g) = COLORS.write() {
                *g = load_config();
            }
            seen.clear();
        }
        let c = colors();
        tick = tick.wrapping_add(1);
        if tick % 8 == 0 {
            seen_title.clear();
        }
        let mut wins: Vec<isize> = Vec::new();
        unsafe {
            EnumWindows(Some(enum_cb), &mut wins as *mut _ as LPARAM);
            for &w in &wins {
                let hwnd = w as HWND;
                if brightness_changed && !GetMenu(hwnd).is_null() {
                    DrawMenuBar(hwnd);
                    RedrawWindow(hwnd, std::ptr::null(), std::ptr::null_mut(), RDW_FRAME | RDW_INVALIDATE);
                }
                if !is_ae() && GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION {
                    SendNotifyMessageW(hwnd, WM_NULL, ASK_LIGHT, 0);
                }
                if !is_ae() && c.is_some() && !GetMenu(hwnd).is_null() {
                    subclass(hwnd);
                }
                if !seen_title.contains(&w) {
                    seen_title.insert(w);
                    if GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION {
                        paint_title(hwnd, c.as_ref());
                    }
                }
                if seen.contains(&w) {
                    continue;
                }
                seen.insert(w);
                log(&format!("win {w:#x} style {:#x} menu {:?} colors {}", GetWindowLongW(hwnd, GWL_STYLE) as u32, GetMenu(hwnd), c.is_some()));
                setup_window(hwnd, c.as_ref());
                RedrawWindow(hwnd, std::ptr::null(), std::ptr::null_mut(), RDW_FRAME | RDW_INVALIDATE | RDW_ALLCHILDREN);
            }
        }
        seen.retain(|w| wins.contains(w));
        // con AE ya abierto (unos 25 s), en su propio hilo: el aviso espera respuesta
        if tick == 90 {
            std::thread::spawn(update_notice);
        }
        // los primeros 20 s (arranque de AE) más a menudo; luego basta con menos
        if tick < 80 {
            unsafe { hook_all_threads() };
            std::thread::sleep(Duration::from_millis(250));
        } else {
            std::thread::sleep(Duration::from_millis(700));
        }
    }
}

#[no_mangle]
pub unsafe extern "system" fn DllMain(module: HINSTANCE, reason: u32, _: *mut c_void) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        DisableThreadLibraryCalls(module);
        MODULE.store(module as isize, std::sync::atomic::Ordering::Relaxed);
        // con la inyección este hilo arranca bien; cargada muy pronto (desde AeTint.aex) puede no llegar a
        // correr, y por eso el plugin llama además a aetint_start
        std::thread::spawn(worker);
    }
    1
}

/// Arranca el trabajo de la DLL desde fuera de DllMain (lo llama el plugin AeTint.aex tras cargarla).
#[no_mangle]
pub extern "C" fn aetint_start() {
    log("aetint_start: llamada por el plugin");
    std::thread::spawn(worker);
}

/// Solo un hilo de trabajo, aunque se lance desde DllMain y desde aetint_start.
static WORKER_STARTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(test)]
mod tests {
    use super::*;

    /// Cada versión de AE lee su juego de colores. El binario de pruebas se copia como
    /// `…/Adobe After Effects 2026/Support Files/AfterFX.exe`, con LOCALAPPDATA en una carpeta con menu.json.
    #[test]
    #[ignore]
    fn picks_its_own_version() {
        let id = ae_id().unwrap();
        let (dark, _) = load_config().unwrap();
        println!("ID {id} popup {:06X} enabled {}", dark.popup, dark.enabled);
    }

    /// El aviso de actualización (enseña un cuadro de verdad).
    #[test]
    #[ignore]
    fn notice() {
        println!("NOTICE {:?}", update_notice());
    }
}
