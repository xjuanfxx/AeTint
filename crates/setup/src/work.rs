//! Lo que hace el instalador en el equipo: copiar, registrar, crear accesos y deshacerlo todo. Sin ventana.

use std::path::{Path, PathBuf};
use std::process::Command;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Ensayo (`--features rehearsal`): sus propias claves de registro y sin tocar los programas de Adobe ni el
/// AeTint instalado. Las carpetas se aíslan con LOCALAPPDATA, APPDATA y USERPROFILE.
pub const REHEARSAL: bool = cfg!(feature = "rehearsal");
const UNINSTALL_KEY: &str = if REHEARSAL { r"HKCU\Software\AeTintRehearsal\Uninstall" } else { r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\AeTint" };
const RUN_KEY: &str = if REHEARSAL { r"HKCU\Software\AeTintRehearsal\Run" } else { r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run" };
const EXT_KEY: &str = if REHEARSAL { r"HKCU\Software\AeTintRehearsal\ext" } else { r"HKCU\Software\Classes\.aetint" };
const TYPE_KEY: &str = if REHEARSAL { r"HKCU\Software\AeTintRehearsal\type" } else { r"HKCU\Software\Classes\AeTint.Theme" };
const NO_WINDOW: u32 = 0x0800_0000;

/// Los archivos de AeTint que lleva dentro el instalador.
const PAYLOAD: &[(&str, &[u8])] = &[
    ("AeTint.exe", include_bytes!(concat!(env!("OUT_DIR"), "/payload/AeTint.exe"))),
    ("aetint_menu.dll", include_bytes!(concat!(env!("OUT_DIR"), "/payload/aetint_menu.dll"))),
    ("aetint_loader.dll", include_bytes!(concat!(env!("OUT_DIR"), "/payload/aetint_loader.dll"))),
    ("aetint_loader_pr.dll", include_bytes!(concat!(env!("OUT_DIR"), "/payload/aetint_loader_pr.dll"))),
];

fn local_appdata() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir)
}
pub fn install_dir() -> PathBuf {
    local_appdata().join("Programs").join("AeTint")
}
pub fn data_dir() -> PathBuf {
    local_appdata().join("AeTint")
}
pub fn start_menu_lnk() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default();
    base.join(r"Microsoft\Windows\Start Menu\Programs\AeTint.lnk")
}
pub fn desktop_lnk() -> PathBuf {
    let base = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default();
    base.join("Desktop").join("AeTint.lnk")
}

/// Idioma: el que eligió el usuario en AeTint; si no, el de Windows.
pub fn spanish() -> bool {
    if let Ok(s) = std::fs::read_to_string(data_dir().join("config.json")) {
        if s.contains("\"lang\": \"es\"") || s.contains("\"lang\":\"es\"") {
            return true;
        }
        if s.contains("\"lang\"") {
            return false;
        }
    }
    #[cfg(windows)]
    unsafe {
        (windows_sys::Win32::Globalization::GetUserDefaultUILanguage() & 0x3ff) == 0x0a
    }
    #[cfg(not(windows))]
    false
}

pub fn t(es: bool, en: &str, es_text: &str) -> String {
    if es { es_text } else { en }.to_string()
}

fn cmd(program: &str) -> Command {
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(NO_WINDOW);
    }
    c
}

/// Acceso directo (.lnk) mediante WScript.Shell.
fn shortcut(lnk: &Path, target: &Path) -> bool {
    let ps = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath='{}';$s.WorkingDirectory='{}';$s.IconLocation='{},0';$s.Description='AeTint';$s.Save()",
        lnk.display().to_string().replace('\'', "''"),
        target.display().to_string().replace('\'', "''"),
        target.parent().unwrap().display().to_string().replace('\'', "''"),
        target.display().to_string().replace('\'', "''"),
    );
    if let Some(p) = lnk.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    cmd("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &ps]).status().map(|s| s.success()).unwrap_or(false)
}

fn reg_add(key: &str, name: &str, kind: &str, value: &str) {
    let _ = cmd("reg").args(["add", key, "/v", name, "/t", kind, "/d", value, "/f"]).status();
}

fn reg_value_exists(key: &str, name: &str) -> bool {
    cmd("reg").args(["query", key, "/v", name]).output().map(|o| o.status.success()).unwrap_or(false)
}

