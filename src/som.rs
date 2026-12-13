//! Sons de aviso: os prontos são gerados aqui; os do usuário ficam na pasta `sons`.

use crate::sistema;
use std::fs;
use std::path::Path;

pub const PRONTOS: [&str; 4] = ["Bipe", "Alarme", "Gota", "Sino"];
const TAXA: u32 = 44100;

/// Só letras, números, espaço, "-" e "_": o nome vira nome de arquivo.
pub fn nome_valido(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 30
        && n.chars().all(|c| c.is_ascii_alphanumeric() || " -_".contains(c))
        && !PRONTOS.contains(&n)
        && n != "nenhum"
}

pub fn listar(pasta: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(pasta)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|a| a.file_name().to_str()?.strip_suffix(".wav").map(String::from))
        .filter(|n| nome_valido(n))
        .collect();
    v.sort();
    v
}

fn wav(amostras: &[i16]) -> Vec<u8> {
    let dados = amostras.len() as u32 * 2;
    let mut v = Vec::with_capacity(44 + dados as usize);
    v.extend(b"RIFF");
    v.extend((36 + dados).to_le_bytes());
    v.extend(b"WAVEfmt ");
    v.extend(16u32.to_le_bytes());
    v.extend(1u16.to_le_bytes()); // PCM
    v.extend(1u16.to_le_bytes()); // mono
    v.extend(TAXA.to_le_bytes());
    v.extend((TAXA * 2).to_le_bytes());
    v.extend(2u16.to_le_bytes());
    v.extend(16u16.to_le_bytes());
    v.extend(b"data");
    v.extend(dados.to_le_bytes());
    amostras.iter().for_each(|a| v.extend(a.to_le_bytes()));
    v
}

fn pronto(nome: &str) -> Option<Vec<u8>> {
    // (frequência inicial, frequência final, segundos); frequência 0 é pausa.
    let notas: &[(f32, f32, f32)] = match nome {
        "Bipe" => &[(880.0, 880.0, 0.15), (0.0, 0.0, 0.08), (880.0, 880.0, 0.15)],
        "Alarme" => &[(700.0, 1100.0, 0.3), (1100.0, 700.0, 0.3), (700.0, 1100.0, 0.3)],
        "Gota" => &[(1200.0, 400.0, 0.25)],
        "Sino" => &[(1046.0, 1046.0, 0.2), (784.0, 784.0, 0.5)],
        _ => return None,
    };
    let mut a = Vec::new();
    for &(de, ate, segundos) in notas {
        let n = (segundos * TAXA as f32) as usize;
        let mut fase = 0.0f32;
        for i in 0..n {
            fase += std::f32::consts::TAU * (de + (ate - de) * i as f32 / n as f32) / TAXA as f32;
            // Entrada e saída suaves para não estalar.
            let envelope = (i.min(n - i) as f32 / 400.0).min(1.0);
            a.push((fase.sin() * envelope * 24000.0) as i16);
        }
    }
    Some(wav(&a))
}

/// Confere o formato que a tela envia (WAV PCM de 16 bits, cabeçalho de 44 bytes).
pub fn wav_valido(d: &[u8]) -> bool {
    d.len() > 44
        && &d[0..4] == b"RIFF"
        && &d[8..16] == b"WAVEfmt "
        && d[20..22] == [1, 0]
        && d[34..36] == [16, 0]
        && &d[36..40] == b"data"
}

fn com_volume(mut d: Vec<u8>, volume: u32) -> Vec<u8> {
    for par in d[44..].chunks_exact_mut(2) {
        let a = i16::from_le_bytes([par[0], par[1]]) as i32 * volume.min(100) as i32 / 100;
        par.copy_from_slice(&(a as i16).to_le_bytes());
    }
    d
}

/// Toca e espera terminar. Chame em uma thread separada.
pub fn tocar(nome: &str, pasta: &Path, volume: u32) {
    let dados = pronto(nome).or_else(|| {
        nome_valido(nome).then(|| fs::read(pasta.join(format!("{nome}.wav"))).ok()).flatten()
    });
    let Some(dados) = dados.filter(|d| wav_valido(d)) else { return };
    if !cfg!(windows) {
        println!("tocaria {nome} a {volume}%");
        return;
    }
    let arquivo = std::env::temp_dir().join("mic-doctor-aviso.wav");
    if fs::write(&arquivo, com_volume(dados, volume)).is_ok() {
        let caminho = arquivo.to_string_lossy().replace('\'', "''");
        let _ = sistema::ps(&format!("(New-Object Media.SoundPlayer '{caminho}').PlaySync()"));
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn prontos_sao_wav_e_volume_zero_silencia() {
        for n in PRONTOS {
            let d = pronto(n).unwrap();
            assert!(wav_valido(&d));
            assert!(com_volume(d, 0)[44..].iter().all(|b| *b == 0));
        }
    }

    #[test]
    fn nome_nao_sai_da_pasta() {
        assert!(nome_valido("meu som_2"));
        assert!(!nome_valido("..\\x") && !nome_valido("a/b") && !nome_valido("Bipe"));
    }
}
