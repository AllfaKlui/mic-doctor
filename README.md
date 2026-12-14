# Mic Doctor 2.0.0

Diagnóstico de microfone e controles USB no Windows. Feito em Rust; a janela usa `tao` e `wry` (WebView2).

## Usar
Abra o `mic-doctor.exe` e clique em **Sim** na pergunta do Windows. O programa abre em janela própria.
Minimizar esconde o programa perto do relógio (clique no ícone para voltar);
fechar a janela encerra.

## O que faz
- Lista microfones, áudio, controles e USB com erro; permite renomear (só dentro do app).
- Nomeia um "USB não identificado" pelo que estava antes na mesma porta.
- Registra quedas com a causa provável em `mic-doctor.log`.
- Correções: procurar aparelhos, reativar, reiniciar, reinstalar, áudio e economia de energia do USB.
- Passo a passo dos problemas mais comuns.

## Iniciar com o Windows
Aba **Correções**. Cria uma tarefa agendada que abre o app escondido, como administrador.

## Sons e histórico\nCada aparelho pode ter um som ao desconectar (aba **Dispositivos**). Na aba **Sons** dá para ajustar o volume e adicionar o seu.\nHistórico, nomes, sons e log ficam em **Documentos\\Mic Doctor** (os arquivos antigos são movidos para lá).\n\n## Atualizar
Botão **Verificar atualização**. Precisa do repositório público: cada envio para `main` gera uma Release.

## Limites
Não altera o nome no Windows, não atualiza firmware e não sabe se o cabo foi puxado.

## Gerar o .exe
Envie os arquivos ao GitHub e baixe **mic-doctor-windows** em Actions > Artifacts.
