//! Icono para cada opción de menú, de la fuente de iconos de Windows (Segoe Fluent Icons / Segoe MDL2 Assets, mismos códigos).
//! Se busca de lo concreto a lo general: por palabra al principio del nombre, por palabra en cualquier sitio, por el menú
//! en que está la opción y, si nada sirve, uno neutro. Los nombres son los de After Effects en inglés.

/// El de las opciones que no se parecen a nada.
pub const PLAIN: u16 = 0xE8FD;

/// Cómo empieza el nombre. Gana la primera que encaje.
const STARTS: &[(&str, u16)] = &[
    ("new project", 0xE8A5), ("new folder", 0xE8F4), ("new composition", 0xE8B2), ("new comp", 0xE8B2), ("new", 0xE710),
    ("open recent", 0xE81C), ("open", 0xE8E5), ("close", 0xE711), ("save frame", 0xE722), ("save as", 0xE792), ("save a copy", 0xE792),
    ("save", 0xE74E), ("increment", 0xE792), ("revert", 0xE7A7), ("import", 0xE8B5), ("export", 0xEDE1), ("exit", 0xE7E8), ("quit", 0xE7E8),
    ("undo", 0xE7A7), ("redo", 0xE7A6), ("cut", 0xE8C6), ("copy", 0xE8C8), ("paste", 0xE77F), ("clear", 0xE74D), ("delete", 0xE74D),
    ("remove", 0xE74D), ("duplicate", 0xE8C8), ("split", 0xE8C6), ("select", 0xE8B3), ("deselect", 0xE8E6), ("invert", 0xE7A8), ("find", 0xE721),
    ("rename", 0xE8AC), ("reveal", 0xE838), ("show", 0xE7B3), ("hide", 0xED1A), ("view options", 0xE713), ("reset", 0xE72C), ("reload", 0xE72C),
    ("update", 0xE72C), ("refresh", 0xE72C), ("replace", 0xE8AB), ("swap", 0xE8AB), ("convert", 0xE8AB), ("lock", 0xE72E), ("unlock", 0xE785),
    ("add to render", 0xE714), ("add", 0xE710), ("create", 0xE710), ("edit", 0xE70F), ("zoom in", 0xE8A3), ("zoom out", 0xE71F), ("fit", 0xE9A6),
    ("go to", 0xE72A), ("jump", 0xE72A), ("next", 0xE893), ("previous", 0xE892), ("last", 0xE823), ("play", 0xE768), ("pre-render", 0xE714),
    ("trim", 0xE8C6), ("crop", 0xE7A8), ("run script", 0xE943), ("install script", 0xE943), ("uninstall script", 0xE943), ("help", 0xE897),
    ("about", 0xE946), ("manage", 0xE713), ("purge", 0xE74D), ("bring", 0xE74A), ("send", 0xE74B), ("workspace", 0xE737), ("extension", 0xEA86),
];

