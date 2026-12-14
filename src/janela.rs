//! Janela e ícone perto do relógio (só Windows).

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{Icon, Window, WindowBuilder};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use wry::{WebContext, WebViewBuilder};

/// Imagem 64x64 em RGBA, gerada a partir de icone.svg.
const ICONE: &[u8] = include_bytes!("icone.rgba");
/// A mesma imagem em vermelho, para quando o microfone cai.
const ICONE_ALERTA: &[u8] = include_bytes!("icone_alerta.rgba");

enum Aviso {
    Mostrar,
    Sair,
}

fn criar_bandeja() -> Option<(TrayIcon, MenuItem, MenuItem)> {
    let menu = Menu::new();
    let abrir = MenuItem::new("Abrir", true, None);
    let sair = MenuItem::new("Sair", true, None);
    menu.append(&abrir).ok()?;
    menu.append(&sair).ok()?;
    let bandeja = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip("Mic Doctor")
        .with_icon(tray_icon::Icon::from_rgba(ICONE.to_vec(), 64, 64).ok()?)
        .build()
        .ok()?;
    Some((bandeja, abrir, sair))
}

fn mostrar(window: &Window) {
    window.set_visible(true);
    window.set_minimized(false);
    window.set_focus();
}

/// Abre a janela e só volta se não conseguir criá-la.
/// Minimizar esconde perto do relógio; fechar encerra o programa.
pub fn abrir(url: &str, oculto: bool) -> Result<(), String> {
    let event_loop = EventLoopBuilder::<Aviso>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("Mic Doctor")
        .with_visible(!oculto)
        .with_inner_size(LogicalSize::new(900.0, 700.0))
        .with_window_icon(Icon::from_rgba(ICONE.to_vec(), 64, 64).ok())
        .build(&event_loop)
        .map_err(|e| e.to_string())?;
    // Sem isso o WebView2 cria uma pasta ao lado do .exe.
    let dados = std::env::var_os("LOCALAPPDATA").map(|p| std::path::PathBuf::from(p).join("mic-doctor"));
    let mut contexto = WebContext::new(dados);
    let webview = WebViewBuilder::new_with_web_context(&mut contexto)
        .with_url(url)
        .build(&window)
        .map_err(|e| e.to_string())?;

    let bandeja = criar_bandeja();
    // Sem o ícone não dá para voltar, então mostra a janela.
    if oculto && bandeja.is_none() {
        window.set_visible(true);
    }
    let ids = bandeja.as_ref().map(|(_, a, s)| (a.id().clone(), s.id().clone()));

    let proxy = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(Arc::new(move |e: MenuEvent| {
        if let Some((abrir, sair)) = &ids {
            if e.id == *abrir {
                let _ = proxy.send_event(Aviso::Mostrar);
            } else if e.id == *sair {
                let _ = proxy.send_event(Aviso::Sair);
            }
        }
    })));
    let proxy = event_loop.create_proxy();
    TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
            let _ = proxy.send_event(Aviso::Mostrar);
        }
    }));
    // Abrir o programa de novo mostra esta janela.
    let proxy = event_loop.create_proxy();
    crate::unica::ao_chamar(move || {
        let _ = proxy.send_event(Aviso::Mostrar);
    });

    let mut vermelho = false;
    event_loop.run(move |event, _, control_flow| {
        let _ = &webview;
        // Acorda a cada segundo para atualizar a cor do ícone.
        *control_flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_secs(1));
        let caiu = crate::MIC_CAIU.load(Ordering::Relaxed);
        if let Some((icone, _, _)) = bandeja.as_ref().filter(|_| caiu != vermelho) {
            vermelho = caiu;
            let (imagem, texto) = if caiu {
                (ICONE_ALERTA, "Mic Doctor: MICROFONE DESCONECTADO")
            } else {
                (ICONE, "Mic Doctor")
            };
            let _ = icone.set_icon(tray_icon::Icon::from_rgba(imagem.to_vec(), 64, 64).ok());
            let _ = icone.set_tooltip(Some(texto));
        }
        match event {
            Event::UserEvent(Aviso::Mostrar) => mostrar(&window),
            Event::UserEvent(Aviso::Sair) => *control_flow = ControlFlow::Exit,
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *control_flow = ControlFlow::Exit,
            // Sem o ícone na bandeja não esconde, para a janela não se perder.
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } if bandeja.is_some() && window.is_minimized() => {
                window.set_visible(false)
            }
            _ => {}
        }
    })
}
