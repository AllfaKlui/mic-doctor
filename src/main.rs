#![windows_subsystem = "windows"]

#[cfg(windows)]
mod admin;
mod analise;
mod atualizar;
#[cfg(windows)]
mod instalar;
#[cfg(windows)]
mod janela;
mod pasta;
mod sistema;
mod som;
mod unica;

use analise::{alerta_mic, chave_som, comparar, juntar, som_da_queda, interpretar, nome_amigavel, Dispositivo};
use std::collections::hash_map::RandomState;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::fs::{self, OpenOptions};
use std::hash::{BuildHasher, Hasher};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::thread;

/// Lido pela janela para pintar o ícone perto do relógio.
static MIC_CAIU: AtomicBool = AtomicBool::new(false);

const TELA: &str = include_str!("tela.html");

#[derive(Default)]
struct Estado {
    dispositivos: Vec<Dispositivo>,
    apelidos: HashMap<String, String>,
    portas: HashMap<String, String>,
    /// (hora, texto, explicação), o mais recente primeiro.
    eventos: VecDeque<(String, String, String)>,
    quedas: HashMap<String, Vec<Instant>>,
    /// modelo do aparelho -> som escolhido
    sons: HashMap<String, String>,
    ocultos: HashMap<String, String>,
    inicia: bool,
    /// Microfones que caíram e ainda não voltaram.
    caidos: HashSet<String>,
    volume: u32,
    bloqueado: bool,
    erro: String,
}

type Compartilhado = Arc<Mutex<Estado>>;

