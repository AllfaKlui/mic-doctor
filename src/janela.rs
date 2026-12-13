//! Janela própria do programa (só Windows).

use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::WindowBuilder;
use wry::{WebContext, WebViewBuilder};

/// Abre a janela e só volta se não conseguir criá-la. Fechar a janela encerra o programa.
pub fn abrir(url: &str) -> Result<(), String> {
    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("Mic Doctor")
        .with_inner_size(LogicalSize::new(900.0, 700.0))
        .build(&event_loop)
        .map_err(|e| e.to_string())?;
    // Sem isso o WebView2 cria uma pasta ao lado do .exe.
    let dados = std::env::var_os("LOCALAPPDATA").map(|p| std::path::PathBuf::from(p).join("mic-doctor"));
    let mut contexto = WebContext::new(dados);
    let webview = WebViewBuilder::new_with_web_context(&mut contexto)
        .with_url(url)
        .build(&window)
        .map_err(|e| e.to_string())?;

    event_loop.run(move |event, _, control_flow| {
        let _ = &webview;
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent { event: WindowEvent::CloseRequested, .. } = event {
            *control_flow = ControlFlow::Exit;
        }
    })
}
