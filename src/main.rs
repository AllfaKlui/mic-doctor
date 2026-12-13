#![windows_subsystem = "windows"]

mod analise;
mod atualizar;
#[cfg(windows)]
mod janela;
mod sistema;

use analise::{comparar, interpretar, nome_amigavel, Dispositivo};
use std::collections::hash_map::RandomState;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, OpenOptions};
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::thread;

const TELA: &str = include_str!("tela.html");

#[derive(Default)]
struct Estado {
    dispositivos: Vec<Dispositivo>,
    apelidos: HashMap<String, String>,
    portas: HashMap<String, String>,
    /// (hora, texto, explicação), o mais recente primeiro.
    eventos: VecDeque<(String, String, String)>,
    quedas: HashMap<String, Vec<Instant>>,
    bloqueado: bool,
    erro: String,
}

type Compartilhado = Arc<Mutex<Estado>>;

/// Os arquivos ficam na mesma pasta do .exe.
fn arquivo(nome: &str) -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(nome)))
        .unwrap_or_else(|| nome.into())
}

fn carregar(nome: &str) -> HashMap<String, String> {
    fs::read_to_string(arquivo(nome))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

fn salvar(nome: &str, mapa: &HashMap<String, String>) {
    let texto: String = mapa.iter().map(|(a, b)| format!("{a}\t{b}\n")).collect();
    let _ = fs::write(arquivo(nome), texto);
}

fn som_ligado() -> bool {
    !arquivo("sem-som.txt").exists()
}

fn monitorar(estado: Compartilhado) {
    let mut primeira = true;
    loop {
        match sistema::listar() {
            Ok(saida) => atualizar(&estado, interpretar(&saida), &mut primeira),
            Err(e) => estado.lock().unwrap().erro = e,
        }
        thread::sleep(Duration::from_secs(2));
    }
}

fn atualizar(estado: &Compartilhado, agora: Vec<Dispositivo>, primeira: &mut bool) {
    let novos = {
        let e = estado.lock().unwrap();
        if *primeira {
            Vec::new()
        } else {
            comparar(&e.dispositivos, &agora, &|d| {
                let todos = if d.presente { &agora } else { &e.dispositivos };
                nome_amigavel(d, todos, &e.apelidos, &e.portas)
            })
        }
    };
    let hora = if novos.is_empty() { String::new() } else { sistema::hora() };
    let bloqueado = if *primeira { sistema::privacidade_bloqueada() } else { estado.lock().unwrap().bloqueado };

    let mut e = estado.lock().unwrap();
    for ev in novos {
        let mut explicacao = ev.explicacao;
        // Só o microfone faz barulho; outros aparelhos ficam só na lista.
        if ev.caiu && ev.id.to_uppercase().starts_with("SWD\\MMDEVAPI\\{0.0.1.") && som_ligado() {
            thread::spawn(sistema::alerta);
        }
        if ev.caiu {
            let lista = e.quedas.entry(ev.id).or_default();
            lista.retain(|t| t.elapsed() < Duration::from_secs(600));
            lista.push(Instant::now());
            if lista.len() >= 3 {
                explicacao = format!("{explicacao} Já são {} quedas em 10 minutos: troque o cabo ou a porta.", lista.len());
            }
        }
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(arquivo("mic-doctor.log")) {
            let _ = writeln!(f, "{hora} {} | {explicacao}", ev.texto);
        }
        e.eventos.push_front((hora.clone(), ev.texto, explicacao));
        e.eventos.truncate(100);
    }

    // Lembra o que estava em cada porta USB, para nomear falhas depois.
    let mut mudou = false;
    for d in agora.iter().filter(|d| d.ok() && d.eh_aparelho_usb() && !d.nao_identificado() && !d.local.is_empty()) {
        let nome = nome_amigavel(d, &agora, &e.apelidos, &e.portas);
        if e.portas.get(&d.local) != Some(&nome) {
            e.portas.insert(d.local.clone(), nome);
            mudou = true;
        }
    }
    if mudou {
        salvar("portas.tsv", &e.portas);
    }
    e.dispositivos = agora;
    e.bloqueado = bloqueado;
    e.erro.clear();
    *primeira = false;
}

fn json(s: &str) -> String {
    let mut r = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => r.push_str("\\\""),
            '\\' => r.push_str("\\\\"),
            c if c < ' ' => r.push(' '),
            c => r.push(c),
        }
    }
    r.push('"');
    r
}