/// Palabras en cualquier parte del nombre (al principio de una palabra).
const WORDS: &[(&str, u16)] = &[
    ("shortcut", 0xE765), ("setting", 0xE713), ("preference", 0xE713), ("option", 0xE713), ("properties", 0xE713), ("render", 0xE714),
    ("keyframe", 0xE8EC), ("marker", 0xE7C1), ("expression", 0xE943), ("script", 0xE943), ("effect", 0xE794), ("preset", 0xE794),
    ("animat", 0xE805), ("motion", 0xE805), ("track", 0xE81D), ("camera", 0xE722), ("light", 0xE706), ("exposure", 0xE706), ("bright", 0xE706),
    ("glow", 0xE706), ("shadow", 0xE708), ("audio", 0xE767), ("volume", 0xE767), ("waveform", 0xE9D9), ("scope", 0xE9D9), ("graph", 0xE9D9),
    ("histogram", 0xE9D9), ("text", 0xE8D2), ("character", 0xE8D2), ("font", 0xE8D2), ("type", 0xE8D2), ("paragraph", 0xE8E4), ("align", 0xE8E3),
    ("distribut", 0xE8E3), ("center", 0xE8E3), ("anchor", 0xE81D), ("position", 0xE7C2), ("move", 0xE7C2), ("scale", 0xE740), ("size", 0xE740),
    ("resolution", 0xE740), ("rotat", 0xE7AD), ("orient", 0xE7AD), ("orbit", 0xE7AD), ("loop", 0xE8EE), ("cycle", 0xE8EE), ("repeat", 0xE8EE),
    ("flip", 0xE8AB), ("reverse", 0xE8AB), ("mask", 0xE7A8), ("matte", 0xE7A8), ("alpha", 0xE7A8), ("key", 0xE8D7), ("transparen", 0xE7B3),
    ("opacity", 0xE7B3), ("guide", 0xE80A), ("grid", 0xE80A), ("ruler", 0xECC6), ("snap", 0xE718), ("pin", 0xE718), ("puppet", 0xE718),
    ("shape", 0xE97C), ("path", 0xE76D), ("bezier", 0xE76D), ("curve", 0xE76D), ("stroke", 0xE76D), ("line", 0xE76D), ("pen", 0xE76D),
    ("eas", 0xE76D), ("rectangle", 0xE739), ("solid", 0xE73B), ("ellipse", 0xEA3A), ("circle", 0xEA3A), ("star", 0xE734), ("favorite", 0xE734),
    ("fill", 0xE771), ("brush", 0xE771), ("paint", 0xE771), ("styl", 0xE771), ("color", 0xE790), ("hue", 0xE790), ("saturation", 0xE790),
    ("tint", 0xE790), ("lut", 0xE790), ("gradient", 0xE790), ("blend", 0xE81E), ("layer", 0xE81E), ("composite", 0xE81E), ("comp", 0xE8B2),
    ("footage", 0xE714), ("video", 0xE714), ("movie", 0xE714), ("quicktime", 0xE714), ("proxy", 0xE71B), ("parent", 0xE71B), ("link", 0xE71B),
    ("image", 0xE8B9), ("photo", 0xE8B9), ("still", 0xE8B9), ("sequence", 0xE8B9), ("poster", 0xE8B9), ("media", 0xE8B9), ("snapshot", 0xE722),
    ("frame", 0xE8B2), ("time", 0xE823), ("fps", 0xE823), ("speed", 0xEC4A), ("veloc", 0xEC4A), ("quality", 0xEC4A), ("draft", 0xEC4A), ("progress", 0xE916),
    ("duration", 0xE823), ("switch", 0xE8AB), ("preview", 0xE768), ("folder", 0xE8B7), ("project", 0xE8B7), ("file", 0xE8A5), ("bin", 0xE8B7),
    ("window", 0xE737), ("panel", 0xE737), ("viewer", 0xE737), ("view", 0xE7B3), ("visible", 0xE7B3), ("eye", 0xE7B3), ("monitor", 0xE7F4), ("display", 0xE7F4),
    ("screen", 0xE7F4), ("hd", 0xE7F4), ("uhd", 0xE7F4), ("dci", 0xE7F4), ("memory", 0xE950), ("cache", 0xE950), ("disk", 0xEDA2), ("tool", 0xE90F), ("info", 0xE946),
    ("learn", 0xE7BE), ("tutorial", 0xE7BE), ("librar", 0xE8F1), ("metadata", 0xE8EC), ("label", 0xE8EC), ("tag", 0xE8EC), ("comment", 0xE90A),
    ("feedback", 0xED15), ("review", 0xE90A), ("online", 0xE774), ("web", 0xE774), ("exchange", 0xE774), ("3d", 0xF158), ("cube", 0xF158), ("sphere", 0xF158),
    ("cylinder", 0xF158), ("cone", 0xF158), ("torus", 0xF158), ("plane", 0xF158), ("mesh", 0xF158), ("material", 0xF158), ("cinema 4d", 0xF158), ("perspective", 0xF158), ("extru", 0xF158), ("bevel", 0xF158),
    ("simulation", 0xE753), ("noise", 0xE753), ("blur", 0xE753), ("distort", 0xE753), ("generate", 0xE710), ("channel", 0xE81E), ("transition", 0xE8AB),
    ("utility", 0xE90F), ("obsolete", 0xE81C), ("history", 0xE81C), ("recent", 0xE81C), ("immersive", 0xE774), ("boris", 0xE81D), ("mocha", 0xE81D),
    ("cut", 0xE8C6), ("lock", 0xE72E), ("null", 0xE739), ("adjustment", 0xE81E), ("smooth", 0xE76D), ("wiggler", 0xE9D9), ("flowchart", 0xE8A9), ("group", 0xE8A9),
    ("solo", 0xE77B), ("shy", 0xED1A), ("weight", 0xE8DD), ("bold", 0xE8DD), ("italic", 0xE8DB), ("caps", 0xE8D2), ("script", 0xE943),
    ("offset", 0xE7C2), ("transform", 0xE7C2), ("interpol", 0xE76D), ("sampl", 0xEC4A), ("left", 0xE76B), ("right", 0xE76C), ("top", 0xE74A), ("bottom", 0xE74B), ("front", 0xE74A), ("back", 0xE72B),
    ("khz", 0xE767), ("db", 0xE767), ("browse", 0xE721), ("plug", 0xEA86), ("plugin", 0xEA86), ("plugins", 0xEA86), ("appearance", 0xE790), ("aspect", 0xE740), ("bpc", 0xE790),
    ("all", 0xE8B3), ("none", 0xE711), ("off", 0xE711), ("custom", 0xE70F), ("default", 0xE72C), ("auto", 0xE945),
    ("import", 0xE8B5), ("proxies", 0xE71B), ("read only", 0xE72E), ("property", 0xE713), ("transfer", 0xE8AB), ("high", 0xEC4A), ("low", 0xEC4A), ("title safe", 0xE80A),
    ("kodak", 0xE790),
    // los demás de los menús de clic derecho: modos de fusión, calidad, resolución, unidades…
    ("darken", 0xE81E), ("lighten", 0xE81E), ("multiply", 0xE81E), ("overlay", 0xE81E), ("difference", 0xE81E), ("exclusion", 0xE81E), ("dissolve", 0xE81E), ("hard mix", 0xE81E), ("subtract", 0xE81E), ("divide", 0xE81E), ("luminos", 0xE81E), ("normal", 0xE81E), ("arrange", 0xE81E), ("collapse", 0xE81E), ("intersect", 0xE81E), ("mode", 0xE81E), ("dependenc", 0xE81E),
    ("stencil", 0xE7A8), ("silhouette", 0xE7A8), ("unmatted", 0xE7A8), ("premul", 0xE7A8),
    ("best", 0xEC4A), ("wireframe", 0xEC4A), ("bilinear", 0xEC4A), ("bicubic", 0xEC4A), ("faster", 0xEC4A), ("more accurate", 0xEC4A), ("magnif", 0xEC4A),
    ("full", 0xE740), ("half", 0xE740), ("third", 0xE740), ("quarter", 0xE740), ("widescreen", 0xE740), ("standard", 0xE740),
    ("general", 0xE713), ("enable", 0xE713), ("format", 0xE713), ("interpret", 0xE713), ("services", 0xE713), ("template", 0xE713), ("output", 0xE713), ("guess", 0xE713), ("manual", 0xE713), ("ask user", 0xE713), ("apply when", 0xE713), ("license", 0xE713), ("remember", 0xE713), ("language", 0xE713),
    ("notification", 0xEA8F), ("error", 0xEA8F),
    ("red", 0xE790), ("green", 0xE790), ("blue", 0xE790), ("rgb", 0xE790), ("hsb", 0xE790), ("luminance", 0xE790), ("luminescent", 0xE790), ("white", 0xE790), ("black", 0xE790), ("gray", 0xE790), ("grays", 0xE790), ("over range", 0xE790), ("range", 0xE790),
    ("twist", 0xE97C), ("skew", 0xE97C), ("wiggly", 0xE97C), ("zig zag", 0xE97C), ("pucker", 0xE97C), ("round corner", 0xE97C), ("polystar", 0xE97C), ("arrow", 0xE97C),
    ("up", 0xE74A),
    ("down", 0xE74B),
    ("horizontal", 0xE7C2), ("vertical", 0xE7C2), ("diagonal", 0xE7C2), ("separate dimension", 0xE7C2), ("x only", 0xE7C2), ("y only", 0xE7C2), ("x and y", 0xE7C2), ("side", 0xE7C2), ("straight", 0xE7C2),
    ("constant", 0xE76D), ("hold", 0xE76D), ("roto", 0xE76D), ("roving", 0xE76D), ("first vertex", 0xE76D), ("feather", 0xE76D),
    ("lift", 0xE8C6), ("extract", 0xE8C6),
    ("stabiliz", 0xE81D), ("warp", 0xE81D), ("point", 0xE81D),
    ("specular", 0xF158), ("reflection", 0xF158), ("metal", 0xF158), ("ambient", 0xF158), ("diffuse", 0xF158), ("refraction", 0xF158), ("parallel", 0xF158), ("spot", 0xF158), ("substance", 0xF158),
    ("work area", 0xE823), ("shutter", 0xE823), ("once", 0xE823),
    ("desktop", 0xE7F4), ("field", 0xE7F4), ("pulldown", 0xE7F4), ("film", 0xE7F4), ("hdtv", 0xE7F4), ("sdtv", 0xE7F4), ("ntsc", 0xE7F4), ("pal", 0xE7F4), ("output device", 0xE7F4),
    ("percent", 0xECC6), ("decimal", 0xECC6), ("pixel", 0xECC6), ("units", 0xECC6), ("inches", 0xECC6), ("millimeter", 0xECC6), ("column", 0xECC6), ("depth", 0xECC6), ("floating", 0xECC6), ("bit", 0xECC6),
    ("stereo", 0xE767), ("mono", 0xE767),
    ("stock", 0xE8B9), ("pattern", 0xE8B9),
    ("multiprocess", 0xE950), ("opengl", 0xE950), ("this machine", 0xE950),
    ("quick", 0xE945), ("live", 0xE945),
    ("workspace", 0xE737), ("palette", 0xE737),
    ("classic", 0xE74E),
];

