//! Interpretação dos dispositivos e das quedas. Não toca no sistema.

use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
pub struct Dispositivo {
    pub classe: String,
    pub presente: bool,
    pub codigo: u32,
    pub id: String,
    /// Caminho físico da porta USB (vazio se não for USB).
    pub local: String,
    pub nome: String,
}

/// Cada linha: classe \t presente \t codigo \t id \t local \t nome
pub fn interpretar(saida: &str) -> Vec<Dispositivo> {
    saida
        .lines()
        .filter_map(|linha| {
            let mut p = linha.trim_end_matches(['\r', '\n']).splitn(6, '\t');
            Some(Dispositivo {
                classe: p.next()?.trim_start_matches('\u{feff}').to_string(),
                presente: p.next()?.eq_ignore_ascii_case("true"),
                codigo: p.next()?.parse().unwrap_or(0),
                id: p.next()?.to_string(),
                local: p.next()?.to_string(),
                nome: p.next()?.to_string(),
            })
        })
        .collect()
}

fn entre<'a>(id: &'a str, chave: &str) -> Option<&'a str> {
    let i = id.find(chave)? + chave.len();
    id.get(i..i + 4)
}

impl Dispositivo {
    fn id_maiusculo(&self) -> String {
        self.id.to_uppercase()
    }

    pub fn eh_entrada(&self) -> bool {
        self.id_maiusculo().starts_with("SWD\\MMDEVAPI\\{0.0.1.")
    }

    fn eh_saida(&self) -> bool {
        self.id_maiusculo().starts_with("SWD\\MMDEVAPI\\{0.0.0.")
    }

    /// Aparelho USB inteiro (não uma das "partes" dele).
    pub fn eh_aparelho_usb(&self) -> bool {
        let id = self.id_maiusculo();
        // &MI_ e &IG_ são partes (IG é a parte XInput de um controle).
        id.starts_with("USB\\VID_") && !id.contains("&MI_") && !id.contains("&IG_")
    }

    pub fn nao_identificado(&self) -> bool {
        self.id_maiusculo().starts_with("USB\\VID_0000&")
    }

    pub fn controle(&self) -> Option<&'static str> {
        let id = self.id_maiusculo();
        let vid = entre(&id, "VID_")?;
        let pid = entre(&id, "PID_").unwrap_or("");
        match (vid, pid) {
            ("2DC8", _) => Some("Controle 8BitDo"),
            ("045E", "028E" | "02EA" | "02FD" | "0B12") => {
                Some("Controle no modo Xbox (muitos 8BitDo aparecem assim)")
            }
            ("057E", "2009") => Some("Controle no modo Switch"),
            ("054C", "05C4" | "09CC" | "0CE6") => Some("Controle PlayStation"),
            _ => None,
        }
    }

    pub fn desativado(&self) -> bool {
        self.presente && self.codigo == 22
    }

    pub fn com_erro(&self) -> bool {
        self.presente && self.codigo != 0 && self.codigo != 22
    }

    pub fn ok(&self) -> bool {
        self.presente && self.codigo == 0
    }

    pub fn situacao(&self) -> String {
        if !self.presente {
            return "Desconectado".into();
        }
        match self.codigo {
            0 => "OK".into(),
            10 => "Erro 10: não conseguiu iniciar".into(),
            22 => "Desativado no Windows".into(),
            28 => "Erro 28: sem driver".into(),
            43 => "Erro 43: falha na comunicação USB".into(),
            n => format!("Erro {n} no Gerenciador de Dispositivos"),
        }
    }

    /// O que vale a pena mostrar na tela.
    pub fn relevante(&self) -> bool {
        if self.eh_saida() {
            return false;
        }
        self.eh_entrada()
            || self.com_erro()
            || self.desativado()
            || (self.controle().is_some() && self.eh_aparelho_usb())
            || (self.presente && self.classe == "MEDIA")
            || (self.classe == "WPD" && self.eh_aparelho_usb())
    }

    /// O que o monitor acompanha.
    fn acompanhado(&self) -> bool {
        !self.eh_saida() && (self.eh_entrada() || self.eh_aparelho_usb() || self.classe == "MEDIA")
    }
}

