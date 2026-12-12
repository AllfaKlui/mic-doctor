//! Leitura e interpretação da lista de dispositivos. Não toca no sistema.

#[derive(Debug, Clone, PartialEq)]
pub struct Dispositivo {
    pub classe: String,
    pub nome: String,
    pub id: String,
    pub presente: bool,
    pub codigo: u32,
}

impl Dispositivo {
    /// Endpoint de gravação (o que o Discord e o OBS enxergam).
    pub fn eh_entrada(&self) -> bool {
        self.id.to_uppercase().starts_with("SWD\\MMDEVAPI\\{0.0.1.")
    }

    /// Endpoint de saída (fones/caixas): ignorado.
    pub fn eh_saida(&self) -> bool {
        self.id.to_uppercase().starts_with("SWD\\MMDEVAPI\\{0.0.0.")
    }

    pub fn desativado(&self) -> bool {
        self.presente && self.codigo == 22
    }

    pub fn com_erro(&self) -> bool {
        self.presente && self.codigo != 0 && self.codigo != 22
    }

    pub fn situacao(&self) -> String {
        if !self.presente {
            return "DESCONECTADO (o Windows lembra dele, mas não está vendo agora)".into();
        }
        match self.codigo {
            0 => "OK".into(),
            10 => "ERRO 10: o dispositivo não conseguiu iniciar".into(),
            22 => "DESATIVADO no Gerenciador de Dispositivos".into(),
            28 => "ERRO 28: driver não instalado".into(),
            43 => "ERRO 43: falha USB (teste outro cabo e outra porta)".into(),
            n => format!("ERRO {n} no Gerenciador de Dispositivos"),
        }
    }
}

/// Cada linha: classe \t presente \t codigo \t id \t nome
pub fn interpretar(saida: &str) -> Vec<Dispositivo> {
    saida
        .lines()
        .filter_map(|linha| {
            let mut p = linha.trim_end().splitn(5, '\t');
            let classe = p.next()?.trim_start_matches('\u{feff}').to_string();
            let presente = p.next()?.eq_ignore_ascii_case("true");
            let codigo = p.next()?.parse().unwrap_or(0);
            let id = p.next()?.to_string();
            let nome = p.next()?.to_string();
            Some(Dispositivo { classe, nome, id, presente, codigo })
        })
        .filter(|d| !d.eh_saida())
        // Da classe USB só interessa o que está com problema.
        .filter(|d| d.classe != "USB" || d.com_erro())
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;

    const AMOSTRA: &str = "\u{feff}AudioEndpoint\tFalse\t45\tSWD\\MMDEVAPI\\{0.0.1.00000000}.{a}\tMicrofone (USB Audio)\r\n\
AudioEndpoint\tTrue\t0\tSWD\\MMDEVAPI\\{0.0.0.00000000}.{b}\tAlto-falantes\r\n\
MEDIA\tTrue\t22\tUSB\\VID_0000&PID_1111\\x\tUSB Audio\r\n\
USB\tTrue\t43\tUSB\\VID_0000&PID_0002\\y\tDispositivo USB desconhecido\r\n\
USB\tTrue\t0\tUSB\\ROOT_HUB30\\z\tHub\r\n\
lixo sem tabulacao\r\n";

    #[test]
    fn filtra_saidas_hubs_e_lixo() {
        assert_eq!(interpretar(AMOSTRA).len(), 3);
    }

    #[test]
    fn classifica_situacoes() {
        let d = interpretar(AMOSTRA);
        assert!(d[0].eh_entrada() && !d[0].presente && !d[0].com_erro());
        assert!(d[1].desativado() && !d[1].com_erro());
        assert!(d[2].com_erro() && d[2].situacao().contains("43"));
    }
}