/// El nombre sin adornos: sin `&`, sin la letra de acceso de los idiomas asiáticos «(&F)», sin puntos suspensivos.
fn clean(label: &[u16]) -> String {
    tidy(&String::from_utf16_lossy(label))
}

fn tidy(s: &str) -> String {
    let mut s = s.to_string();
    if let Some(i) = s.find("(&") {
        if let Some(j) = s[i..].find(')') {
            s.replace_range(i..=i + j, "");
        }
    }
    s.replace('&', "").trim().trim_end_matches(['.', '…', ':', '：']).trim().to_lowercase()
}

/// Si `text` tiene una palabra que empiece así (las muy cortas, entera).
fn has(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(i, _)| {
        let end = text[i + word.len()..].chars().next();
        !text[..i].chars().next_back().is_some_and(char::is_alphanumeric) && (word.len() > 3 || !end.is_some_and(char::is_alphabetic) || end == Some('s'))
    })
}

fn own(t: &str) -> Option<u16> {
    let starts = |w: &str| t.strip_prefix(w).is_some_and(|r| w.len() > 5 || !r.starts_with(char::is_alphanumeric));
    STARTS.iter().find(|(w, _)| starts(w)).or_else(|| WORDS.iter().find(|(w, _)| has(t, w))).map(|(_, g)| *g)
        // «25», «1/128», «16mm»: un número
        .or_else(|| t.starts_with(|c: char| c.is_ascii_digit()).then_some(0xECC6))
}

