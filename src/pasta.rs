//! Onde o programa guarda os arquivos: Documentos\Mic Doctor.

use crate::sistema;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Arquivos que as versões antigas criavam ao lado do .exe.
const ANTIGOS: [&str; 7] = [
    "apelidos.tsv", "portas.tsv", "sons.tsv", "volume.txt", "historico.tsv", "mic-doctor.log", "sem-som.txt",
];

fn ao_lado_do_exe() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| ".".into())
}

fn documentos() -> Option<PathBuf> {
    // Fora do Windows só existe o modo demonstração.
    if !cfg!(windows) {
        return std::env::var_os("MIC_DOCTOR_DOCS").map(PathBuf::from);
    }
    // Pergunta ao Windows: a pasta Documentos pode estar no OneDrive ou em outro disco.
    let s = sistema::ps("[Environment]::GetFolderPath('MyDocuments')").ok()?;
    let p = PathBuf::from(s.trim().trim_start_matches('\u{feff}'));
    p.is_absolute().then_some(p)
}

/// Move um arquivo sem apagar nada que já exista no destino.
fn mover(de: &Path, para: &Path) {
    if !de.is_file() || para.exists() {
        return;
    }
    // Entre discos diferentes o rename falha: copia e só então apaga.
    if fs::rename(de, para).is_err() && fs::copy(de, para).is_ok() {
        let _ = fs::remove_file(de);
    }
}

fn trazer_antigos(de: &Path, para: &Path) {
    for nome in ANTIGOS {
        mover(&de.join(nome), &para.join(nome));
    }
    let sons = de.join("sons");
    if sons.is_dir() && fs::create_dir_all(para.join("sons")).is_ok() {
        for a in fs::read_dir(&sons).into_iter().flatten().flatten() {
            if a.path().extension().is_some_and(|e| e == "wav") {
                mover(&a.path(), &para.join("sons").join(a.file_name()));
            }
        }
        let _ = fs::remove_dir(&sons); // só sai se ficou vazia
    }
}

/// Pasta dos arquivos. Na primeira chamada cria e traz os antigos.
pub fn dados() -> &'static Path {
    static PASTA: OnceLock<PathBuf> = OnceLock::new();
    PASTA.get_or_init(|| {
        let antiga = ao_lado_do_exe();
        match documentos().map(|d| d.join("Mic Doctor")) {
            Some(p) if fs::create_dir_all(&p).is_ok() => {
                trazer_antigos(&antiga, &p);
                p
            }
            _ => antiga,
        }
    })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn traz_antigos_sem_sobrescrever() {
        let base = std::env::temp_dir().join(format!("md-teste-{}", std::process::id()));
        let (de, para) = (base.join("de"), base.join("para"));
        fs::create_dir_all(de.join("sons")).unwrap();
        fs::create_dir_all(&para).unwrap();
        fs::write(de.join("apelidos.tsv"), "velho").unwrap();
        fs::write(de.join("volume.txt"), "velho").unwrap();
        fs::write(para.join("volume.txt"), "novo").unwrap();
        fs::write(de.join("sons").join("a.wav"), "x").unwrap();
        fs::write(de.join("outro.txt"), "x").unwrap();
        trazer_antigos(&de, &para);
        assert_eq!(fs::read_to_string(para.join("apelidos.tsv")).unwrap(), "velho");
        assert_eq!(fs::read_to_string(para.join("volume.txt")).unwrap(), "novo");
        assert!(para.join("sons").join("a.wav").exists() && !de.join("sons").exists());
        assert!(de.join("outro.txt").exists());
        fs::remove_dir_all(base).unwrap();
    }
}