/// Cierra los AeTint.exe que corren desde la carpeta de instalación y el vigilante (AeTintWatchdog.exe, una copia
/// en %LOCALAPPDATA%\AeTint).
#[cfg(windows)]
fn stop_installed_aetint(dir: &Path) {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
    use windows_sys::Win32::System::Threading::*;
    let dir = dir.to_string_lossy().to_lowercase();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut e);
        while ok != 0 {
            let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            let name = String::from_utf16_lossy(&e.szExeFile[..n]);
            if name.eq_ignore_ascii_case("AeTintWatchdog.exe") && !REHEARSAL {
                let h = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, e.th32ProcessID);
                if !h.is_null() {
                    TerminateProcess(h, 0);
                    WaitForSingleObject(h, 3000);
                    CloseHandle(h);
                }
            } else if name.eq_ignore_ascii_case("AeTint.exe") {
                let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, e.th32ProcessID);
                if !h.is_null() {
                    let mut buf = [0u16; 1024];
                    let mut len = buf.len() as u32;
                    if QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0 && String::from_utf16_lossy(&buf[..len as usize]).to_lowercase().starts_with(&dir) {
                        TerminateProcess(h, 0);
                        WaitForSingleObject(h, 3000);
                    }
                    CloseHandle(h);
                }
            }
            ok = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
    }
}
#[cfg(not(windows))]
fn stop_installed_aetint(_: &Path) {}

pub struct Opts {
    pub start_menu: bool,
    pub desktop: bool,
    pub restore: bool,
    pub wipe: bool,
}

pub type Report = Box<dyn Fn(f32, String) + Send>;

