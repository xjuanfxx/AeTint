//! Ventana con un menú Win32 como el de After Effects (barra + desplegables, modo oscuro del sistema).
//! Argumentos: [--dll ruta] [--open] [--menu N] [--late] [--x N] [--back imagen.bmp]
//!   --open    abre el menú N (0 = File) a los 2,5 s
//!   --quiet   lo abre como AE los de clic derecho: lo dibuja Windows con el tema
//!   --long    «Help» con 90 opciones: no cabe y lleva flechas
//!   --late    abre y cierra el menú una vez ANTES de cargar la DLL (como cuando se inyecta en AE ya abierto)
#![windows_subsystem = "windows"]

use std::ptr::null;
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

struct Opts {
    dll: Option<String>,
    menu: i32,
    /// imagen de fondo (BMP), para tener algo detrás de los menús
    back: isize,
}
static OPTS: OnceLock<Opts> = OnceLock::new();

unsafe fn open_menu(h: HWND) {
    SetForegroundWindow(h);
    let bar = GetMenu(h);
    let i = OPTS.get().map(|o| o.menu).unwrap_or(0);
    let mut r: RECT = std::mem::zeroed();
    GetMenuItemRect(h, bar, i as u32, &mut r);
    // --quiet: sin avisar a la ventana (WM_INITMENUPOPUP), como AE en sus menús de clic derecho
    let quiet = if std::env::args().any(|a| a == "--quiet") { TPM_NONOTIFY } else { 0 };
    TrackPopupMenuEx(GetSubMenu(bar, i), TPM_LEFTALIGN | TPM_TOPALIGN | quiet, r.left, r.bottom, h, std::ptr::null());
}