fn estado_json(e: &Estado) -> String {
    let mut repetidos: HashSet<String> = e
        .dispositivos
        .iter()
        .filter(|d| d.relevante() && d.presente)
        .map(|d| nome_amigavel(d, &e.dispositivos, &e.apelidos, &e.portas))
        .collect();
    let dispositivos: Vec<String> = e
        .dispositivos
        .iter()
        .filter(|d| d.relevante())
        .filter(|d| d.presente || repetidos.insert(nome_amigavel(d, &e.dispositivos, &e.apelidos, &e.portas)))
        .map(|d| {
            let tipo = if d.eh_entrada() {
                "Microfone"
            } else if d.controle().is_some() {
                "Controle"
            } else if d.classe == "MEDIA" {
                "Áudio"
            } else {
                "USB"
            };
            let nivel = if d.com_erro() || d.desativado() { "erro" } else if d.presente { "ok" } else { "fora" };
            format!(
                "{{\"id\":{},\"nome\":{},\"tipo\":\"{tipo}\",\"nivel\":\"{nivel}\",\"situacao\":{},\"desativado\":{}}}",
                json(&d.id),
                json(&nome_amigavel(d, &e.dispositivos, &e.apelidos, &e.portas)),
                json(&d.situacao()),
                d.desativado()
            )
        })
        .collect();
    let eventos: Vec<String> = e
        .eventos
        .iter()
        .map(|(h, t, x)| format!("[{},{},{}]", json(h), json(t), json(x)))
        .collect();
    format!(
        "{{\"som\":{},\"versao\":{},\"lido\":{},\"erro\":{},\"bloqueado\":{},\"dispositivos\":[{}],\"eventos\":[{}]}}",
        som_ligado(),
        atualizar::atual(),
        !e.dispositivos.is_empty(),
        json(&e.erro),
        e.bloqueado,
        dispositivos.join(","),
        eventos.join(",")
    )
}

fn responder(mut s: &TcpStream, status: &str, tipo: &str, corpo: &str) {
    let _ = write!(
        s,
        "HTTP/1.1 {status}\r\nContent-Type: {tipo}; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{corpo}",
        corpo.len()
    );
}

