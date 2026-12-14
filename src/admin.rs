//! Pede o administrador na hora de abrir. Assim o .exe e o atalho ficam sem o escudo.

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;

#[link(name = "shell32")]
extern "system" {
    fn IsUserAnAdmin() -> i32;
    fn ShellExecuteW(janela: *mut c_void, verbo: *const u16, arquivo: *const u16, argumentos: *const u16, pasta: *const u16, mostrar: i32) -> isize;
}

pub fn sou_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

pub fn largo(texto: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    texto.as_ref().encode_wide().chain([0]).collect()
}

/// Abre outra vez como administrador (aparece a tela de "Sim ou Não").
/// Se a pessoa disser "Não", o programa simplesmente não abre.
pub fn reabrir() {
    let Ok(exe) = std::env::current_exe() else { return };
    // Os únicos argumentos que o app usa são opções simples, como --bandeja.
    let argumentos = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    let (verbo, arquivo, argumentos) = (largo("runas"), largo(exe), largo(argumentos));
    const MOSTRAR: i32 = 1; // SW_SHOWNORMAL
    unsafe {
        ShellExecuteW(std::ptr::null_mut(), verbo.as_ptr(), arquivo.as_ptr(), argumentos.as_ptr(), std::ptr::null(), MOSTRAR);
    }
}
