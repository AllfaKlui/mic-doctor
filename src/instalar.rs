//! Instalação: copia o app para Arquivos de Programas, cria os atalhos e sabe se desinstalar.

use crate::admin::largo;
use crate::{pasta, sistema};
use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};

#[link(name = "user32")]
extern "system" {
    fn MessageBoxW(janela: *mut c_void, texto: *const u16, titulo: *const u16, tipo: u32) -> i32;
}

const CHAVE: &str = r"HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\MicDoctor";
/// Marca que a pessoa preferiu usar o app sem instalar.
const NAO_INSTALAR: &str = "nao-instalar.txt";

fn caixa(texto: &str, tipo: u32) -> i32 {
    const NA_FRENTE: u32 = 0x0001_0000;
    let (texto, titulo) = (largo(texto), largo("Mic Doctor"));
    unsafe { MessageBoxW(std::ptr::null_mut(), texto.as_ptr(), titulo.as_ptr(), tipo | NA_FRENTE) }
}

fn perguntar(texto: &str) -> bool {
    const SIM_NAO: u32 = 0x04 | 0x20;
    const SIM: i32 = 6;
    caixa(texto, SIM_NAO) == SIM
}

fn avisar(texto: &str) {
    caixa(texto, 0x30);
}

fn destino() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("ProgramFiles")?).join("Mic Doctor").join("mic-doctor.exe"))
}

fn mesmo_arquivo(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// Texto pronto para ir entre aspas simples no PowerShell.
fn aspas(p: &Path) -> String {
    p.to_string_lossy().replace('\'', "''")
}

/// Atalho do Menu Iniciar e a entrada em "Aplicativos instalados". Pode repetir sem problema.
fn registrar(exe: &Path) {
    let pasta_app = exe.parent().map(aspas).unwrap_or_default();
    let exe = aspas(exe);
    let versao = env!("CARGO_PKG_VERSION");
    let _ = sistema::ps(&format!(
        r#"
$a = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path ([Environment]::GetFolderPath('CommonPrograms')) 'Mic Doctor.lnk'))
$a.TargetPath = '{exe}'
$a.WorkingDirectory = '{pasta_app}'
$a.Save()
$k = '{CHAVE}'
New-Item -Path $k -Force | Out-Null
$textos = @{{ DisplayName = 'Mic Doctor'; DisplayVersion = '{versao}'; Publisher = 'AllfaKlui'; DisplayIcon = '{exe}'; InstallLocation = '{pasta_app}'; UninstallString = '"{exe}" --desinstalar' }}
foreach ($n in $textos.Keys) {{ New-ItemProperty -Path $k -Name $n -Value $textos[$n] -PropertyType String -Force | Out-Null }}
foreach ($n in 'NoModify', 'NoRepair') {{ New-ItemProperty -Path $k -Name $n -Value 1 -PropertyType DWord -Force | Out-Null }}
"#
    ));
}

fn atalho_na_area_de_trabalho(exe: &Path) -> Result<(), String> {
    let pasta_app = exe.parent().map(aspas).unwrap_or_default();
    let exe = aspas(exe);
    sistema::ps(&format!(
        r#"
$ErrorActionPreference = 'Stop'
$a = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path ([Environment]::GetFolderPath('Desktop')) 'Mic Doctor.lnk'))
$a.TargetPath = '{exe}'
$a.WorkingDirectory = '{pasta_app}'
$a.Save()
"#
    ))
    .map(|_| ())
}

/// Chamada ao abrir, já como administrador. `true`: a cópia instalada foi aberta, esta deve sair.
pub fn oferecer() -> bool {
    let (Ok(atual), Some(destino)) = (std::env::current_exe(), destino()) else { return false };
    if mesmo_arquivo(&atual, &destino) {
        std::thread::spawn(move || registrar(&destino));
        return false;
    }
    if std::env::args().any(|a| a == "--bandeja") {
        return false;
    }
    let ja_instalado = destino.is_file();
    let recusa = pasta::dados().join(NAO_INSTALAR);
    if !ja_instalado && recusa.exists() {
        return false;
    }
    let pergunta = if ja_instalado {
        "O Mic Doctor já está instalado neste computador.\n\nTrocar a versão instalada por este arquivo?"
    } else {
        "Instalar o Mic Doctor neste computador?\n\nEle vai para Arquivos de Programas e aparece no Menu Iniciar.\n\nSe escolher \"Não\", ele abre daqui mesmo e não pergunta de novo."
    };
    if !perguntar(pergunta) {
        if !ja_instalado {
            let _ = fs::write(recusa, "");
        }
        return false;
    }
    let copia = destino
        .parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|_| fs::copy(&atual, &destino));
    if let Err(e) = copia {
        avisar(&format!("Não consegui instalar: {e}\n\nO app vai abrir daqui mesmo."));
        return false;
    }
    let _ = fs::remove_file(recusa);
    registrar(&destino);
    if perguntar("Criar um atalho na Área de Trabalho?") {
        if let Err(e) = atalho_na_area_de_trabalho(&destino) {
            avisar(&format!("Instalado, mas não consegui criar o atalho: {e}"));
        }
    }
    // Se já abria junto com o Windows, passa a abrir a cópia instalada.
    if sistema::inicia_com_windows() {
        let _ = sistema::agendar(&destino);
    }
    match std::process::Command::new(&destino).spawn() {
        Ok(_) => true,
        Err(e) => {
            avisar(&format!("Instalado, mas não consegui abrir a cópia nova: {e}"));
            false
        }
    }
}

/// Chamada por "Aplicativos instalados" do Windows (`--desinstalar`).
/// O que está em Documentos\Mic Doctor é da pessoa e fica.
pub fn desinstalar() {
    let (Ok(atual), Some(destino)) = (std::env::current_exe(), destino()) else { return };
    if !mesmo_arquivo(&atual, &destino) {
        return;
    }
    if !perguntar("Desinstalar o Mic Doctor?\n\nHistórico, nomes e sons continuam em Documentos\\Mic Doctor.") {
        return;
    }
    let exe = aspas(&destino);
    let eu = std::process::id();
    if sistema::inicia_com_windows() {
        let _ = sistema::iniciar_com_windows(false);
    }
    let _ = sistema::ps(&format!(
        r#"
$ErrorActionPreference = 'SilentlyContinue'
Get-Process mic-doctor | Where-Object {{ $_.Path -eq '{exe}' -and $_.Id -ne {eu} }} | Stop-Process -Force
foreach ($p in 'CommonPrograms', 'Desktop') {{ Remove-Item -LiteralPath (Join-Path ([Environment]::GetFolderPath($p)) 'Mic Doctor.lnk') -Force }}
Remove-Item -Path '{CHAVE}' -Force
"#
    ));
    let _ = fs::remove_file(pasta::dados().join(NAO_INSTALAR));
    // Um programa aberto não se apaga: o PowerShell termina o serviço depois que este fechar.
    // A pasta só sai se ficar vazia.
    let pasta_app = destino.parent().map(aspas).unwrap_or_default();
    let base = aspas(&destino.with_extension(""));
    sistema::ps_depois(&format!(
        "Start-Sleep -Seconds 3; Remove-Item -LiteralPath '{exe}','{base}.antigo','{base}.novo' -Force -ErrorAction SilentlyContinue; [IO.Directory]::Delete('{pasta_app}')"
    ));
    caixa("Mic Doctor desinstalado.", 0x40);
}