// ── After Effects en otros idiomas

/// Clave de cada texto de los menús de After Effects (su huella) → icono, ordenadas. Las claves son las mismas en todos los
/// idiomas; los nombres traducidos se leen del diccionario que instala After Effects. La genera la prueba `tabla`.
static KEYS: &[u8] = include_bytes!("icon_keys.bin");

/// Nombre traducido (su huella) → icono.
static LOCAL: std::sync::OnceLock<std::collections::HashMap<u64, u16>> = std::sync::OnceLock::new();

fn mark(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

/// Icono de una clave del diccionario. Cada entrada: 4 bytes de huella y 2 de icono.
fn keyed(key: &str) -> Option<(usize, u16)> {
    let m = (mark(key) >> 32) as u32;
    let at = |i: usize| u32::from_le_bytes(KEYS[i * 6..i * 6 + 4].try_into().unwrap());
    let (mut lo, mut hi) = (0, KEYS.len() / 6);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if at(mid) < m { lo = mid + 1 } else { hi = mid }
    }
    (lo < KEYS.len() / 6 && at(lo) == m).then(|| (lo, u16::from_le_bytes(KEYS[lo * 6 + 4..lo * 6 + 6].try_into().unwrap())))
}

/// El texto que se ve en Windows de una entrada del diccionario, sin el atajo.
fn shown(v: &str) -> String {
    let v = v.rsplit("{{*MSWindows*}}").next().unwrap_or(v);
    tidy(v.split("\\t").next().unwrap_or(v))
}

