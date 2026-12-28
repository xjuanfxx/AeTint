//! Temas de editores y terminales convertidos en temas de AeTint: VS Code (.json), Windows Terminal (un esquema o su
//! settings.json entero) e iTerm2 (.itermcolors).
//!
//! De todos los colores que traen salen los seis de AeTint. Lo que falta, o lo que en After Effects no se leería, se
//! calcula a partir del fondo y del texto.

use crate::color::{contrast, luminance, mix, parse_hex, to_hex, to_oklch, Rgb};
use crate::install::SavedTheme;
use crate::remap::Palette;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

/// Lo que se saca de un tema, por orden de preferencia en cada lista.
struct Source {
    name: String,
    /// el fondo principal
    panel: Rgb,
    text: Vec<Rgb>,
    /// fondos de alrededor (barra lateral, título…)
    around: Vec<Rgb>,
    /// campos de texto
    fields: Vec<Rgb>,
    /// pestañas, bordes, filas marcadas
    frames: Vec<Rgb>,
    accents: Vec<Rgb>,
}

/// JSON con comentarios y comas de más, como lo escriben VS Code y Windows Terminal.
fn jsonc(s: &str) -> Option<Value> {
    let c: Vec<char> = s.trim_start_matches('\u{feff}').chars().collect();
    let mut out = String::with_capacity(s.len());
    let (mut i, mut quoted) = (0, false);
    while i < c.len() {
        if quoted {
            out.push(c[i]);
            if c[i] == '\\' && i + 1 < c.len() {
                i += 1;
                out.push(c[i]);
            } else if c[i] == '"' {
                quoted = false;
            }
        } else if c[i] == '/' && c.get(i + 1) == Some(&'/') {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
            continue;
        } else if c[i] == '/' && c.get(i + 1) == Some(&'*') {
            i += 2;
            while i < c.len() && !(c[i] == '*' && c.get(i + 1) == Some(&'/')) {
                i += 1;
            }
            i += 2;
            continue;
        } else {
            if matches!(c[i], '}' | ']') {
                let end = out.trim_end().len();
                if out[..end].ends_with(',') {
                    out.truncate(end - 1);
                }
            }
            quoted = c[i] == '"';
            out.push(c[i]);
        }
        i += 1;
    }
    serde_json::from_str(&out).ok()
}

/// #RGB, #RGBA, #RRGGBB o #RRGGBBAA; lo transparente se mezcla con el fondo.
fn hex(s: &str, under: Rgb) -> Option<Rgb> {
    let h = s.trim().trim_start_matches('#');
    if !h.is_ascii() || h.is_empty() {
        return None;
    }
    let h: String = if h.len() <= 4 { h.chars().flat_map(|c| [c, c]).collect() } else { h.into() };
    let rgb = parse_hex(h.get(..6)?)?;
    match h.len() {
        6 => Some(rgb),
        8 => {
            let a = u8::from_str_radix(&h[6..], 16).ok()? as f32 / 255.0;
            Some([0, 1, 2].map(|i| under[i] + (rgb[i] - under[i]) * a))
        }
        _ => None,
    }
}

/// Un tema de VS Code puede partir de otro ("include"): los colores del que incluye van debajo.
fn vscode_colors(v: &Value, dir: Option<&Path>, depth: u8, out: &mut BTreeMap<String, String>) {
    if let (Some(inc), Some(dir), true) = (v["include"].as_str(), dir, depth < 4) {
        let p = dir.join(inc);
        if let Some(base) = std::fs::read_to_string(&p).ok().as_deref().and_then(jsonc) {
            vscode_colors(&base, p.parent(), depth + 1, out);
        }
    }
    for (k, c) in v["colors"].as_object().into_iter().flatten() {
        if let Some(c) = c.as_str() {
            out.insert(k.clone(), c.into());
        }
    }
}