fn arquivo(nome: &str) -> PathBuf {
    pasta::dados().join(nome)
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

fn salvar_historico(eventos: &VecDeque<(String, String, String)>) {
    let texto: String = eventos.iter().map(|(h, t, x)| format!("{h}\t{t}\t{x}\n")).collect();
    let _ = fs::write(arquivo("historico.tsv"), texto);
}

fn carregar_historico() -> VecDeque<(String, String, String)> {
    fs::read_to_string(arquivo("historico.tsv"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let mut p = l.splitn(3, '\t');
            Some((p.next()?.into(), p.next()?.into(), p.next()?.into()))
        })
        .take(500)
        .collect()
}

fn som_ligado() -> bool {
    !arquivo("sem-som.txt").exists()
}

fn monitorar(estado: Compartilhado) {
    let mut primeira = true;
    sistema::acompanhar(|leitura| match leitura {
        Ok((saida, hora, bloqueado)) => {
            estado.lock().unwrap().bloqueado = bloqueado;
            atualizar(&estado, interpretar(saida), hora, &mut primeira)
        }
        Err(e) => estado.lock().unwrap().erro = e,
    });
}

fn atualizar(estado: &Compartilhado, agora: Vec<Dispositivo>, hora: &str, primeira: &mut bool) {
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
    let hora = hora.to_string();

    let mut e = estado.lock().unwrap();
    let caidos: Vec<&str> = novos.iter().filter(|ev| ev.caiu).map(|ev| ev.id.as_str()).collect();
    if let Some(nome) = som_da_queda(&caidos, &e.sons).filter(|_| som_ligado()) {
        let volume = e.volume;
        thread::spawn(move || som::tocar(&nome, &arquivo("sons"), volume));
    }
    let houve = !novos.is_empty();
    for ev in novos.iter().filter(|ev| ev.caiu && ev.id.to_uppercase().starts_with("SWD\\MMDEVAPI\\{0.0.1.")) {
        e.caidos.insert(ev.id.clone());
    }
    for ev in juntar(novos) {
        let mut explicacao = ev.explicacao;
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
        e.eventos.truncate(500);
    }
    if houve {
        salvar_historico(&e.eventos);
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
    let Estado { caidos, ocultos, .. } = &mut *e;
    caidos.retain(|id| !ocultos.contains_key(id) && !agora.iter().any(|d| &d.id == id && d.ok()));
    MIC_CAIU.store(alerta_mic(&agora, &e.caidos), Ordering::Relaxed);
    e.dispositivos = agora;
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
        // "extra": outros aparelhos USB, que a tela só mostra se o usuário pedir.
        .filter(|d| d.relevante() || (d.presente && d.eh_aparelho_usb()))
        .filter(|d| d.presente || repetidos.insert(nome_amigavel(d, &e.dispositivos, &e.apelidos, &e.portas)))
        .map(|d| {
            let tipo = if d.eh_entrada() {
                "Microfone"
            } else if d.controle().is_some() {
                "Controle"
            } else if d.classe == "WPD" {
                "Celular ou mídia"
            } else if d.classe == "MEDIA" {
                "Áudio"
            } else {
                "USB"
            };
            let nivel = if d.com_erro() || d.desativado() { "erro" } else if d.presente { "ok" } else { "fora" };
            format!(
                "{{\"id\":{},\"nome\":{},\"tipo\":\"{tipo}\",\"nivel\":\"{nivel}\",\"situacao\":{},\"desativado\":{},\"extra\":{},\"oculto\":{},\"som\":{}}}",
                json(&d.id),
                json(&nome_amigavel(d, &e.dispositivos, &e.apelidos, &e.portas)),
                json(&d.situacao()),
                d.desativado(),
                !d.relevante() || (e.ocultos.contains_key(&d.id) && !d.com_erro()),
                e.ocultos.contains_key(&d.id),
                json(e.sons.get(&chave_som(&d.id)).map_or(if d.eh_entrada() { "Bipe" } else { "nenhum" }, |s| s))
            )
        })
        .collect();
    let eventos: Vec<String> = e
        .eventos
        .iter()
        .map(|(h, t, x)| format!("[{},{},{}]", json(h), json(t), json(x)))
        .collect();
    format!(
        "{{\"inicia\":{},\"volume\":{},\"prontos\":[{}],\"meus\":[{}],\"som\":{},\"versao\":{},\"lido\":{},\"erro\":{},\"bloqueado\":{},\"dispositivos\":[{}],\"eventos\":[{}]}}",
        e.inicia,
        e.volume,
        som::PRONTOS.map(json).join(","),
        som::listar(&arquivo("sons")).iter().map(|n| json(n)).collect::<Vec<_>>().join(","),
        som_ligado(),
        json(env!("CARGO_PKG_VERSION")),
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
    // Só o envio de som pode ser grande (10 s de áudio dão menos de 1 MB).
    let maximo = if rota.starts_with("enviar-som/") { 2_000_000 } else { 2000 };
    if tamanho > maximo {
        responder(&s, "413 Payload Too Large", "text/plain", "Arquivo grande demais.");
        return None;
    }
    leitor.set_limit(maximo as u64);
    let mut corpo = vec![0; tamanho];
    leitor.read_exact(&mut corpo).ok()?;
    if let (true, Some(nome)) = (metodo == "POST", rota.strip_prefix("enviar-som/")) {
        let nome = nome.replace("%20", " ");
        let pasta = arquivo("sons");
        let ok = som::nome_valido(&nome)
            && som::wav_valido(&corpo)
            && fs::create_dir_all(&pasta).and_then(|_| fs::write(pasta.join(format!("{nome}.wav")), &corpo)).is_ok();
        responder(&s, "200 OK", "text/plain", if ok { "Som adicionado." } else { "Não consegui salvar esse som." });
        return Some(());
    }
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
            let r = if a == "pasta" {
                sistema::abrir_pasta(pasta::dados())
            } else if permitido {
                sistema::executar(a, b)
            } else {
                Err("dispositivo não encontrado".into())
            };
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
        // corpo: id do aparelho \t nome do som
        ("POST", "som-aparelho") => {
            let mut e = estado.lock().unwrap();
            if e.dispositivos.iter().any(|d| d.id == a) {
                e.sons.insert(chave_som(a), b.to_string());
                salvar("sons.tsv", &e.sons);
            }
            responder(&s, "200 OK", "text/plain", "ok")
        }
        // corpo: id \t 1 oculta, 0 mostra
        ("POST", "ocultar") => {
            let mut e = estado.lock().unwrap();
            if b == "1" && e.dispositivos.iter().any(|d| d.id == a) {
                e.ocultos.insert(a.to_string(), "1".into());
            } else {
                e.ocultos.remove(a);
            }
            salvar("ocultos.tsv", &e.ocultos);
            responder(&s, "200 OK", "text/plain", "ok")
        }
        ("POST", "iniciar") => {
            let texto = match sistema::iniciar_com_windows(a == "1") {
                Ok(()) if a == "1" => "O Mic Doctor vai abrir junto com o Windows.".to_string(),
                Ok(()) => "Não abre mais junto com o Windows.".to_string(),
                Err(m) => format!("Não funcionou: {m}"),
            };
            let inicia = sistema::inicia_com_windows();
            estado.lock().unwrap().inicia = inicia;
            responder(&s, "200 OK", "text/plain", &texto)
        }
        ("POST", "volume") => {
            if let Ok(v) = a.parse::<u32>() {
                estado.lock().unwrap().volume = v.min(100);
                let _ = fs::write(arquivo("volume.txt"), v.min(100).to_string());
            }
            responder(&s, "200 OK", "text/plain", "ok")
        }
        ("POST", "testar") => {
            let (nome, volume) = (a.to_string(), estado.lock().unwrap().volume);
            thread::spawn(move || som::tocar(&nome, &arquivo("sons"), volume));
            responder(&s, "200 OK", "text/plain", "Tocando...")
        }
        ("POST", "apagar-som") => {
            if som::nome_valido(a) {
                let _ = fs::remove_file(arquivo("sons").join(format!("{a}.wav")));
            }
            responder(&s, "200 OK", "text/plain", "Som apagado.")
        }
        ("POST", "limpar") => {
            let mut e = estado.lock().unwrap();
            e.eventos.clear();
            salvar_historico(&e.eventos);
            responder(&s, "200 OK", "text/plain", "Histórico apagado.")
        }
        ("POST", "versao") => {
            let texto = match atualizar::consultar() {
                Ok(v) if v.numero > atualizar::atual() => format!("NOVA {}", v.nome),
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
    // Sem administrador: se o app já está aberto, só traz a janela (sem perguntar nada);
    // senão, abre de novo pedindo a permissão.
    #[cfg(windows)]
    if !admin::sou_admin() {
        if std::env::args().any(|a| a == "--desinstalar") || !unica::e_outra_copia() {
            admin::reabrir();
        }
        return;
    }
    #[cfg(windows)]
    {
        if std::env::args().any(|a| a == "--desinstalar") {
            instalar::desinstalar();
            return;
        }
        if instalar::oferecer() {
            return;
        }
    }
    if !unica::garantir() {
        return;
    }
    atualizar::limpar();
    let Ok(servidor) = TcpListener::bind("127.0.0.1:0") else { return };
    let Ok(endereco) = servidor.local_addr() else { return };
    let host = endereco.to_string();
    let base = format!("/{}/", segredo());

    let estado: Compartilhado = Arc::new(Mutex::new(Estado {
        apelidos: carregar("apelidos.tsv"),
        portas: carregar("portas.tsv"),
        sons: carregar("sons.tsv"),
        volume: fs::read_to_string(arquivo("volume.txt")).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(70),
        eventos: carregar_historico(),
        ocultos: carregar("ocultos.tsv"),
        ..Estado::default()
    }));
    let copia = estado.clone();
    thread::spawn(move || monitorar(copia));
    let copia = estado.clone();
    thread::spawn(move || {
        let inicia = sistema::inicia_com_windows();
        copia.lock().unwrap().inicia = inicia;
    });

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
    if janela::abrir(url, std::env::args().any(|a| a == "--bandeja")).is_err() {
        sistema::abrir_navegador(url);
    }
}

#[cfg(not(windows))]
fn mostrar(url: &str) {
    sistema::abrir_navegador(url);
}