fn read_names(dict: &str) -> std::collections::HashMap<u64, u16> {
    let mut out = std::collections::HashMap::new();
    // las opciones de menú mandan sobre los demás textos con el mismo nombre
    for menus in [true, false] {
        for l in dict.lines() {
            let l = l.trim_start_matches('\u{feff}').trim().trim_matches('"');
            let Some((k, v)) = l.split_once('=') else { continue };
            if k.starts_with("$$$/AE/Menu") != menus {
                continue;
            }
            if let Some((_, g)) = keyed(k) {
                let name = shown(v);
                if !name.is_empty() {
                    out.entry(mark(&name)).or_insert(g);
                }
            }
        }
    }
    out
}

/// Lee los nombres del idioma en que está After Effects (`support`: su carpeta «Support Files»). En inglés no hace falta.
pub fn load_language(support: &std::path::Path) -> Option<String> {
    let xml = std::fs::read_to_string(support.join("AMT").join("application.xml")).ok()?;
    let lang = xml.split("installedLanguages\">").nth(1)?.split('<').next()?.split([',', ' ']).next()?.trim().to_string();
    if lang.is_empty() || lang.len() > 8 || lang.starts_with("en") || !lang.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return None;
    }
    let dict = std::fs::read(support.join("Dictionaries").join(&lang).join(format!("after_effects_{lang}.dat"))).ok()?;
    let names = read_names(&String::from_utf8_lossy(&dict));
    let n = names.len();
    LOCAL.set(names).ok()?;
    Some(format!("{lang}, {n} nombres"))
}

fn find(t: &str) -> Option<u16> {
    LOCAL.get().and_then(|m| m.get(&mark(t)).copied()).or_else(|| own(t))
}

/// ¿Este nombre dice algo por sí mismo?
pub fn known(label: &[u16]) -> bool {
    find(&clean(label)).is_some()
}