fn vscode(v: &Value, path: &Path, name: &str) -> Option<Source> {
    let mut map = BTreeMap::new();
    vscode_colors(v, path.parent(), 0, &mut map);
    let panel = hex(map.get("editor.background")?, [0.0; 3])?;
    let all = |keys: &[&str]| -> Vec<Rgb> { keys.iter().filter_map(|k| hex(map.get(*k)?, panel)).collect() };
    Some(Source {
        name: v["name"].as_str().filter(|n| !n.trim().is_empty()).unwrap_or(name).into(),
        panel,
        text: all(&["editor.foreground", "foreground", "sideBar.foreground"]),
        around: all(&["sideBar.background", "activityBar.background", "titleBar.activeBackground", "editorGroupHeader.tabsBackground", "panel.background", "statusBar.background"]),
        fields: all(&["input.background", "dropdown.background", "editorWidget.background"]),
        frames: all(&["list.inactiveSelectionBackground", "tab.inactiveBackground", "editorGroupHeader.tabsBackground", "list.hoverBackground", "input.border", "panel.border", "editorWidget.border"]),
        accents: all(&["button.background", "focusBorder", "activityBarBadge.background", "progressBar.background", "textLink.foreground", "tab.activeBorder", "panelTitle.activeBorder", "terminal.ansiBlue", "terminal.ansiMagenta", "selection.background"]),
    })
}

/// Un esquema de Windows Terminal.
fn terminal(v: &Value, name: &str) -> Option<Source> {
    let get = |k: &str| hex(v[k].as_str()?, [0.0; 3]);
    let panel = get("background")?;
    let all = |keys: &[&str]| -> Vec<Rgb> { keys.iter().filter_map(|k| get(k)).collect() };
    Some(Source {
        name: v["name"].as_str().filter(|n| !n.trim().is_empty()).unwrap_or(name).into(),
        panel,
        text: all(&["foreground", "white", "brightWhite"]),
        around: vec![],
        fields: vec![],
        frames: all(&["selectionBackground", "black", "brightBlack"]),
        accents: all(&["blue", "purple", "brightBlue", "cyan", "brightPurple"]),
    })
}

/// iTerm2: una lista de propiedades XML con cada color en tres números de 0 a 1.
fn iterm(xml: &str, name: &str) -> Option<Source> {
    let get = |key: &str| -> Option<Rgb> {
        let from = xml.find(&format!("<key>{key}</key>"))?;
        let body = &xml[from..];
        let dict = &body[body.find("<dict>")?..body.find("</dict>")?];
        let part = |c: &str| -> Option<f32> {
            let s = &dict[dict.find(&format!("<key>{c} Component</key>"))?..];
            let s = &s[s.find("<real>")? + 6..];
            s[..s.find("</real>")?].trim().parse::<f32>().ok().map(|v| v.clamp(0.0, 1.0))
        };
        Some([part("Red")?, part("Green")?, part("Blue")?])
    };
    let all = |keys: &[&str]| -> Vec<Rgb> { keys.iter().filter_map(|k| get(k)).collect() };
    Some(Source {
        name: name.into(),
        panel: get("Background Color")?,
        text: all(&["Foreground Color", "Ansi 7 Color", "Ansi 15 Color"]),
        around: vec![],
        fields: vec![],
        frames: all(&["Selection Color", "Ansi 0 Color", "Ansi 8 Color"]),
        accents: all(&["Ansi 4 Color", "Ansi 5 Color", "Ansi 12 Color", "Ansi 6 Color"]),
    })
}

