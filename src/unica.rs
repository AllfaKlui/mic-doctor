//! Uma cópia só do programa: abrir de novo traz a janela que já existe.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::OnceLock;
use std::time::Duration;
use std::{thread, time};

const ENDERECO: &str = "127.0.0.1:47653";
const SENHA: &[u8] = b"mic-doctor\n";

type Chamada = Box<dyn Fn() + Send + Sync>;
static CHAMADA: OnceLock<Chamada> = OnceLock::new();

pub fn ao_chamar(f: impl Fn() + Send + Sync + 'static) {
    let _ = CHAMADA.set(Box::new(f));
}

/// Também chama a cópia aberta para a frente.
pub fn e_outra_copia() -> bool {
    let Ok(mut s) = TcpStream::connect(ENDERECO) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_secs(1)));
    let mut r = [0; SENHA.len()];
    s.read_exact(&mut r).is_ok() && r == SENHA
}

/// `false` quando já há outra cópia aberta (ela é chamada para a frente).
pub fn garantir() -> bool {
    // Espera um pouco: depois de atualizar, a versão antiga ainda está fechando.
    for _ in 0..15 {
        if let Ok(porta) = TcpListener::bind(ENDERECO) {
            thread::spawn(move || {
                for mut s in porta.incoming().flatten() {
                    if s.write_all(SENHA).is_ok() {
                        if let Some(f) = CHAMADA.get() {
                            f();
                        }
                    }
                }
            });
            return true;
        }
        thread::sleep(time::Duration::from_millis(200));
    }
    // Se quem usa a porta é outro programa, segue normalmente.
    !e_outra_copia()
}
