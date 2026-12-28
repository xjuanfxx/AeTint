//! Recursos que dicen qué plugin es: IMPT, importador para Premiere Pro y Media Encoder; PiPL, automatización
//! para Photoshop.

/// PiPL de un plugin de automatización que Photoshop carga en cada arranque y no suelta, con los mismos campos
/// que los suyos ("**Hidden**": no sale en ningún menú).
fn pipl() -> Vec<u8> {
    fn pstr(s: &str) -> Vec<u8> {
        let mut v = vec![s.len() as u8];
        v.extend(s.as_bytes());
        v
    }
    let props: [(&[u8; 4], &[u8; 4], Vec<u8>); 8] = [
        (b"8BIM", b"kind", b"ZIL8".to_vec()),
        (b"8BIM", b"name", pstr("AeTint")),
        (b"8BIM", b"catg", pstr("**Hidden**")),
        (b"8BIM", b"vers", vec![0, 0, 1, 0]),
        (b"8BIM", b"cmpt", [vec![0, 0, 1, 0], b"AeTint\0".to_vec()].concat()),
        (b"8BIM", b"8664", b"AutoPluginMain\0".to_vec()),
        (b"8BIM", b"prst", vec![1, 0, 0, 0]),
        (b"ADBE", b"AcpM", vec![1, 0, 0, 0]),
    ];
    let mut out = vec![1, 0, 0, 0, 0, 0];
    out.extend((props.len() as u32).to_le_bytes());
    for (vendor, key, mut data) in props {
        out.extend(vendor.iter().rev());
        out.extend(key.iter().rev());
        out.extend(0u32.to_le_bytes());
        data.resize(data.len().next_multiple_of(4), 0);
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
    }
    out
}

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set("FileDescription", "AeTint loader for Premiere Pro, Media Encoder and Photoshop");
        res.set("ProductName", "AeTint");
        // código de 4 letras del importador ('AeTn')
        let words: Vec<String> = pipl().chunks(2).map(|w| format!("0x{:04X}", u16::from_le_bytes([w[0], w[1]]))).collect();
        res.append_rc_content(&format!("1000 IMPT DISCARDABLE\nBEGIN\n    0x4165546E\nEND\n16000 PIPL DISCARDABLE\nBEGIN\n    {}\nEND\n", words.join(",\n    ")));
        res.compile().expect("no se pudo compilar los recursos IMPT y PiPL");
    }
    println!("cargo:rerun-if-changed=build.rs");
}
