//! Busca a versão nova nas Releases do GitHub e troca o próprio .exe.

use crate::sistema;
use std::fs;

const API: &str = "https://api.github.com/repos/AllfaKlui/mic-doctor/releases/latest";

#[derive(Debug, PartialEq)]
pub struct Versao {
    pub numero: u32,
    /// Como aparece para o usuário (ex.: "2.0.1").
    pub nome: String,
    pub url: String,
    pub sha256: String,
}

/// Número do build no GitHub (0 quando compilado fora dele).
pub fn atual() -> u32 {
    option_env!("MIC_DOCTOR_BUILD").and_then(|v| v.parse().ok()).unwrap_or(0)
}

/// Linha esperada: build-N \t url \t sha256:hex \t título da Release
fn interpretar(linha: &str) -> Option<Versao> {
    let mut p = linha.trim().split('\t');
    let numero = p.next()?.strip_prefix("build-")?.parse().ok()?;
    let url = p.next()?;
    let sha256 = p.next()?.strip_prefix("sha256:")?;
    // O título é "Mic Doctor 2.0.0 (build N)"; sem versão nele, mostra o número do build.
    let nome = p
        .next()
        .and_then(|t| t.split_whitespace().find(|v| v.matches('.').count() == 2))
        .map_or_else(|| format!("build {numero}"), String::from);
    let url_ok = url.starts_with("https://github.com/AllfaKlui/mic-doctor/releases/download/")
        && !url.contains('\'');
    let hash_ok = sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit());
    (url_ok && hash_ok).then(|| Versao { numero, nome, url: url.into(), sha256: sha256.into() })
}

pub fn consultar() -> Result<Versao, String> {
    let script = format!(
        r#"
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$r = Invoke-RestMethod -UseBasicParsing -Uri '{API}' -Headers @{{'User-Agent'='mic-doctor'}} -ErrorAction Stop
$a = $r.assets | Where-Object {{ $_.name -eq 'mic-doctor.exe' }} | Select-Object -First 1
"{{0}}`t{{1}}`t{{2}}`t{{3}}" -f $r.tag_name, $a.browser_download_url, $a.digest, $r.name
"#
    );
    let saida = sistema::ps(&script).map_err(|_| {
        "Não achei nenhuma versão. Confira a internet e se o repositório está público e tem uma Release.".to_string()
    })?;
    interpretar(&saida).ok_or_else(|| "A Release encontrada não está no formato esperado.".into())
}

/// Baixa, confere o arquivo, troca o .exe e abre o novo.
pub fn instalar() -> Result<(), String> {
    let v = consultar()?;
    if v.numero <= atual() {
        return Err("Você já está na versão mais nova.".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let novo = exe.with_extension("novo");
    let antigo = exe.with_extension("antigo");
    let destino = novo.to_string_lossy().replace('\'', "''");
    sistema::ps(&format!(
        r#"
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
$ProgressPreference = 'SilentlyContinue'
Invoke-WebRequest -UseBasicParsing -Uri '{}' -OutFile '{destino}' -ErrorAction Stop
if ((Get-FileHash -Algorithm SHA256 -LiteralPath '{destino}').Hash -ne '{}') {{ Remove-Item -LiteralPath '{destino}'; throw 'arquivo diferente do publicado' }}
"#,
        v.url, v.sha256
    ))
    .map_err(|e| format!("Falha no download: {e}"))?;

    // O Windows deixa renomear um programa aberto, mas não sobrescrever.
    let _ = fs::remove_file(&antigo);
    fs::rename(&exe, &antigo).map_err(|e| format!("Não consegui trocar o arquivo: {e}"))?;
    let aberto = fs::rename(&novo, &exe)
        .and_then(|_| std::process::Command::new(&exe).spawn().map(|_| ()));
    if let Err(e) = aberto {
        // Volta a versão anterior.
        let _ = fs::rename(&antigo, &exe);
        return Err(format!("Não consegui abrir a versão nova: {e}"));
    }
    Ok(())
}

/// Apaga a sobra da atualização anterior.
pub fn limpar() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = fs::remove_file(exe.with_extension("antigo"));
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_aceita_release_do_repositorio_com_hash() {
        let h = "a".repeat(64);
        let url = "https://github.com/AllfaKlui/mic-doctor/releases/download/build-7/mic-doctor.exe";
        assert_eq!(interpretar(&format!("build-7\t{url}\tsha256:{h}\r\n")).unwrap().numero, 7);
        let com_nome = format!("build-7\t{url}\tsha256:{h}\tMic Doctor 2.0.1 (build 7)");
        assert_eq!(interpretar(&com_nome).unwrap().nome, "2.0.1");
        assert!(interpretar(&format!("build-7\thttps://exemplo.com/x.exe\tsha256:{h}")).is_none());
        assert!(interpretar(&format!("build-7\t{url}\t")).is_none());
    }
}
