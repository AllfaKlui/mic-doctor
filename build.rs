// Prepara o .exe no Windows: ícone e manifesto.
// O administrador é pedido em src/admin.rs, para o ícone não ganhar o escudo.
use std::fs;

/// Uma entrada de um arquivo .res (tipo e nome numéricos).
fn entrada(res: &mut Vec<u8>, tipo: u16, nome: u16, dados: &[u8]) {
    res.extend((dados.len() as u32).to_le_bytes());
    res.extend(32u32.to_le_bytes());
    for v in [0xFFFF, tipo, 0xFFFF, nome] {
        res.extend(v.to_le_bytes());
    }
    res.extend(0u32.to_le_bytes()); // DataVersion
    res.extend(0x1030u16.to_le_bytes()); // MemoryFlags
    res.extend(0x0409u16.to_le_bytes()); // idioma
    res.extend([0; 8]); // Version e Characteristics
    res.extend(dados);
    while res.len() % 4 != 0 {
        res.push(0);
    }
}

/// Converte o .ico em um .res que o linker da Microsoft aceita.
fn recurso_do_icone(ico: &[u8]) -> Vec<u8> {
    let u16le = |i: usize| u16::from_le_bytes([ico[i], ico[i + 1]]);
    let u32le = |i: usize| u32::from_le_bytes([ico[i], ico[i + 1], ico[i + 2], ico[i + 3]]) as usize;
    let total = u16le(4);
    // Entrada vazia que abre todo .res.
    let mut res = vec![0, 0, 0, 0, 32, 0, 0, 0, 0xFF, 0xFF, 0, 0, 0xFF, 0xFF, 0, 0];
    res.extend([0; 16]);
    let mut grupo = ico[..6].to_vec();
    for n in 0..total {
        let e = 6 + 16 * n as usize;
        let (tamanho, inicio) = (u32le(e + 8), u32le(e + 12));
        entrada(&mut res, 3, n + 1, &ico[inicio..inicio + tamanho]); // RT_ICON
        grupo.extend(&ico[e..e + 12]);
        grupo.extend((n + 1).to_le_bytes());
    }
    entrada(&mut res, 14, 1, &grupo); // RT_GROUP_ICON
    res
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=icone.ico");
    let alvo = |v: &str| std::env::var(v).unwrap_or_default();
    if alvo("CARGO_CFG_TARGET_OS") == "windows" && alvo("CARGO_CFG_TARGET_ENV") == "msvc" {
        let res = std::path::Path::new(&alvo("OUT_DIR")).join("icone.res");
        fs::write(&res, recurso_do_icone(&fs::read("icone.ico").expect("falta icone.ico"))).unwrap();
        println!("cargo:rustc-link-arg-bins={}", res.display());
        println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:level='asInvoker' uiAccess='false'");
    }
}