fn atender(s: TcpStream, estado: Compartilhado, base: &str, host: &str) -> Option<()> {
    s.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut leitor = BufReader::new(s.try_clone().ok()?).take(16 * 1024);
    let mut primeira = String::new();
    leitor.read_line(&mut primeira).ok()?;
    let mut partes = primeira.split_whitespace();
    let (metodo, caminho) = (partes.next()?.to_string(), partes.next()?.to_string());
    let (mut tamanho, mut host_ok) = (0usize, false);
    loop {
        let mut linha = String::new();
        if leitor.read_line(&mut linha).ok()? == 0 || linha == "\r\n" {
            break;
        }
        if let Some((nome, valor)) = linha.split_once(':') {
            match nome.to_ascii_lowercase().as_str() {
                "content-length" => tamanho = valor.trim().parse().unwrap_or(0),
                "host" => host_ok = valor.trim() == host,
                _ => {}
            }
        }
    }
    // Só responde a quem tem o endereço secreto desta execução.
    let rota = match caminho.strip_prefix(base) {
        Some(r) if host_ok => r,
        _ => {
            responder(&s, "403 Forbidden", "text/plain", "negado");
            return None;
        }
    };
    let mut corpo = vec![0; tamanho.min(2000)];
    leitor.read_exact(&mut corpo).ok()?;
    let corpo = String::from_utf8(corpo).ok()?;
    let (a, b) = corpo.split_once('\t').unwrap_or((&corpo, ""));

    match (metodo.as_str(), rota) {
        ("GET", "") => responder(&s, "200 OK", "text/html", TELA),
        ("GET", "estado") => {
            let texto = estado_json(&estado.lock().unwrap());
            responder(&s, "200 OK", "application/json", &texto)
        }
        // corpo: id \t novo nome (vazio volta ao original)
        ("POST", "nome") => {
            let mut e = estado.lock().unwrap();
            if e.dispositivos.iter().any(|d| d.id == a) {
                let nome: String = b.chars().filter(|c| !c.is_control()).take(60).collect();
                if nome.trim().is_empty() {
                    e.apelidos.remove(a);
                } else {
                    e.apelidos.insert(a.to_string(), nome.trim().to_string());
                }
                salvar("apelidos.tsv", &e.apelidos);
            }
            responder(&s, "200 OK", "text/plain", "ok")
        }
        // corpo: ação \t id (opcional)
        ("POST", "acao") => {
            let precisa_id = matches!(a, "reativar" | "reiniciar" | "reinstalar");
            let permitido = !precisa_id
                || estado.lock().unwrap().dispositivos.iter().any(|d| {
                    // Reinstalar só em quem está com erro.
                    d.id == b && (a != "reinstalar" || d.com_erro())
                });
            let r = if permitido { sistema::executar(a, b) } else { Err("dispositivo não encontrado".into()) };
            match r {
                Ok(()) => responder(&s, "200 OK", "text/plain", "Comando executado. Confira a situação na lista."),
                Err(m) => responder(&s, "200 OK", "text/plain", &format!("Não funcionou: {m}")),
            }
        }
        // corpo: 1 liga, 0 desliga
        ("POST", "aviso") => {
            let _ = if a == "0" {
                fs::write(arquivo("sem-som.txt"), "")
            } else {
                fs::remove_file(arquivo("sem-som.txt"))
            };
            responder(&s, "200 OK", "text/plain", "ok")
        }
        ("POST", "versao") => {
            let texto = match atualizar::consultar() {
                Ok(v) if v.numero > atualizar::atual() => format!("NOVA {}", v.numero),
                Ok(_) => "Você já está na versão mais nova.".into(),
                Err(m) => m,
            };
            responder(&s, "200 OK", "text/plain", &texto)
        }
        ("POST", "instalar") => match atualizar::instalar() {
            Ok(()) => {
                responder(&s, "200 OK", "text/plain", "Atualizado. A versão nova abre em outra aba; pode fechar esta.");
                std::process::exit(0);
            }
            Err(m) => responder(&s, "200 OK", "text/plain", &m),
        },
        ("POST", "sair") => {
            responder(&s, "200 OK", "text/plain", "ok");
            std::process::exit(0);
        }
        _ => responder(&s, "404 Not Found", "text/plain", "?"),
    }
    Some(())
}

fn segredo() -> String {
    let n = || RandomState::new().build_hasher().finish();
    format!("{:016x}{:016x}", n(), n())
}

fn main() {
    atualizar::limpar();
    let Ok(servidor) = TcpListener::bind("127.0.0.1:0") else { return };
    let Ok(endereco) = servidor.local_addr() else { return };
    let host = endereco.to_string();
    let base = format!("/{}/", segredo());

    let estado: Compartilhado = Arc::new(Mutex::new(Estado {
        apelidos: carregar("apelidos.tsv"),
        portas: carregar("portas.tsv"),
        ..Estado::default()
    }));
    let copia = estado.clone();
    thread::spawn(move || monitorar(copia));

    let url = format!("http://{host}{base}");
    let servico = thread::spawn(move || {
        for conexao in servidor.incoming().flatten() {
            let (estado, base, host) = (estado.clone(), base.clone(), host.clone());
            thread::spawn(move || atender(conexao, estado, &base, &host));
        }
    });
    mostrar(&url);
    let _ = servico.join();
}

#[cfg(windows)]
fn mostrar(url: &str) {
    // Se a janela não puder ser criada, usa o navegador.
    if janela::abrir(url).is_err() {
        sistema::abrir_navegador(url);
    }
}

#[cfg(not(windows))]
fn mostrar(url: &str) {
    sistema::abrir_navegador(url);
}