/// Nome para a tela: apelido do usuário, controle conhecido, porta conhecida ou nome do Windows.
pub fn nome_amigavel(
    d: &Dispositivo,
    todos: &[Dispositivo],
    apelidos: &HashMap<String, String>,
    portas: &HashMap<String, String>,
) -> String {
    if let Some(a) = apelidos.get(&d.id) {
        return a.clone();
    }
    if d.nao_identificado() {
        return match portas.get(&d.local) {
            Some(n) if !d.local.is_empty() => format!("Falha na porta onde estava: {n}"),
            _ => "USB não identificado (o Windows não conseguiu ler o aparelho)".into(),
        };
    }
    if let Some(c) = d.controle() {
        return c.into();
    }
    // "Dispositivo de Composição USB" ganha o nome da parte de áudio dele.
    if d.eh_aparelho_usb() && d.classe == "USB" {
        if let Some((_, modelo)) = d.id.split_once('\\') {
            let chave = modelo.split('\\').next().unwrap_or("").to_uppercase();
            let parte = todos.iter().find(|o| {
                (o.classe == "MEDIA" || o.classe == "WPD") && o.id.to_uppercase().contains(&format!("{chave}&MI_"))
            });
            if let Some(p) = parte {
                return p.nome.clone();
            }
        }
    }
    d.nome.clone()
}

/// Identifica o modelo (VID e PID), para a escolha de som valer em qualquer porta.
pub fn chave_som(id: &str) -> String {
    let m = id.to_uppercase();
    match (entre(&m, "VID_"), entre(&m, "PID_")) {
        (Some(v), Some(p)) => format!("{v}:{p}"),
        _ => m,
    }
}