/// Icono de la opción `label` del menú `parent` (vacío si no se sabe).
pub fn icon(label: &[u16], parent: &[u16]) -> u16 {
    find(&clean(label)).or_else(|| find(&clean(parent))).unwrap_or(PLAIN)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn de_lo_concreto_a_lo_general() {
        assert_eq!(icon(&w("&Save"), &w("File")), 0xE74E);
        assert_eq!(icon(&w("Keyboard Shortcuts..."), &w("Edit")), 0xE765);
        // «Newton» no es «New»
        assert_eq!(icon(&w("Newton"), &w("Composition")), 0xE8B2);
        assert_eq!(icon(&w("CC Ball Action"), &w("Simulation")), 0xE753);
        assert_eq!(icon(&w("Xyz"), &w("")), PLAIN);
    }

    /// Cobertura sobre una lista de opciones (una por línea) en AETINT_LABELS.
    #[test]
    #[ignore]
    fn cobertura() {
        let f = std::fs::read_to_string(std::env::var("AETINT_LABELS").unwrap()).unwrap();
        for l in f.lines() {
            println!("ICO {:04X} {l}", own(&clean(&w(l))).unwrap_or(0));
        }
    }

    #[test]
    fn nombres_traducidos() {
        assert_eq!(tidy("ファイル(&F)"), "ファイル");
        assert_eq!(shown("Guardar para &todos...{{*MSWindows*}}&Guardar\\tCtrl+S"), "guardar");
        assert_eq!(KEYS.len() % 6, 0);
        // ordenadas: la búsqueda es binaria
        let marks: Vec<u32> = KEYS.chunks(6).map(|c| u32::from_le_bytes(c[..4].try_into().unwrap())).collect();
        assert!(marks.windows(2).all(|w| w[0] < w[1]));
        let d = "\u{feff}\"$$$/AE/MenuID/0002/SaveAs_3840=Guardar &como...\"\r\n\"$$$/AE/Nada=Nada\"\r\n";
        let m = read_names(d);
        assert_eq!((m.len(), m.get(&mark("guardar como")).copied()), (1, Some(0xE792)));
    }

    /// Escribe icon_keys.bin con una lista de «clave<TAB>nombre en inglés» en AETINT_KEYS.
    #[test]
    #[ignore]
    fn tabla() {
        let f = std::fs::read_to_string(std::env::var("AETINT_KEYS").unwrap()).unwrap();
        let mut t = std::collections::BTreeMap::new();
        for (k, v) in f.lines().filter_map(|l| l.split_once('\t')) {
            if let Some(g) = own(&tidy(v)) {
                t.insert((mark(k) >> 32) as u32, g);
            }
        }
        let b: Vec<u8> = t.iter().flat_map(|(m, g)| m.to_le_bytes().into_iter().chain(g.to_le_bytes())).collect();
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/src/icon_keys.bin"), b).unwrap();
        println!("TABLA {} claves", t.len());
    }

    /// Cada idioma de AETINT_AE («Support Files») contra el inglés: cuántas opciones de menú llevan el mismo icono.
    #[test]
    #[ignore]
    fn idiomas() {
        let keys = std::fs::read_to_string(std::env::var("AETINT_KEYS").unwrap()).unwrap();
        let en: std::collections::HashMap<&str, &str> = keys.lines().filter_map(|l| l.split_once('\t')).collect();
        let dir = std::path::PathBuf::from(std::env::var("AETINT_AE").unwrap()).join("Dictionaries");
        for d in std::fs::read_dir(dir).unwrap().flatten().filter(|d| d.path().is_dir()) {
            let lang = d.file_name().to_string_lossy().to_string();
            let dict = String::from_utf8_lossy(&std::fs::read(d.path().join(format!("after_effects_{lang}.dat"))).unwrap()).to_string();
            let t = std::time::Instant::now();
            let names = read_names(&dict);
            let ms = t.elapsed().as_millis();
            let (mut all, mut same, mut none, mut before) = (0, 0, 0, 0);
            let mut odd = Vec::new();
            for l in dict.lines() {
                let Some((k, v)) = l.trim_matches('"').split_once('=') else { continue };
                let Some(e) = en.get(k).filter(|_| k.starts_with("$$$/AE/Menu")) else { continue };
                let Some(want) = own(&tidy(e)) else { continue };
                let name = shown(v);
                all += 1;
                before += (own(&name) == Some(want)) as i32;
                match names.get(&mark(&name)).copied().or_else(|| own(&name)) {
                    Some(g) if g == want => same += 1,
                    None => none += 1,
                    _ => odd.push(format!("{e} / {name}")),
                }
            }
            println!("IDIOMA {lang}: {all} opciones, igual que en inglés {same} (antes {before}), sin icono {none}, distinto {} ({ms} ms) {:?}", odd.len(), odd.iter().take(5).collect::<Vec<_>>());
        }
    }

    /// Carga completa, como la hace la DLL, desde una carpeta «Support Files» en español (AETINT_ES).
    #[test]
    #[ignore]
    fn carga_en_espanol() {
        let l = load_language(std::path::Path::new(&std::env::var("AETINT_ES").unwrap()));
        println!("CARGA {l:?}");
        assert_eq!(icon(&w("&Guardar"), &w("Archivo")), 0xE74E);
        for t in ["Archivo", "Editar", "Composición", "Capa", "Efecto", "Animación", "Ventana", "Ayuda", "Deshacer", "Duplicar", "Precomponer...", "Máscara", "Modo de fusión", "Desenfocar y enfocar"] {
            println!("CARGA {t}: {:04X}", icon(&w(t), &[]));
        }
    }
}