unsafe extern "system" fn proc_(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_TIMER => {
            KillTimer(h, wp);
            match wp {
                1 | 10 => open_menu(h),
                // --arrow: desplaza la lista abierta como un clic en su flecha (sin mover el ratón)
                20 => {
                    let (mut pop, mut pid) = (std::ptr::null_mut(), 0);
                    loop {
                        pop = FindWindowExW(std::ptr::null_mut(), pop, w("#32768").as_ptr(), null());
                        GetWindowThreadProcessId(pop, &mut pid);
                        if pop.is_null() || pid == std::process::id() && IsWindowVisible(pop) != 0 {
                            break;
                        }
                    }
                    if !pop.is_null() && pid == std::process::id() {
                        // MN_BUTTONDOWN en la flecha de abajo
                        SendMessageW(pop, 0x1ED, 0xFFFF_FFFC, 0);
                    }
                    SetTimer(h, 20, 60, None);
                }
                11 => {
                    EndMenu();
                }
                12 => {
                    if let Some(d) = OPTS.get().and_then(|o| o.dll.clone()) {
                        LoadLibraryW(w(&d).as_ptr());
                    }
                }
                _ => {}
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(h, &mut ps);
            let b = CreateSolidBrush(0x00262626);
            FillRect(dc, &ps.rcPaint, b);
            DeleteObject(b as HGDIOBJ);
            if let Some(back) = OPTS.get().map(|o| o.back).filter(|b| *b != 0) {
                let mdc = CreateCompatibleDC(dc);
                let old = SelectObject(mdc, back as HGDIOBJ);
                BitBlt(dc, 0, 0, 4000, 4000, mdc, 0, 0, SRCCOPY);
                SelectObject(mdc, old);
                DeleteDC(mdc);
            }
            EndPaint(h, &ps);
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

fn main() {
    unsafe {
        // con imagen de fondo: a tamaño real, como AE, y por encima de todo (el vidrio toma lo que haya detrás)
        let back = std::env::args().any(|a| a == "--back");
        if back {
            SetProcessDPIAware();
        }
        // modo oscuro de menús como el resto de apps (uxtheme ordinal 135: SetPreferredAppMode)
        let ux = LoadLibraryW(w("uxtheme.dll").as_ptr());
        if let Some(f) = GetProcAddress(ux, 135 as *const u8) {
            let f: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(f);
            f(2);
        }
        let inst = GetModuleHandleW(null());
        let cls = w("AeTintMenuTest");
        let wc = WNDCLASSW { lpfnWndProc: Some(proc_), hInstance: inst, lpszClassName: cls.as_ptr(), hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW), ..std::mem::zeroed() };
        RegisterClassW(&wc);

        let bar = CreateMenu();
        let add_popup = |title: &str, items: &[(&str, u32)]| {
            let p = CreatePopupMenu();
            for (i, (t, flags)) in items.iter().enumerate() {
                if *t == "-" {
                    AppendMenuW(p, MF_SEPARATOR, 0, null());
                } else {
                    AppendMenuW(p, MF_STRING | flags, 100 + i, w(t).as_ptr());
                }
            }
            AppendMenuW(bar, MF_POPUP, p as usize, w(title).as_ptr());
            p
        };
        let file = add_popup("&File", &[("&New\tCtrl+N", 0), ("&Open Project...\tCtrl+O", 0), ("-", 0), ("Save &As", MF_GRAYED), ("-", 0), ("E&xit", 0)]);
        let sub = CreatePopupMenu();
        AppendMenuW(sub, MF_STRING, 300, w("Composition...").as_ptr());
        AppendMenuW(sub, MF_STRING | MF_CHECKED, 301, w("Solid...").as_ptr());
        AppendMenuW(file, MF_POPUP, sub as usize, w("Import").as_ptr());
        add_popup("&Edit", &[("&Undo\tCtrl+Z", 0), ("&Redo", MF_GRAYED), ("-", 0), ("Cu&t", 0), ("&Copy", 0)]);
        for t in ["&Composition", "&Layer"] {
            add_popup(t, &[("Item 1", 0), ("Item 2", 0)]);
        }
        // Effect: muchas categorías en columnas (MF_MENUBARBREAK), como el de After Effects
        let fx = CreatePopupMenu();
        AppendMenuW(fx, MF_STRING, 500, w("Effect Controls\tF3").as_ptr());
        AppendMenuW(fx, MF_STRING, 501, w("Last Effect\tCtrl+Alt+Shift+E").as_ptr());
        AppendMenuW(fx, MF_STRING | MF_GRAYED, 502, w("Manage Effects...").as_ptr());
        AppendMenuW(fx, MF_SEPARATOR, 0, null());
        let real = ["3D Channel", "Audio", "Blur && Sharpen", "Boris FX Mocha", "Channel", "Cinema 4D", "Color Correction", "Distort", "Expression Controls", "Generate", "Immersive Video", "Keying",
            "Matte", "Noise && Grain", "Obsolete", "Perspective", "Simulation", "Stylize", "Text", "Time", "Transition", "Utility"];
        for i in 0..48 {
            let cat = CreatePopupMenu();
            AppendMenuW(cat, MF_STRING, 1000 + i * 10, w("Effect A").as_ptr());
            AppendMenuW(cat, MF_STRING, 1001 + i * 10, w("Effect B").as_ptr());
            let brk = if i == 44 { MF_MENUBARBREAK } else { 0 };
            AppendMenuW(fx, MF_POPUP | brk, cat as usize, w(&real.get(i).map_or(format!("Category {}", i + 1), |t| t.to_string())).as_ptr());
        }
        AppendMenuW(bar, MF_POPUP, fx as usize, w("Effec&t").as_ptr());
        for t in ["&Animation", "&View"] {
            add_popup(t, &[("Item 1", 0), ("Item 2", 0)]);
        }
        let win = add_popup("&Window", &[("Align", 0), ("Audio\tCtrl+4", 0), ("Brushes\tCtrl+9", 0), ("Character\tCtrl+6", 0), ("Content-Aware Fill", 0), ("Effects && Presets\tCtrl+5", MF_CHECKED), ("Info\tCtrl+2", 0),
            ("Libraries", MF_CHECKED), ("Lumetri Scopes", 0), ("Mask Interpolation", 0), ("Media Browser", 0), ("Motion Sketch", 0), ("Paint\tCtrl+8", 0), ("Preview\tCtrl+3", MF_GRAYED), ("Smoother", 0),
            ("Tracker", 0), ("Wiggler", 0), ("-", 0), ("Render Queue\tCtrl+Alt+0", 0), ("Timeline: Comp 1", MF_CHECKED)]);
        let ext = CreatePopupMenu();
        for (i, t) in ["Flow", "MoBar", "MoBar - Easing", "Motion Tools", "Overlord"].iter().enumerate() {
            AppendMenuW(ext, MF_STRING | if i == 1 { MF_CHECKED } else { 0 }, 400 + i, w(t).as_ptr());
        }
        AppendMenuW(win, MF_POPUP, ext as usize, w("Extensions").as_ptr());
        // --long: «Help» no cabe en la pantalla (flechas de desplazamiento), como las listas de efectos de algunos plugins
        if std::env::args().any(|a| a == "--long") {
            let names: Vec<String> = (1..=90).map(|i| format!("S_Dissolve Blur {i}")).collect();
            add_popup("&Help", &names.iter().map(|n| (n.as_str(), 0)).collect::<Vec<_>>());
        } else {
            add_popup("&Help", &[("Item 1", 0), ("Item 2", 0)]);
        }

        let args: Vec<String> = std::env::args().collect();
        let arg = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1).cloned());
        let flag = |k: &str| args.iter().any(|a| a == k);
        let x: i32 = arg("--x").and_then(|v| v.parse().ok()).unwrap_or(200);
        let late = flag("--late");
        let image = arg("--back").map_or(0, |f| LoadImageW(std::ptr::null_mut(), w(&f).as_ptr(), IMAGE_BITMAP, 0, 0, LR_LOADFROMFILE) as isize);
        let _ = OPTS.set(Opts { back: image, dll: arg("--dll"), menu: arg("--menu").and_then(|v| v.parse().ok()).unwrap_or(0) });
        let hwnd = CreateWindowExW(if back { WS_EX_TOPMOST } else { 0 }, cls.as_ptr(), w("AeTint · prueba de menús").as_ptr(), WS_OVERLAPPEDWINDOW | WS_VISIBLE, x, 150, 900, 760, std::ptr::null_mut(), bar, inst, null());
        if late {
            SetTimer(hwnd, 10, 800, None); // abrir sin DLL
            SetTimer(hwnd, 11, 1800, None); // cerrar
            SetTimer(hwnd, 12, 2300, None); // cargar la DLL
            SetTimer(hwnd, 1, 4500, None); // abrir otra vez
        } else {
            // la DLL se carga aquí mismo (sin inyección)
            if let Some(dll) = arg("--dll") {
                LoadLibraryW(w(&dll).as_ptr());
            }
            if flag("--open") {
                SetTimer(hwnd, 1, 2500, None);
                if flag("--arrow") {
                    SetTimer(hwnd, 20, 3600, None);
                }
            }
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