/// Um único som por leitura: um mic que cai gera vários eventos. O microfone tem prioridade.
pub fn som_da_queda(ids: &[&str], escolhas: &HashMap<String, String>) -> Option<String> {
    let mic = |id: &str| id.to_uppercase().starts_with("SWD\\MMDEVAPI\\{0.0.1.");
    let mut ordem: Vec<&str> = ids.to_vec();
    ordem.sort_by_key(|id| !mic(id));
    ordem.iter().find_map(|id| {
        let padrao = if mic(id) { "Bipe" } else { "nenhum" };
        let som = escolhas.get(&chave_som(id)).map_or(padrao, |s| s.as_str());
        (som != "nenhum").then(|| som.to_string())
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Evento {
    pub id: String,
    pub caiu: bool,
    /// Nome que o Windows dá, usado para juntar as partes de um aparelho.
    pub original: String,
    pub acao: String,
    pub texto: String,
    pub explicacao: String,
}

/// Compara duas leituras e explica o que provavelmente aconteceu.
pub fn comparar(
    antes: &[Dispositivo],
    agora: &[Dispositivo],
    nome: &dyn Fn(&Dispositivo) -> String,
) -> Vec<Evento> {
    let velho: HashMap<&str, &Dispositivo> = antes.iter().map(|d| (d.id.as_str(), d)).collect();
    let novo: HashMap<&str, &Dispositivo> = agora.iter().map(|d| (d.id.as_str(), d)).collect();

    let caidos: Vec<&Dispositivo> = antes
        .iter()
        .filter(|v| v.acompanhado() && v.presente)
        .filter(|v| !novo.get(v.id.as_str()).is_some_and(|d| d.presente))
        .collect();
    // Portas físicas diferentes que caíram na mesma leitura.
    let portas_caidas: HashSet<&str> = caidos
        .iter()
        .filter(|d| d.eh_aparelho_usb() && !d.local.is_empty())
        .map(|d| d.local.as_str())
        .collect();

    let mut eventos = Vec::new();
    let mut criar = |d: &Dispositivo, caiu: bool, texto: String, explicacao: &str| {
        eventos.push(Evento {
            id: d.id.clone(),
            caiu,
            original: d.nome.clone(),
            texto: format!("{}: {texto}", nome(d)),
            acao: texto,
            explicacao: explicacao.to_string(),
        });
    };

    for d in &caidos {
        let virou_desconhecido = !d.local.is_empty()
            && agora.iter().any(|o| o.presente && o.local == d.local && o.nao_identificado());
        let porque = if virou_desconhecido {
            "Desconexão estranha: a porta ainda sente algo, mas não consegue ler. Suspeite de mau contato, cabo, porta ou do próprio aparelho."
        } else if portas_caidas.len() >= 2 {
            "Vários aparelhos caíram juntos: suspeite da porta, do hub ou do controlador USB do PC."
        } else {
            "Caiu sozinho: cabo retirado, aparelho desligado ou mau contato. O Windows não informa qual."
        };
        criar(d, true, "desconectou".into(), porque);
    }

    for d in agora.iter().filter(|d| d.acompanhado() && d.presente) {
        match velho.get(d.id.as_str()) {
            Some(v) if v.presente && v.codigo == d.codigo => {}
            _ if d.codigo != 0 => criar(d, false, d.situacao(), "O Windows marcou um problema neste dispositivo."),
            _ => criar(d, false, "conectado".into(), ""),
        }
    }
    eventos
}

/// Os eventos são partes do mesmo aparelho?
fn mesmo_aparelho(x: &Evento, y: &Evento) -> bool {
    if x.caiu != y.caiu || x.acao != y.acao {
        return false;
    }
    // "Microfone (USB MIC)" é a entrada de áudio do "USB MIC".
    let entrada_de = |e: &Evento, o: &Evento| {
        e.id.to_uppercase().starts_with("SWD\\MMDEVAPI\\") && e.original.ends_with(&format!("({})", o.original))
    };
    // Mesmo modelo, sendo pelo menos um deles uma parte (dois controles iguais não se juntam).
    let parte = |id: &str| id.contains("&MI_") || id.contains("&IG_");
    let modelo = chave_som(&x.id);
    entrada_de(x, y) || entrada_de(y, x) || (modelo == chave_som(&y.id) && (parte(&x.id) || parte(&y.id)))
}

/// Deixa uma linha por aparelho, de preferência a da entrada de áudio.
pub fn juntar(mut eventos: Vec<Evento>) -> Vec<Evento> {
    eventos.sort_by_key(|e| !e.id.to_uppercase().starts_with("SWD\\MMDEVAPI\\"));
    let mut grupos: Vec<Vec<Evento>> = Vec::new();
    for e in eventos {
        let (mut ligados, soltos): (Vec<_>, Vec<_>) =
            grupos.into_iter().partition(|g| g.iter().any(|o| mesmo_aparelho(o, &e)));
        grupos = soltos;
        let mut novo: Vec<Evento> = ligados.drain(..).flatten().collect();
        novo.push(e);
        grupos.push(novo);
    }
    grupos.into_iter().filter_map(|g| g.into_iter().next()).collect()
}

/// Ícone vermelho: um microfone que caiu não voltou, ou não há nenhum ativo.
pub fn alerta_mic(agora: &[Dispositivo], caidos: &HashSet<String>) -> bool {
    !caidos.is_empty() || !agora.iter().any(|d| d.eh_entrada() && d.ok())
}

#[cfg(test)]
mod testes {
    use super::*;

    fn d(classe: &str, presente: bool, codigo: u32, id: &str, local: &str) -> Dispositivo {
        Dispositivo {
            classe: classe.into(),
            presente,
            codigo,
            id: id.into(),
            local: local.into(),
            nome: "x".into(),
        }
    }

    fn nome(d: &Dispositivo) -> String {
        d.nome.clone()
    }

    #[test]
    fn le_linhas_e_ignora_lixo() {
        let l = interpretar("\u{feff}MEDIA\tTrue\t0\tUSB\\VID_1100&PID_30A2&MI_00\\1\t\tUSB MIC\r\nlixo\r\n");
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].nome, "USB MIC");
        assert!(!l[0].eh_aparelho_usb());
    }

    #[test]
    fn reconhece_controles() {
        assert_eq!(d("USB", true, 0, "USB\\VID_2DC8&PID_3106\\1", "a").controle(), Some("Controle 8BitDo"));
        assert!(d("USB", true, 0, "USB\\VID_045E&PID_028E\\1", "a").controle().is_some());
        assert!(d("USB", true, 0, "USB\\VID_045E&PID_0040\\1", "a").controle().is_none());
    }

    #[test]
    fn um_controle_aparece_uma_vez() {
        let ids = [
            "USB\\VID_2DC8&PID_310A\\DFF46775C5",
            "USB\\VID_2DC8&PID_310A&IG_01\\8&7AAF878&0&01",
            "USB\\VID_2DC8&PID_310A&MI_00\\7&120C832E&0&0000",
        ];
        assert_eq!(ids.iter().filter(|i| d("USB", true, 0, i, "p").relevante()).count(), 1);
    }

    #[test]
    fn escolhe_um_som_por_queda() {
        let mic = "SWD\\MMDEVAPI\\{0.0.1.00000000}.{a}";
        let pad = "USB\\VID_2DC8&PID_310A\\1";
        let mut e = HashMap::new();
        assert_eq!(som_da_queda(&[pad], &e), None);
        assert_eq!(som_da_queda(&[pad, mic], &e).unwrap(), "Bipe");
        e.insert(chave_som("USB\\VID_2DC8&PID_310A\\outra_porta"), "Gota".to_string());
        assert_eq!(som_da_queda(&[pad], &e).unwrap(), "Gota");
    }

    #[test]
    fn mic_que_cai_vira_uma_linha() {
        let mut mic = d("AudioEndpoint", true, 0, "SWD\\MMDEVAPI\\{0.0.1.00000000}.{a}", "");
        mic.nome = "Microfone (USB MIC)".into();
        let mut media = d("MEDIA", true, 0, "USB\\VID_1100&PID_30A2&MI_00\\7", "");
        media.nome = "USB MIC".into();
        let mut pai = d("USB", true, 0, "USB\\VID_1100&PID_30A2\\1", "p1");
        pai.nome = "Dispositivo de Composição USB".into();
        let e = juntar(comparar(&[pai, media, mic], &[], &nome));
        assert_eq!(e.len(), 1);
        assert!(e[0].texto.starts_with("Microfone (USB MIC)"));
    }

    #[test]
    fn dois_controles_iguais_continuam_separados() {
        let a = [
            d("USB", true, 0, "USB\\VID_2DC8&PID_1\\1", "p1"),
            d("USB", true, 0, "USB\\VID_2DC8&PID_1\\2", "p2"),
        ];
        assert_eq!(juntar(comparar(&a, &[], &nome)).len(), 2);
    }

    #[test]
    fn icone_vermelho_enquanto_o_mic_nao_volta() {
        let a = d("AudioEndpoint", true, 0, "SWD\\MMDEVAPI\\{0.0.1.00000000}.{a}", "");
        let outro = d("AudioEndpoint", true, 0, "SWD\\MMDEVAPI\\{0.0.1.00000000}.{b}", "");
        assert!(alerta_mic(&[], &HashSet::new()));
        assert!(!alerta_mic(&[a.clone()], &HashSet::new()));
        assert!(alerta_mic(&[outro], &HashSet::from([a.id.clone()])));
    }

    #[test]
    fn queda_simples() {
        let a = [d("USB", true, 0, "USB\\VID_1&PID_1\\1", "p1")];
        let e = comparar(&a, &[], &nome);
        assert!(e.len() == 1 && e[0].caiu && e[0].explicacao.starts_with("Caiu sozinho"));
    }

    #[test]
    fn varios_juntos() {
        let a = [
            d("USB", true, 0, "USB\\VID_1111&PID_1\\1", "p1"),
            d("USB", true, 0, "USB\\VID_2222&PID_1\\1", "p2"),
        ];
        assert!(comparar(&a, &[], &nome)[0].explicacao.starts_with("Vários"));
    }

    #[test]
    fn desconexao_estranha_e_nome_pela_porta() {
        let a = [d("USB", true, 0, "USB\\VID_2DC8&PID_1\\1", "p1")];
        let b = [d("USB", true, 43, "USB\\VID_0000&PID_0002\\9", "p1")];
        assert!(comparar(&a, &b, &nome)[0].explicacao.starts_with("Desconexão estranha"));
        let portas = HashMap::from([("p1".to_string(), "Controle 8BitDo".to_string())]);
        assert_eq!(
            nome_amigavel(&b[0], &b, &HashMap::new(), &portas),
            "Falha na porta onde estava: Controle 8BitDo"
        );
    }

    #[test]
    fn leitura_igual_nao_gera_evento() {
        let a = [d("USB", true, 0, "USB\\VID_1&PID_1\\1", "p1")];
        assert!(comparar(&a, &a, &nome).is_empty());
    }
}