/// Los seis colores de AeTint.
fn palette(s: &Source) -> Palette {
    let light = luminance(s.panel) > 0.4;
    let panel = s.panel;
    let (lp, end) = (luminance(panel), if light { [0.0; 3] } else { [1.0; 3] });
    // texto: el primero que se lea bien; si no hay, el suyo llevado hacia el blanco (o el negro)
    let text = s.text.iter().copied().find(|c| contrast(*c, panel) >= 5.0).unwrap_or_else(|| {
        let own = s.text.first().copied().unwrap_or(end);
        (1..=10).map(|k| mix(own, end, k as f32 / 10.0)).find(|c| contrast(*c, panel) >= 5.0).unwrap_or(end)
    });
    // espacio entre paneles: más oscuro que ellos, sin ser un color fuerte (hay barras laterales azules)
    let calm = |c: Rgb| to_oklch(c)[1] < to_oklch(panel)[1] + 0.05;
    let base = s
        .around
        .iter()
        .copied()
        .filter(|c| calm(*c) && luminance(*c) < lp && (1.03..1.6).contains(&contrast(*c, panel)))
        .min_by(|a, b| luminance(*a).total_cmp(&luminance(*b)))
        .unwrap_or_else(|| mix(panel, [0.0; 3], if light { 0.09 } else { 0.32 }));
    // el primer tono entre el fondo y el texto que ya se distingue del fondo
    let step = |min: f32| (1..=50).map(|k| mix(panel, text, k as f32 / 50.0)).find(|c| contrast(*c, panel) >= min).unwrap_or(text);
    // campos: entre los dos
    let raised = s.fields.iter().copied().find(|c| calm(*c) && *c != panel && contrast(*c, panel) < 1.35).unwrap_or_else(|| {
        // con el fondo negro no hay nada más oscuro: un paso hacia el texto
        let mid = mix(base, panel, 0.5);
        if contrast(mid, panel) < 1.01 { step(1.06) } else { mid }
    });
    // pestañas y barras: un paso hacia el texto
    let toward = |c: Rgb| if light { luminance(c) < lp } else { luminance(c) > lp };
    let frame = s.frames.iter().copied().find(|c| calm(*c) && toward(*c) && (1.12..1.9).contains(&contrast(*c, panel))).unwrap_or_else(|| step(1.25));
    // acento: con color y que se distinga del fondo
    let vivid = |c: &Rgb| to_oklch(*c)[1] > 0.05;
    let accent = s
        .accents
        .iter()
        .copied()
        .find(|c| vivid(c) && contrast(*c, panel) >= 2.2)
        .or_else(|| s.accents.iter().copied().filter(vivid).max_by(|a, b| contrast(*a, panel).total_cmp(&contrast(*b, panel))))
        .unwrap_or_else(|| mix(text, panel, 0.35));
    Palette { base: to_hex(base), panel: to_hex(panel), frame: to_hex(frame), raised: to_hex(raised), text: to_hex(text), accent: to_hex(accent) }
}

fn theme(s: &Source) -> SavedTheme {
    let p = palette(s);
    let name: String = s.name.trim().chars().take(40).collect();
    if luminance(s.panel) > 0.4 {
        // un tema claro va en la paleta clara; la oscura conserva su acento
        let dark = Palette { accent: p.accent.clone(), ..Palette::default() };
        SavedTheme { name, palette: dark, light: Some(p), overrides: BTreeMap::new() }
    } else {
        SavedTheme { name, palette: p, light: None, overrides: BTreeMap::new() }
    }
}

