<p align="center"><img src="../docs/images/banner.webp" width="100%" alt="A barra sobre três papéis de parede: o vidro pega as cores deles enquanto a pílula mostra música, uma mensagem e o volume"></p>
<h1 align="center">Smooth</h1>
<p align="center">Uma barra flutuante de vidro para o Windows 11, com uma pílula no meio que cresce e vira o que você precisa.</p>
<p align="center"><a href="https://github.com/icadux/smooth/releases/latest">Baixar</a> · <a href="https://discord.gg/ypYdthMUR6">Discord</a> · <a href="../CHANGELOG.md">Novidades (em inglês)</a> · <a href="../README.md">Read in English</a></p>

> Versão pessoal do [fursonek/smooth](https://github.com/fursonek/smooth), com a mesma licença. Partiu da 0.6.0 do original.

![Tema escuro: ajustes rápidos, painel inicial e Iniciar acima da barra](../docs/images/dark.jpg)

O Smooth fica no lugar da barra de tarefas, do menu Iniciar, do Alt+Tab e dos ajustes rápidos. É um programa nativo só, escrito em Rust. Não usa navegador por dentro, não instala serviço e não pede conta.

> **Ainda é novo.** Ele funciona e toma cuidado com a sua barra de tarefas, mas pode ter falhas. Com `smooth --try` ele abre ao lado da barra normal e não muda nada.

## O que esta versão tem a mais

- **Conversa com o Claude** no painel inicial, com a lista das conversas ao lado. Usa o Claude Code e o seu plano.
- **Limites do Claude na barra:** sessão e semana lado a lado.
- **Som:** passe o mouse na pílula para ver cada player, com volume próprio. Uma ilha troca entre duas saídas de som com um clique.
- **Modo jogo** e uma **estante de jogos** com capas, que acha os jogos da Steam, Epic, Riot, Xbox, GOG, Ubisoft e Google Play Games.
- **Baterias** do headset, do teclado e do mouse na barra.
- **Várias barras**, por exemplo uma para trabalho e outra para jogos. A roda do mouse troca.
- **Organização de janelas:** um clique põe os programas de volta no lugar e abre os que faltam.
- **Tradução** do texto marcado ou de um pedaço da tela. Você responde no seu idioma e o texto sai no idioma da outra pessoa. Nada é enviado sozinho.
- **Limpar cache**, mostrando antes quanto cada item ocupa.
- **Qualquer cor de destaque**, por controles ou pelo código da cor.

Jogos, baterias, várias barras, organização de janelas e tradução vêm desligados. Ligue o que quiser nas Configurações.

## O que já vem do Smooth

- **Barra** com uma ilha por assunto: aplicativos, clima, memória, processador, discos, rede e outros. Dá para arrastar e mudar a ordem.
- **Pílula** com música, timer, próximo compromisso, notificações e códigos de acesso para copiar. Um clique abre o painel inicial.
- **Área de transferência** no <kbd>Win</kbd>+<kbd>V</kbd>, com textos, links, cores, arquivos e imagens.
- **Captura de tela** que espera na pílula para você arrastar para uma conversa ou desenhar em cima.
- **Iniciar e busca:** aplicativos, jogos da Steam, configurações, arquivos, contas e web.
- **Alt+Tab** com as janelas ao vivo.
- **Ajustes rápidos:** Wi-Fi, Bluetooth, saída de som, volume por aplicativo, brilho e mais.
- **16 idiomas**, português entre eles.

![Lista da área de transferência e uma captura na pílula](../docs/images/clipboard.jpg)

![Tema claro: clima, painel inicial e Iniciar](../docs/images/light.jpg)

## Atalhos

| Teclas | O que faz |
|---|---|
| <kbd>Win</kbd> ou <kbd>Ctrl</kbd>+<kbd>Esc</kbd> | Iniciar e busca |
| <kbd>Win</kbd>+<kbd>1</kbd>…<kbd>9</kbd> | abre aquele aplicativo da barra; com <kbd>Shift</kbd>, uma janela nova |
| <kbd>Win</kbd>+<kbd>A</kbd> | ajustes rápidos |
| <kbd>Win</kbd>+<kbd>N</kbd> | notificações |
| <kbd>Win</kbd>+<kbd>Ctrl</kbd>+<kbd>V</kbd> | volume de cada aplicativo e saída de som |
| <kbd>Win</kbd>+<kbd>V</kbd> | o que você copiou |
| <kbd>Win</kbd>+<kbd>Shift</kbd>+<kbd>T</kbd> | traduzir, depois de ligar em *Configurações → Tradução* |
| <kbd>Alt</kbd>+<kbd>Tab</kbd> | janelas |

## Como instalar

Precisa do Windows 11 em x64. Até agora só rodou em uma compilação do Windows, a 26300.

Baixe o `smooth.exe` na [última versão](https://github.com/icadux/smooth/releases/latest). É um arquivo só:

```
smooth.exe --try        ao lado da barra do Windows, sem tomar as teclas
smooth.exe              para valer
smooth.exe --install    copia para os seus programas, com atalho
```

O arquivo não é assinado, então o Windows pode avisar na primeira vez.

`--quit` fecha e `--uninstall` remove. As configurações ficam em `%LOCALAPPDATA%\Smooth Custom` e só são apagadas se você pedir.

Quando sai versão nova, a pílula avisa. Nada é instalado sem o seu clique.

### Compilar

Instale o [Rust](https://rustup.rs) e as ferramentas de C++ do Visual Studio e rode `cargo build --release`. O programa sai em `target\release`.

## A sua barra de tarefas sempre volta

- O estado da barra é anotado **antes** de ela ser escondida.
- Um segundo processo, bem pequeno, devolve a barra se o Smooth fechar, travar ou for encerrado.
- Nenhum arquivo do sistema é alterado e não precisa de administrador.
- Se tudo falhar: `smooth --restore`.

## Privacidade

Não há telemetria nem conta. Duas coisas já vêm ligadas:

- Algumas vezes por dia o Smooth pergunta ao GitHub se há versão nova. Desliga em *Configurações → Sobre*.
- Se o Claude Code estiver no PC, o Smooth pede a ele quanto do seu plano já foi usado. O Claude Code consulta a Anthropic com o próprio login, e o Smooth nunca vê a chave. Desliga em *Configurações → Limites de IA → Perguntar ao Claude Code*.

O resto só usa a internet quando você liga ou usa:

| Recurso | O que sai do PC e para onde |
|---|---|
| Clima | a cidade que você digita e as coordenadas dela, para o [Open-Meteo](https://open-meteo.com) |
| Atividade do GitHub | consulta à sua página pública de contribuições |
| Calendários | acesso aos endereços `.ics` que você adicionar |
| Limites de IA | acesso aos endereços `https://` que você adicionar |
| Tradução | o texto que você pede para traduzir, para o [MyMemory](https://mymemory.translated.net) ou, se você escolher o Claude, para a Anthropic |
| Conversa com o Claude | o que você escreve ali, para a Anthropic, pelo Claude Code e com o seu plano |

A conversa com o Claude não vê os seus arquivos. Ela fica guardada em `chats.json`, sem criptografia, na pasta das configurações. Os outros detalhes estão no [README em inglês](../README.md#privacy).

## Limites conhecidos

- As áreas de trabalho virtuais e o Win+Tab continuam com o Windows.
- Com um programa aberto como administrador na frente, a tecla Windows e o Alt+Tab funcionam como sempre.
- Bateria e brilho de notebook e entrada em rede Wi-Fi só foram testados com dados inventados.
- Não foram testados: tela de toque, jogos em tela cheia exclusiva e ARM64.

## Código e licença

[docs/DESIGN.md](../docs/DESIGN.md) explica como funciona e [CONTRIBUTING.md](../CONTRIBUTING.md) explica como mudar, os dois em inglês.

O programa é livre, sob a [GNU GPL, versão 3](../LICENSE). As partes `motion`, `shapes` e `compose` podem ser usadas em qualquer projeto, sob MIT ou Apache 2.0. Os créditos completos estão no [README em inglês](../README.md#licence).

O Smooth é um projeto independente, sem ligação com a Microsoft. Windows é marca da Microsoft.
