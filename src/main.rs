mod analise;

use analise::{interpretar, Dispositivo};
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::process::Command;
use std::{thread, time::Duration};

const LISTAR: &str = r#"
Get-PnpDevice -Class AudioEndpoint,MEDIA,USB -ErrorAction SilentlyContinue | ForEach-Object {
  "{0}`t{1}`t{2}`t{3}`t{4}" -f $_.Class, $_.Present, [int]$_.ConfigManagerErrorCode, $_.InstanceId, $_.FriendlyName
}
"#;

const PRIVACIDADE: &str = r#"
$b = 'Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone'
foreach ($k in "HKLM:\$b", "HKCU:\$b", "HKCU:\$b\NonPackaged") {
  $v = (Get-ItemProperty $k -ErrorAction SilentlyContinue).Value
  if ($v -eq 'Deny') { $k }
}
"#;

fn ps(script: &str) -> Result<String, String> {
    let completo = format!("[Console]::OutputEncoding = [Text.Encoding]::UTF8\n{script}");
    let r = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &completo])
        .output()
        .map_err(|e| format!("não consegui abrir o PowerShell: {e}"))?;
    if r.status.success() {
        Ok(String::from_utf8_lossy(&r.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&r.stderr).trim().to_string())
    }
}

fn rodar(programa: &str, args: &[&str]) -> bool {
    Command::new(programa)
        .args(args)
        .output()
        .map(|r| r.status.success())
        .unwrap_or(false)
}

fn listar() -> Result<Vec<Dispositivo>, String> {
    ps(LISTAR).map(|s| interpretar(&s))
}

fn perguntar(texto: &str) -> String {
    print!("{texto} ");
    io::stdout().flush().ok();
    let mut r = String::new();
    // Entrada encerrada conta como "sair".
    if io::stdin().read_line(&mut r).unwrap_or(0) == 0 {
        return "0".into();
    }
    r.trim().to_lowercase()
}

fn confirmar(texto: &str) -> bool {
    perguntar(&format!("{texto} [s/N]")) == "s"
}

fn diagnosticar() {
    println!("\nVarrendo dispositivos...");
    let lista = match listar() {
        Ok(l) => l,
        Err(e) => return println!("Falhou: {e}"),
    };
    for d in &lista {
        let tipo = if d.eh_entrada() { "ENTRADA" } else { d.classe.as_str() };
        println!("\n[{tipo}] {}\n  situação: {}\n  id: {}", d.nome, d.situacao(), d.id);
    }
    if !lista.iter().any(|d| d.eh_entrada() && d.presente && d.codigo == 0) {
        println!("\n>> Nenhum microfone ativo agora.");
    }
    match ps(PRIVACIDADE) {
        Ok(s) if !s.trim().is_empty() => {
            println!("\n>> O acesso ao microfone está BLOQUEADO na privacidade do Windows.")
        }
        Ok(_) => println!("\nPrivacidade do microfone: sem bloqueio encontrado."),
        Err(e) => println!("\nNão consegui ler a privacidade: {e}"),
    }
}

fn corrigir() {
    if !rodar("net", &["session"]) {
        return println!("\nFeche e abra o programa com botão direito > Executar como administrador.");
    }
    let relatar = |ok: bool| println!("{}", if ok { "  feito" } else { "  não funcionou" });

    if confirmar("\n1) Procurar hardware novo de novo?") {
        relatar(rodar("pnputil", &["/scan-devices"]));
    }

    for d in listar().unwrap_or_default() {
        // O id vai entre aspas simples no PowerShell.
        let id = d.id.replace('\'', "''");
        if d.desativado() && confirmar(&format!("Reativar \"{}\"?", d.nome)) {
            relatar(ps(&format!("Enable-PnpDevice -InstanceId '{id}' -Confirm:$false -ErrorAction Stop")).is_ok());
        } else if d.com_erro() && confirmar(&format!("Reiniciar \"{}\" ({})?", d.nome, d.situacao())) {
            relatar(rodar("pnputil", &["/restart-device", &d.id]));
        }
    }

    if confirmar("2) Reiniciar o áudio do Windows? (o som para por alguns segundos)") {
        relatar(ps("Restart-Service -Name AudioEndpointBuilder -Force -ErrorAction Stop; Start-Service Audiosrv -ErrorAction Stop").is_ok());
    }

    if confirmar("3) Desligar a suspensão seletiva de USB? (causa comum de mic que some)") {
        let ok = ["/setacvalueindex", "/setdcvalueindex"].iter().all(|modo| {
            rodar("powercfg", &[modo, "SCHEME_CURRENT", "2a737441-1930-4402-8d77-b2bebba308a3", "48e6b7a6-50f5-4782-a5d4-53bb8f07e226", "0"])
        }) && rodar("powercfg", &["/setactive", "SCHEME_CURRENT"]);
        relatar(ok);
    }

    if confirmar("4) Abrir a tela de privacidade do microfone?") {
        relatar(rodar("cmd", &["/C", "start", "ms-settings:privacy-microphone"]));
    }
    println!("\nPronto. Feche e abra o Discord e rode o diagnóstico de novo.");
}

fn registrar(texto: &str) {
    let hora = ps("Get-Date -Format 'dd/MM HH:mm:ss'").unwrap_or_default();
    let linha = format!("{} {texto}", hora.trim());
    println!("{linha}");
    match OpenOptions::new().create(true).append(true).open("mic-doctor.log") {
        Ok(mut f) => {
            writeln!(f, "{linha}").ok();
        }
        Err(e) => println!("(não consegui gravar o log: {e})"),
    }
}

fn monitorar() {
    println!("\nMonitorando. Deixe aberto e use o PC normal. Ctrl+C para parar.");
    let mut antes: Option<Vec<Dispositivo>> = None;
    loop {
        // Se a leitura falhar, mantém o estado anterior para não gerar alarme falso.
        if let Ok(agora) = listar() {
            match &antes {
                None => registrar("monitor iniciado"),
                Some(a) => {
                    for d in &agora {
                        let velho = a.iter().find(|v| v.id == d.id);
                        if velho.map(|v| v.situacao()) != Some(d.situacao()) {
                            registrar(&format!("{}: {}", d.nome, d.situacao()));
                        }
                    }
                    for v in a.iter().filter(|v| !agora.iter().any(|d| d.id == v.id)) {
                        registrar(&format!("{}: sumiu da lista", v.nome));
                    }
                }
            }
            antes = Some(agora);
        }
        thread::sleep(Duration::from_secs(3));
    }
}

fn main() {
    if !cfg!(windows) {
        eprintln!("O mic-doctor só funciona no Windows.");
        return;
    }
    loop {
        println!("\n=== mic-doctor ===\n1 - Diagnosticar (não muda nada)\n2 - Corrigir (pergunta antes de cada passo)\n3 - Monitorar quedas\n0 - Sair");
        match perguntar("Opção:").as_str() {
            "1" => diagnosticar(),
            "2" => corrigir(),
            "3" => monitorar(),
            "0" => break,
            _ => println!("Opção inválida."),
        }
    }
}
