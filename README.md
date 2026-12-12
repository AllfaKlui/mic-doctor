# mic-doctor

Diagnóstico e correção de microfone no Windows. Rust, sem dependências externas.

## Gerar o .exe pelo GitHub
1. Crie um repositório (pode ser privado) e envie todos estes arquivos, incluindo a pasta `.github`.
2. Aba **Actions** > último build > baixe **mic-doctor-windows** em *Artifacts*.
3. Extraia e rode `mic-doctor.exe` (para corrigir: botão direito > Executar como administrador).

O Windows pode avisar que o programa é desconhecido, porque o .exe não é assinado.

## Opções
1. Diagnosticar: só lê. Lista entradas de áudio, dispositivos com erro e bloqueio de privacidade.
2. Corrigir: procura hardware, reativa/reinicia dispositivo, reinicia o áudio, desliga suspensão USB.
3. Monitorar: grava em `mic-doctor.log` cada vez que o mic cai ou volta.

Para religar a suspensão USB: Opções de Energia > Alterar configurações avançadas > Configurações USB.

## Limites
Não conserta cabo, porta ou microfone com defeito físico.
