# mic-doctor 0.3

Diagnóstico de microfone e controles USB no Windows. Feito em Rust; a janela usa `tao` e `wry` (WebView2).

## Usar
Abra o `mic-doctor.exe` e clique em **Sim** na pergunta do Windows. O programa abre em janela própria.
Fechar a janela encerra o programa.

## O que faz
- Lista microfones, áudio, controles e USB com erro; permite renomear (só dentro do app).
- Nomeia um "USB não identificado" pelo que estava antes na mesma porta.
- Registra quedas com a causa provável em `mic-doctor.log`.
- Correções: procurar aparelhos, reativar, reiniciar, reinstalar, áudio e economia de energia do USB.
- Passo a passo dos problemas mais comuns.

## Atualizar
Botão **Verificar atualização**. Precisa do repositório público: cada envio para `main` gera uma Release.

## Limites
Não altera o nome no Windows, não atualiza firmware e não sabe se o cabo foi puxado.

## Gerar o .exe
Envie os arquivos ao GitHub e baixe **mic-doctor-windows** em Actions > Artifacts.
