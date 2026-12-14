//! Tudo que conversa com o Windows.

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

/// Fica aberto lendo em ciclo e sai sozinho se o programa (__PID__) fechar.
/// A porta de cada aparelho só é consultada quando ele aparece.
const CICLO: &str = r##"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$ErrorActionPreference = 'SilentlyContinue'
$locais = @{}
while (Get-Process -Id __PID__) {
  $d = @(Get-PnpDevice -Class AudioEndpoint,MEDIA,USB,HIDClass,WPD,XnaComposite,XboxComposite)
  $presentes = @{}
  $novos = @()
  foreach ($x in $d) {
    if ($x.Present -and $x.InstanceId -like 'USB\*') {
      $presentes[$x.InstanceId] = $true
      if (-not $locais.ContainsKey($x.InstanceId)) { $novos += $x.InstanceId }
    }
  }
  foreach ($k in @($locais.Keys)) { if (-not $presentes.ContainsKey($k)) { $locais.Remove($k) } }
  if ($novos.Count) {
    foreach ($id in $novos) { $locais[$id] = '' }
    Get-PnpDeviceProperty -InstanceId $novos -KeyName DEVPKEY_Device_LocationPaths |
      ForEach-Object { if ($_.Data) { $locais[$_.InstanceId] = @($_.Data)[0] } }
  }
  foreach ($x in $d) {
    [Console]::Out.WriteLine(("{0}`t{1}`t{2}`t{3}`t{4}`t{5}" -f $x.Class, $x.Present, [int]$x.ConfigManagerErrorCode, $x.InstanceId, $locais[$x.InstanceId], $x.FriendlyName))
  }
  $b = 'Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone'
  $bloqueado = 0
  foreach ($k in "HKLM:\$b", "HKCU:\$b", "HKCU:\$b\NonPackaged") {
    if ((Get-ItemProperty $k).Value -eq 'Deny') { $bloqueado = 1 }
  }
  [Console]::Out.WriteLine("#FIM`t" + (Get-Date -Format 'dd/MM HH:mm:ss') + "`t" + $bloqueado)
  [Console]::Out.Flush()
  Start-Sleep -Seconds 2
}
"##;

/// Junta as linhas até "#FIM \t hora \t privacidade" e entrega cada leitura completa.
fn ler_blocos(leitor: impl BufRead, mut entregar: impl FnMut(&str, &str, bool)) {
    let mut bloco = String::new();
    for linha in leitor.split(b'\n').map_while(Result::ok) {
        let linha = String::from_utf8_lossy(&linha);
        let linha = linha.trim_start_matches('\u{feff}').trim_end_matches('\r');
        match linha.strip_prefix("#FIM\t") {
            // Leitura vazia é falha do Windows, não "tudo desconectou".
            Some(fim) => {
                let (hora, bloqueado) = fim.split_once('\t').unwrap_or((fim, "0"));
                if !bloco.is_empty() {
                    entregar(&bloco, hora, bloqueado == "1");
                }
                bloco.clear();
            }
            None => {
                bloco.push_str(linha);
                bloco.push('\n');
            }
        }
    }
}

/// Entrega (dispositivos, hora) a cada leitura. Não volta nunca.
pub fn acompanhar(mut entregar: impl FnMut(Result<(&str, &str, bool), String>)) {
    loop {
        if cfg!(windows) {
            let script = CICLO.replace("__PID__", &std::process::id().to_string());
            let filho = comando("powershell")
                .args(["-NoProfile", "-NonInteractive", "-Command", &script])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();
            match filho {
                Ok(mut filho) => {
                    if let Some(saida) = filho.stdout.take() {
                        ler_blocos(BufReader::new(saida), |b, h, p| entregar(Ok((b, h, p))));
                    }
                    let _ = filho.kill();
                    let _ = filho.wait();
                    entregar(Err("a leitura parou; tentando de novo".into()));
                }
                Err(e) => entregar(Err(format!("não consegui abrir o PowerShell: {e}"))),
            }
            thread::sleep(Duration::from_secs(5));
        } else {
            // Modo demonstração: fora do Windows, lê um arquivo de exemplo.
            match std::env::var("MIC_DOCTOR_DEMO").ok().and_then(|a| std::fs::read_to_string(a).ok()) {
                Some(t) => entregar(Ok((&t, "--:--:--", std::env::var_os("MIC_DOCTOR_BLOQUEADO").is_some()))),
                None => entregar(Err("só funciona no Windows".into())),
            }
            thread::sleep(Duration::from_secs(2));
        }
    }
}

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

/// Deixa um script rodando e não espera terminar.
pub fn ps_depois(script: &str) {
    let _ = comando("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        // Fora da pasta do app, para ela poder ser apagada.
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn rodar(programa: &str, args: &[&str]) -> Result<(), String> {
    match comando(programa).args(args).output() {
        Ok(r) if r.status.success() => Ok(()),
        Ok(r) => Err(String::from_utf8_lossy(&r.stdout).trim().to_string()),
        Err(e) => Err(e.to_string()),
    }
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

const TAREFA: &str = "Mic Doctor";

/// Há uma tarefa para abrir junto com o Windows?
pub fn inicia_com_windows() -> bool {
    cfg!(windows) && ps(&format!("(Get-ScheduledTask -TaskName '{TAREFA}' -ErrorAction SilentlyContinue).TaskName"))
        .is_ok_and(|s| s.contains(TAREFA))
}

/// Usa o Agendador de Tarefas: é o jeito de abrir como administrador sem perguntar.
pub fn iniciar_com_windows(ligar: bool) -> Result<(), String> {
    if !cfg!(windows) {
        return Err("modo demonstração: nada foi alterado".into());
    }
    if !ligar {
        return ps(&format!("Unregister-ScheduledTask -TaskName '{TAREFA}' -Confirm:$false -ErrorAction Stop")).map(|_| ());
    }
    agendar(&std::env::current_exe().map_err(|e| e.to_string())?)
}

/// Cria (ou troca) a tarefa que abre `exe` junto com o Windows.
pub fn agendar(exe: &std::path::Path) -> Result<(), String> {
    let exe = exe.to_string_lossy().replace('\'', "''");
    ps(&format!(
        r#"
$u = [Security.Principal.WindowsIdentity]::GetCurrent().Name
$a = New-ScheduledTaskAction -Execute '{exe}' -Argument '--bandeja'
$t = New-ScheduledTaskTrigger -AtLogOn -User $u
$p = New-ScheduledTaskPrincipal -UserId $u -LogonType Interactive -RunLevel Highest
$s = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero)
Register-ScheduledTask -TaskName '{TAREFA}' -Action $a -Trigger $t -Principal $p -Settings $s -Force -ErrorAction Stop | Out-Null
"#
    ))
    .map(|_| ())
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

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn separa_as_leituras_e_ignora_as_vazias() {
        let t = "\u{feff}a\r\nb\r\n#FIM\t01\r\n#FIM\t02\r\nc\r\n#FIM\t03\t1\r\nincompleta\r\n";
        let mut r = Vec::new();
        ler_blocos(t.as_bytes(), |b, h, p| r.push(format!("{}|{h}|{p}", b.replace('\n', ","))));
        assert_eq!(r, ["a,b,|01|false", "c,|03|true"]);
    }
}