pub fn install(o: &Opts, es: bool, report: &Report) -> Result<String, String> {
    let dir = install_dir();
    report(0.05, t(es, "Closing AeTint…", "Cerrando AeTint…"));
    stop_installed_aetint(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // restos de una actualización anterior (DLL que After Effects tenía en uso)
    for (name, _) in PAYLOAD {
        let _ = std::fs::remove_file(dir.join(format!("{name}.old")));
    }
    for (i, (name, bytes)) in PAYLOAD.iter().enumerate() {
        report(0.15 + 0.15 * i as f32, format!("{} {name}…", t(es, "Copying", "Copiando")));
        let dst = dir.join(name);
        let mut r = std::fs::write(&dst, bytes);
        // en uso (After Effects tiene cargada la DLL de menús): Windows deja renombrarla; AE seguirá con la
        // vieja hasta reiniciarse y la nueva queda en su sitio
        if r.as_ref().is_err_and(|e| e.raw_os_error() == Some(32) || e.raw_os_error() == Some(5)) {
            let old = dir.join(format!("{name}.old"));
            let _ = std::fs::remove_file(&old);
            if std::fs::rename(&dst, &old).is_ok() {
                r = std::fs::write(&dst, bytes);
            }
        }
        r.map_err(|e| {
            if e.raw_os_error() == Some(32) {
                t(es, &format!("{name} is in use. Close your Adobe apps and try again."), &format!("{name} está en uso. Cierra los programas de Adobe y vuelve a intentarlo."))
            } else {
                format!("{name}: {e}")
            }
        })?;
    }
    // este mismo programa queda como desinstalador
    report(0.62, t(es, "Registering the uninstaller…", "Registrando el desinstalador…"));
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let uninstaller = dir.join("AeTint-Setup.exe");
    if me != uninstaller {
        let _ = std::fs::copy(&me, &uninstaller);
    }
    let exe = dir.join("AeTint.exe");
    let size_kb: u64 = PAYLOAD.iter().map(|(_, b)| b.len() as u64).sum::<u64>() / 1024;
    reg_add(UNINSTALL_KEY, "DisplayName", "REG_SZ", "AeTint");
    reg_add(UNINSTALL_KEY, "DisplayVersion", "REG_SZ", VERSION);
    reg_add(UNINSTALL_KEY, "Publisher", "REG_SZ", "xjuanfxx");
    reg_add(UNINSTALL_KEY, "DisplayIcon", "REG_SZ", &exe.display().to_string());
    reg_add(UNINSTALL_KEY, "InstallLocation", "REG_SZ", &dir.display().to_string());
    reg_add(UNINSTALL_KEY, "URLInfoAbout", "REG_SZ", "https://github.com/xjuanfxx/AeTint");
    reg_add(UNINSTALL_KEY, "UninstallString", "REG_SZ", &format!("\"{}\" --uninstall", uninstaller.display()));
    reg_add(UNINSTALL_KEY, "NoModify", "REG_DWORD", "1");
    reg_add(UNINSTALL_KEY, "NoRepair", "REG_DWORD", "1");
    reg_add(UNINSTALL_KEY, "EstimatedSize", "REG_DWORD", &size_kb.to_string());
    // si AeTint arrancaba con Windows desde otra carpeta, ahora desde la instalada
    if reg_value_exists(RUN_KEY, "AeTint") {
        reg_add(RUN_KEY, "AeTint", "REG_SZ", &format!("\"{}\" --watch", exe.display()));
    }
    report(0.8, t(es, "Creating shortcuts…", "Creando accesos directos…"));
    for (wanted, lnk) in [(o.start_menu, start_menu_lnk()), (o.desktop, desktop_lnk())] {
        if wanted {
            shortcut(&lnk, &exe);
        } else {
            let _ = std::fs::remove_file(&lnk);
        }
    }
    report(1.0, String::new());
    Ok(t(es, &format!("Installed in {}.", dir.display()), &format!("Instalado en {}.", dir.display())))
}

pub fn uninstall(o: &Opts, es: bool, report: &Report) -> Result<String, String> {
    let dir = install_dir();
    let exe = dir.join("AeTint.exe");
    let mut restored = false;
    if o.restore && exe.is_file() {
        report(0.15, t(es, "Restoring Adobe's colours…", "Restaurando los colores de Adobe…"));
        let ok = REHEARSAL || Command::new(&exe).arg("--restore-all").status().map(|s| s.success()).unwrap_or(false);
        if !ok {
            return Err(t(
                es,
                "Adobe's colours couldn't be restored. Close your Adobe apps (and accept the administrator prompt) and try again, or untick that option.",
                "No se pudieron restaurar los colores de Adobe. Cierra sus programas, acepta el permiso de administrador y reintenta, o desmarca esa opción.",
            ));
        }
        restored = true;
    }
    report(0.45, t(es, "Closing AeTint…", "Cerrando AeTint…"));
    stop_installed_aetint(&dir);
    report(0.6, t(es, "Removing shortcuts…", "Quitando accesos directos…"));
    let _ = std::fs::remove_file(start_menu_lnk());
    let _ = std::fs::remove_file(desktop_lnk());
    let _ = cmd("reg").args(["delete", UNINSTALL_KEY, "/f"]).status();
    let _ = cmd("reg").args(["delete", RUN_KEY, "/v", "AeTint", "/f"]).status();
    let _ = std::fs::remove_file(data_dir().join("AeTintWatchdog.exe"));
    // asociación de los temas .aetint (la crea AeTint al abrirse)
    let _ = cmd("reg").args(["delete", EXT_KEY, "/f"]).status();
    let _ = cmd("reg").args(["delete", TYPE_KEY, "/f"]).status();
    if o.wipe {
        report(0.75, t(es, "Deleting settings…", "Borrando la configuración…"));
        let d = data_dir();
        if restored {
            let _ = std::fs::remove_dir_all(&d);
        } else if let Ok(rd) = std::fs::read_dir(&d) {
            // sin restaurar, las copias de Adobe (y el registro de lo escrito) se conservan
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if n != "originals" && n != "state.json" {
                    let p = e.path();
                    let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
                }
            }
        }
    }
    report(0.9, t(es, "Removing files…", "Quitando archivos…"));
    for (name, _) in PAYLOAD {
        let _ = std::fs::remove_file(dir.join(name));
        let _ = std::fs::remove_file(dir.join(format!("{name}.old")));
    }
    report(1.0, String::new());
    Ok(if restored {
        t(es, "Your Adobe apps are back to their original colours.", "Tus programas de Adobe vuelven a tener sus colores originales.")
    } else {
        t(es, "Your Adobe apps keep the theme they have now.", "Tus programas de Adobe conservan el tema que tienen ahora.")
    })
}

/// El desinstalador no puede borrarse a sí mismo: lo hace un cmd oculto al cerrarse.
pub fn delete_install_dir_after_exit() {
    let dir = install_dir();
    let script = format!("/c ping 127.0.0.1 -n 3 > nul & rmdir /s /q \"{}\"", dir.display());
    let mut c = cmd("cmd");
    // cmd no entiende las comillas escapadas que pone Rust: el comando va tal cual
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.raw_arg(&script);
    }
    let _ = c.spawn();
}

/// Si el instalador lleva dentro todos los archivos de AeTint.
pub fn payload_ok() -> bool {
    PAYLOAD.iter().all(|(_, b)| !b.is_empty())
}

/// La versión instalada, según Windows.
pub fn installed_version() -> Option<String> {
    let out = cmd("reg").args(["query", UNINSTALL_KEY, "/v", "DisplayVersion"]).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    text.split_once("REG_SZ").and_then(|(_, v)| v.lines().next()).map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

pub fn launch() {
    if !REHEARSAL {
        let _ = Command::new(install_dir().join("AeTint.exe")).spawn();
    }
}
