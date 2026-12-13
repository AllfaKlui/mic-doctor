//! Tudo que conversa com o Windows.

use std::process::Command;

const LISTAR: &str = r#"
$d = @(Get-PnpDevice -Class AudioEndpoint,MEDIA,USB,HIDClass,WPD,XnaComposite,XboxComposite -ErrorAction SilentlyContinue)
$usb = @($d | Where-Object { $_.InstanceId -like 'USB\*' } | ForEach-Object { $_.InstanceId })
$locais = @{}
if ($usb.Count) {
  Get-PnpDeviceProperty -InstanceId $usb -KeyName DEVPKEY_Device_LocationPaths -ErrorAction SilentlyContinue |
    ForEach-Object { if ($_.Data) { $locais[$_.InstanceId] = @($_.Data)[0] } }
}
$d | ForEach-Object {
  "{0}`t{1}`t{2}`t{3}`t{4}`t{5}" -f $_.Class, $_.Present, [int]$_.ConfigManagerErrorCode, $_.InstanceId, $locais[$_.InstanceId], $_.FriendlyName
}
"#;

fn comando(programa: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(programa);
    // Sem janelas pretas piscando.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c
}

pub fn ps(script: &str) -> Result<String, String> {
    let completo = format!("[Console]::OutputEncoding = [Text.Encoding]::UTF8\n{script}");
    let r = comando("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &completo])
        .output()
        .map_err(|e| format!("não consegui abrir o PowerShell: {e}"))?;
    if r.status.success() {
        Ok(String::from_utf8_lossy(&r.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&r.stderr).trim().to_string())
    }
}

fn rodar(programa: &str, args: &[&str]) -> Result<(), String> {
    match comando(programa).args(args).output() {
        Ok(r) if r.status.success() => Ok(()),
        Ok(r) => Err(String::from_utf8_lossy(&r.stdout).trim().to_string()),
        Err(e) => Err(e.to_string()),
    }
}

pub fn listar() -> Result<String, String> {
    // Modo demonstração: fora do Windows, lê um arquivo de exemplo.
    if !cfg!(windows) {
        let arquivo = std::env::var("MIC_DOCTOR_DEMO").map_err(|_| "só funciona no Windows".to_string())?;
        return std::fs::read_to_string(arquivo).map_err(|e| e.to_string());
    }
    ps(LISTAR)
}

pub fn hora() -> String {
    if !cfg!(windows) {
        return "--:--:--".into();
    }
    ps("Get-Date -Format 'dd/MM HH:mm:ss'").unwrap_or_default().trim().to_string()
}

pub fn privacidade_bloqueada() -> bool {
    cfg!(windows)
        && ps(r#"
$b = 'Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone'
foreach ($k in "HKLM:\$b", "HKCU:\$b", "HKCU:\$b\NonPackaged") {
  if ((Get-ItemProperty $k -ErrorAction SilentlyContinue).Value -eq 'Deny') { 'sim' }
}
"#)
        .is_ok_and(|s| s.contains("sim"))
}

fn suspensao_usb(valor: &str) -> Result<(), String> {
    for modo in ["/setacvalueindex", "/setdcvalueindex"] {
        rodar("powercfg", &[modo, "SCHEME_CURRENT", "2a737441-1930-4402-8d77-b2bebba308a3", "48e6b7a6-50f5-4782-a5d4-53bb8f07e226", valor])?;
    }
    rodar("powercfg", &["/setactive", "SCHEME_CURRENT"])
}

/// `id` já foi conferido contra a lista atual por quem chama.
pub fn executar(acao: &str, id: &str) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("modo demonstração: nada foi alterado".into());
    }
    match acao {
        "procurar" => rodar("pnputil", &["/scan-devices"]),
        "reativar" => ps(&format!(
            "Enable-PnpDevice -InstanceId '{}' -Confirm:$false -ErrorAction Stop",
            id.replace('\'', "''")
        ))
        .map(|_| ()),
        "reiniciar" => rodar("pnputil", &["/restart-device", id]),
        "reinstalar" => {
            rodar("pnputil", &["/remove-device", id])?;
            rodar("pnputil", &["/scan-devices"])
        }
        "audio" => ps("Restart-Service -Name AudioEndpointBuilder -Force -ErrorAction Stop; Start-Service Audiosrv -ErrorAction Stop").map(|_| ()),
        "usb_desligar" => suspensao_usb("0"),
        "usb_religar" => suspensao_usb("1"),
        "privacidade" => rodar("explorer", &["ms-settings:privacy-microphone"]).or(Ok(())),
        "som" => rodar("control", &["mmsys.cpl"]),
        _ => Err("ação desconhecida".into()),
    }
}

pub fn abrir_pasta(caminho: &std::path::Path) -> Result<(), String> {
    if !cfg!(windows) {
        return Err(format!("pasta: {}", caminho.display()));
    }
    // O explorer devolve erro mesmo quando abre, então só confere se iniciou.
    comando("explorer").arg(caminho).spawn().map(|_| ()).map_err(|e| e.to_string())
}

pub fn abrir_navegador(url: &str) {
    // Pelo explorer o navegador abre sem permissão de administrador.
    if cfg!(windows) {
        let _ = comando("explorer").arg(url).spawn();
    } else {
        println!("{url}");
    }
}