/// Los temas que haya en el archivo; el primero es el que se carga. None = no es de un editor conocido.
pub fn read(path: &Path) -> Option<Vec<SavedTheme>> {
    let s = String::from_utf8_lossy(&std::fs::read(path).ok()?).to_string();
    let name = path.file_stem().map(|n| n.to_string_lossy().replace("-color-theme", "")).unwrap_or_else(|| "Imported".into());
    let found: Vec<Source> = if s.trim_start_matches('\u{feff}').trim_start().starts_with('<') {
        iterm(&s, &name).into_iter().collect()
    } else {
        let v = jsonc(&s)?;
        if let Some(list) = v["schemes"].as_array() {
            // settings.json de Windows Terminal: primero el que está en uso
            let used = v["profiles"]["defaults"]["colorScheme"].as_str().or_else(|| v["profiles"]["defaults"]["colorScheme"]["dark"].as_str()).unwrap_or("").to_string();
            let mut all: Vec<Source> = list.iter().filter_map(|x| terminal(x, &name)).collect();
            all.sort_by_key(|x| x.name != used);
            all
        } else {
            vscode(&v, path, &name).or_else(|| terminal(&v, &name)).into_iter().collect()
        }
    };
    (!found.is_empty()).then(|| found.iter().map(theme).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, text: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("aetint-editors-{}-{}", std::process::id(), name.replace('.', "-")));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        std::fs::write(&p, text).unwrap();
        p
    }

    fn readable(p: &Palette) {
        let q = p.resolve().unwrap();
        assert!(contrast(q.text, q.panel) >= 5.0, "{p:?}");
        assert!(luminance(q.base) < luminance(q.panel) || p.panel == "#000000", "{p:?}");
        assert!(contrast(q.frame, q.panel) >= 1.1 && q.raised != q.panel, "{p:?}");
    }

    #[test]
    fn reads_vscode_with_comments_and_include() {
        let p = file("child-color-theme.json", "{ // comentario\n \"include\": \"./base.json\", /* otro */ \"colors\": { \"button.background\": \"#88C0D0\", }, }");
        std::fs::write(p.with_file_name("base.json"), r##"{"colors":{"editor.background":"#2E3440","editor.foreground":"#D8DEE9","sideBar.background":"#272C36","focusBorder":"#3B425200","a":"http://x"}}"##).unwrap();
        let t = read(&p).unwrap().remove(0);
        assert_eq!(t.name, "child");
        assert_eq!((t.palette.panel.as_str(), t.palette.base.as_str(), t.palette.accent.as_str()), ("#2E3440", "#272C36", "#88C0D0"));
        readable(&t.palette);
    }

    #[test]
    fn light_theme_goes_to_the_light_palette() {
        // barra lateral azul fuerte: no sirve como espacio entre paneles
        let p = file("day.json", r##"{"name":"Day","colors":{"editor.background":"#FFFFFF","editor.foreground":"#333","activityBar.background":"#0066CC","button.background":"#007ACC"}}"##);
        let t = read(&p).unwrap().remove(0);
        let l = t.light.unwrap();
        assert_eq!((l.panel.as_str(), l.accent.as_str()), ("#FFFFFF", "#007ACC"));
        assert_ne!(l.base, "#0066CC");
        readable(&l);
        readable(&t.palette);
    }

    #[test]
    fn reads_every_windows_terminal_scheme() {
        let p = file("settings.json", r##"{"profiles":{"defaults":{"colorScheme":"B"}},"schemes":[
            {"name":"A","background":"#000000","foreground":"#444444","blue":"#0037DA"},
            {"name":"B","background":"#282A36","foreground":"#F8F8F2","blue":"#BD93F9","purple":"#FF79C6"}]}"##);
        let t = read(&p).unwrap();
        assert_eq!(t.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["B", "A"]);
        assert_eq!(t[0].palette.accent, "#BD93F9");
        t.iter().for_each(|x| readable(&x.palette));
    }

    #[test]
    fn reads_iterm_and_rejects_the_rest() {
        let c = |k: &str, r: f32, g: f32, b: f32| format!("<key>{k}</key><dict><key>Blue Component</key><real>{b}</real><key>Green Component</key><real>{g}</real><key>Red Component</key><real>{r}</real></dict>");
        let p = file("Night.itermcolors", &format!("<?xml version=\"1.0\"?><plist><dict>{}{}{}</dict></plist>", c("Background Color", 0.1, 0.1, 0.15), c("Foreground Color", 0.9, 0.9, 1.0), c("Ansi 4 Color", 0.4, 0.6, 1.0)));
        let t = read(&p).unwrap().remove(0);
        assert_eq!((t.name.as_str(), t.palette.accent.as_str()), ("Night", "#6699FF"));
        readable(&t.palette);
        assert!(read(&file("nope.json", "{\"a\": 1}")).is_none());
        assert!(read(&file("nope.txt", "hola")).is_none());
    }

    /// Desarrollo: convierte todos los temas de una carpeta de extensiones de VS Code y comprueba que se leen bien.
    /// `AETINT_EDITOR_THEMES=…/extensions cargo test --release editor_folder -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn editor_folder() {
        let root = std::env::var("AETINT_EDITOR_THEMES").unwrap();
        for ext in std::fs::read_dir(root).unwrap().flatten() {
            for f in std::fs::read_dir(ext.path().join("themes")).into_iter().flatten().flatten() {
                match read(&f.path()) {
                    Some(t) => {
                        let p = t[0].light.as_ref().unwrap_or(&t[0].palette);
                        println!("THEME {}|{}|{} {} {} {} {} {}", t[0].name, t[0].light.is_some(), p.base, p.panel, p.frame, p.raised, p.text, p.accent);
                        readable(p);
                    }
                    None => println!("SKIP {}", f.path().display()),
                }
            }
        }
    }
}
