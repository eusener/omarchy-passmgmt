# Design

## Context

O app atual (`desktop/`) é um processo que só conversa com o daemon por JSON-RPC num socket Unix; chaves e itens ficam no daemon. Isso permite um segundo app sem tocar no cofre. Motivação em `proposal.md`; referência visual em `mockups/`.

Fatos conferidos no código-fonte do gpui 0.3.0 e do gpui-kit 1.2.0, e depois no protótipo (`desktop-next/docs/prototipo.md`):

- Há janela layer-shell com namespace, camada, âncora, margem e modo de teclado, todos definidos **na criação**. Não há API para mudar o modo de teclado depois, nem para esconder e reexibir uma janela.
- `Theme` tem `radius`, `radius_lg` e `window_radius`; a aparência do sistema vem do portal XDG (`color-scheme`).
- Há integração AccessKit nos componentes. Há relatos públicos de o Orca não ler o texto digitado em campos gpui.
- Existe `QuitMode::Explicit`, que mantém o processo vivo sem janelas.
- Não há shader próprio, bandeja nem limpeza de memória nos campos de texto.
- `gpui-kit` 1.0 saiu em 2026-12-14 e tem versão semanal.

Fatos conferidos no daemon:

- `item.save` e os demais métodos que mudam itens não avisam as janelas; a notícia só chega com `synced`, depois do servidor.
- `get` devolve os segredos como `••••••`, a menos que receba `reveal: true`. `item.save` grava o que receber.
- `settings.set` troca o objeto inteiro, e o app atual envia a cópia que tem na memória. Campos desconhecidos são ignorados na leitura e somem na gravação seguinte.
- O daemon liga o pedido à primeira conexão que chama `prompt.get`; se ela cai, o pedido é recusado. Um segundo painel do mesmo pedido se fecha sozinho.

## Goals / Non-Goals

**Goals:**

- Provar o painel antes de investir nas telas.
- Telas sem dependência de sistema, com a fronteira verificada pelo compilador.
- Isolar as dependências novas dos builds do servidor, do Android e do pacote atual.

**Non-Goals:**

- Abstrair já o que macOS e Windows vão precisar. A fronteira cobre só o que o Linux usa hoje.
- Compartilhar código de interface com o app atual.

## Decisions

### D1. Workspace próprio em `desktop-next/`, com três crates

```text
desktop-next/
  crates/ui        telas, componentes, estado, ícones, textos (gpui-kit)
  crates/platform  traits + implementação Linux
  crates/app       binário omapasswd-next: junta os dois
```

`ui` depende de `gpui-kit`, `omapasswd-proto`, `omapasswd-core` (formatos e força da senha) e das traits de `platform`; nunca de `zbus`, `libc`, `wayland-*` ou `std::os::unix`. As traits ficam num módulo sem `cfg`; a implementação fica em `platform::linux`, sob `cfg(target_os = "linux")`.

Um workspace separado evita que `cargo test --workspace` do CI do Android e a imagem do servidor passem a baixar e compilar o gpui, e deixa o `Cargo.lock` principal intacto. Alternativa descartada: um membro do workspace atual, mais simples, mas `--workspace` ignora `default-members`. O custo é um segundo `Cargo.lock`, atualizado pelo `bin/version-bump`.

O workspace novo tem `rust-toolchain.toml` próprio, com o Rust 1.101.0: o gpui 0.3.0 não compila com o 1.99.1 do projeto.

### D2. Fronteira de plataforma

Traits, uma por necessidade: `Transport` (conexão com o daemon), `Shell` (tipo de superfície do painel, animações ligadas, abrir o app atual), `Instance` (instância única), `Tray` (ícone e menu), `Autostart`, `Locale` (idioma e mudanças), `Prefs` (arquivo de preferências), `SystemTheme` (modo claro ou escuro) e `Notifier` (aviso de falha gráfica). No Linux: `hyprctl` e `HYPRLAND_INSTANCE_SIGNATURE` para animações e detecção do Hyprland, `LayerShellNotSupportedError` e a sessão X11 para o modal, D-Bus para instância e bandeja (`ksni`, a confirmar no protótipo). O monitor não é escolhido por nós: sem saída indicada, o compositor usa o que está em foco. Copiar segredos não entra: já é do daemon (`copy`).

A verificação automática tem duas partes: um teste que falha se `ui` tiver qualquer `cfg(` além de `cfg(test)`, `std::os`, caminhos absolutos ou `~/`, `hypr` ou `omarchy`; e a lista de dependências diretas de `ui` comparada com uma lista permitida. Código de Linux dentro do gpui não conta: ele tem a própria camada por sistema. `cargo check` para Windows não entra no CI: o `build.rs` do gpui exige o `windres`. A prova de compilação fica para os ports, como diz o INTENT.

### D3. Cliente IPC próprio, sobre `omapasswd-proto`

O `client.rs` atual atende uma chamada por vez e descarta as notificações que chegam no meio, o que serve ao CLI, mas não a uma janela. O app novo tem um cliente que correlaciona respostas por `id`, entrega notificações num canal, se reconecta e se apresenta com `Role::Gui`. Ele roda numa thread de fundo e passa mensagens ao executor do gpui. Nenhum método novo é necessário no daemon, mas dois avisos são: `vaults_changed` depois de cada método que muda itens (a lista `CHANGES` de `syncloop.rs` já os reúne), sem esperar o servidor, e `settings_changed` depois de `settings.set`. O app atual já trata o primeiro e passa a recarregar as configurações no segundo.

A autorização não muda: o socket é do usuário, e qualquer processo dele já pode se apresentar como `Gui` hoje. Quem consegue trocar binários no `PATH` do usuário também já consegue trocar o painel atual.

### D4. Estado fora das janelas

Um `Entity<AppState>` guarda conexão, cofres, filtro, seleção, edição e aviso. As janelas só desenham. Assim fechar e recriar um painel não perde nada, o que contorna a falta de esconder e reexibir. Ao travar, ou quando a conexão com o daemon cai, o estado descarta itens, detalhe e edição. Segredos fora da tela vencem a edição não salva.

### D5. Painéis em processo próprio

Como hoje: `omapasswd-next --prompt <id>` e `--quick`. No Hyprland, o painel nasce com teclado sob demanda, e para recuperar o foco a janela é fechada e aberta de novo, o equivalente ao `hide()`/`show()` atual. Nos outros compositores, o app atual começa exclusivo e passa a sob demanda; sem API para isso, o app novo abre sob demanda. O protótipo mede o resultado no Hyprland e no Sway aninhado. No Sway, o painel sob demanda aparece sem receber o teclado, então todo compositor que não seja o Hyprland usa o modal, já descrito em "Modal onde não há painel" de `desktop-app`; é menos do que o app atual faz, e a limitação vai para o README.

Reprovam o protótipo, no Hyprland:

| Critério | Limite |
| --- | --- |
| Digitar sem clicar quando o painel abre | falhar em 1 de 20 aberturas |
| Devolver o teclado à janela clicada | qualquer falha |
| Recuperar o foco recriando a janela, com o texto digitado mantido | qualquer falha |
| Abrir no monitor em foco | qualquer falha |
| Tempo até aceitar teclas | mais de 1 s com o app já aberto uma vez na sessão |

O usuário dispensou o teste com o Orca em 2026-12-30; nome e função continuam exigidos pela spec e são conferidos na árvore de acessibilidade. Memória, tamanho do binário e tempo de build são registrados para o usuário decidir, sem limite.

Os requisitos de `desktop-app` valem inteiros nos painéis, com três exceções: tema e cantos (D7), avatares (D8) e, fora do Hyprland, o teclado sob demanda ou o modal descritos acima.

Os painéis abrem com `cx.open_window`, e não com `gpui_kit::open_window`: o `Root` da biblioteca desenha em toda superfície layer-shell uma moldura quadrada com sombra. Sem ele, o painel trata o Tab por conta própria, e não há diálogos nem avisos da biblioteca dentro dele.

O namespace é `omapasswd-next`, para não herdar a regra de vidro do usuário. A animação de descida acontece dentro da superfície e respeita `omarchy toggle animations`.

### D6. Um app por vez no segundo plano

`Settings` ganha `background_app`, texto com `current` (padrão) ou `next`. É texto, e não um enum do serde, porque um valor desconhecido hoje faz o arquivo inteiro cair no padrão. `validate()` recusa outros valores na gravação, e a leitura trata desconhecido como `current`. Uma escolha só, em vez de uma por função, garante um ícone só. A leitura troca um valor desconhecido por `current` já em `Settings::load`, para que ele não impeça de gravar as outras opções.

O daemon e o CLI resolvem a escolha pela mesma função: `next` só vale se `omapasswd-next` existe no `PATH`. O resultado aparece em `status` como `background_app`, e é por ele que cada app sabe se deve ter ícone.

- **Pedidos:** `launch_command` escolhe o binário. `OMAPASSWD_PROMPT_CMD` continua vencendo.
- **Acesso rápido e início com a sessão:** `omapasswd quick` e o novo `omapasswd tray` leem o `settings.json`, porque o papel `Cli` não acessa `settings`, e `OMAPASSWD_GUI` continua vencendo. Os `.desktop` e o menu da bandeja passam a chamá-los. O arquivo de autostart continua um só, e o desligamento por usuário também.
- **Troca:** a escolha é feita nas Configurações do app novo. Com `settings_changed`, o app que perdeu tira o ícone e, sem janela, encerra. O app novo mostra o próprio ícone ou, ao devolver a função, inicia `omapasswd tray`.
- **Gravação:** o app novo lê `settings`, muda um campo e grava, para não usar uma cópia velha.

**Quando o app novo não consegue mostrar um pedido.** Ele só chama `prompt.get` depois de desenhar o primeiro quadro. Se em 5 segundos ninguém buscou o pedido, ou se a conexão que o buscou cair nesse prazo sem resposta, o daemon abre `omapasswd-gui --prompt <id>`, uma vez por pedido. Isso cobre biblioteca ausente, pânico, falta de vídeo e travamento na partida com um mecanismo só, e a corrida entre os dois se resolve em qualquer ordem: fica o que chamou `prompt.get` primeiro, seja o novo ou o atual, e o outro se fecha, como já acontece. Passados os 5 segundos, um painel que morre recusa o pedido, como hoje. Alternativa descartada: o app novo se trocar pelo atual, que não cobre pânico nem biblioteca ausente.

`omapasswd quick` e `omapasswd tray` iniciam o app novo como filho e esperam por ele até o fim, porque numa unit do systemd sair antes o encerraria; se ele sai com erro nos primeiros 10 segundos, executam o atual. No caso da bandeja, com `omapasswd-gui --tray --fallback`, que mostra o ícone mesmo com a escolha em `next`, até o fim da sessão ou até a escolha mudar. Se o app novo morrer depois disso, o ícone volta quando ele for aberto de novo ou na próxima sessão.

Para nunca haver dois ícones, os dois apps só mostram o seu enquanto têm o nome D-Bus `dev.omapasswd.Tray`.

**Voltar sem a interface.** `omapasswd-next --use-current` grava `current` sem abrir janela, e a mensagem de falha gráfica cita o comando. Fica no binário novo porque o papel `Cli` não altera configurações.

### D7. Tema

Um tema do gpui-kit derivado do padrão, com `radius` 10, `radius_lg` 14 e um valor próprio de 20 para painéis e diálogos; `window_radius` fica 0, porque o compositor arredonda. JetBrains Mono embutida para texto e código. As cores finais estão no `:root` de `mockups/source/Main.dc.html`, já com o texto apagado, o vermelho, o verde, o amarelo e o azul ajustados em relação ao padrão. Um teste calcula o contraste de cada par usado e manda sobre os mockups: um par abaixo de 4,5:1 é corrigido no app.

A preferência de tema fica em `~/.config/omapasswd/desktop-next.json`, atrás da trait `Prefs`, e não no daemon, por ser só deste app. Cada processo observa o arquivo, e é assim que um painel aberto muda junto. Arquivo ausente ou corrompido vale como Sistema.

### D8. Ícones por contexto

Uma função pura em `ui::icons` recebe tipo, título e site e devolve ícone e cor. A tabela tem 31 regras, e a origem é `mockups/source/Icons.dc.html`. O texto perde acentos e maiúsculas e é dividido em palavras inteiras; vence a primeira palavra do texto que alguma regra conheça. Palavras inteiras evitam "gol" em "golfe". SVGs do Lucide (ISC), embutidos e com o aviso de licença no pacote.

A cor passa a indicar categoria, e não cada item, diferente de `desktop-app`. É o que os mockups aprovados mostram.

### D9. Textos

Catálogos `en` e `pt-BR` próprios, em JSON com formas de plural, no formato dos atuais. A trait `Locale` lê `~/.config/omarchy/language` e observa a pasta; sem o arquivo, usa `LC_ALL`, `LC_MESSAGES` e `LANG`, nessa ordem. Conteúdo inválido ou idioma sem catálogo dá inglês. Um teste exige as mesmas chaves nos dois catálogos.

### D10. Edição sem perda

Ao começar a editar, o app chama `get` com `reveal: true`; sem isso, salvar gravaria `••••••` no lugar da senha. Guarda o item como `serde_json::Value` e registra só os campos que o usuário mudou.

Ao salvar, chama `get` de novo:

- **Igual ao original:** aplica os campos mudados e envia `item.save`.
- **Diferente:** avisa. "Salvar a minha" aplica os campos mudados sobre a versão nova, e o resto dela fica.
- **Não encontrado:** oferece salvar como item novo, sem `id` e sem anexos, ou descartar.

Um erro do `item.save` mantém a edição aberta com a mensagem do daemon. Restam milissegundos entre `get` e `item.save`, aceitos: o histórico do item guarda a versão anterior.

Desfazer a exclusão usa `trash.restore`. Itens novos vão para o cofre filtrado ou, em "Todos os itens", para o primeiro com permissão de escrita, com os não compartilhados na frente.

### D11. Segredos na memória

- O processo usa `PR_SET_DUMPABLE` 0 e `RLIMIT_CORE` 0, como o daemon. O portal do sistema recusa chamadas de um processo assim, porque não consegue abrir `/proc/<pid>/root`. Por isso o modo claro ou escuro é lido uma vez antes da proteção, quando ainda não há segredo no processo, e depois o app só ouve o sinal de mudança. Outros usos do portal, como escolher arquivos, não funcionariam; as funções que precisam deles ficam no app atual.
- O detalhe carrega o item sem `reveal`; o segredo só chega ao app ao revelar ou editar. Copiar usa `copy` do daemon e não passa pelo app.
- Ao travar, perder a conexão ou trocar de item, os textos secretos do estado passam por `zeroize` antes do descarte, inclusive os que estão dentro do `Value`.
- Campos de senha são esvaziados após o envio. As cópias internas do gpui-kit não são limpas, como as do Qt hoje.

### D12. Pacote e versões

`pkgbuild/desktop-next/PKGBUILD` gera `omapasswd-desktop-next` com o binário, o `.desktop` "omapasswd (novo)" (app_id `omapasswd-next`) e as licenças. Ele depende de `omapasswd>=` a primeira versão com `background_app`, e não da mesma versão, para que atualizar um não trave o outro. O `hello` do IPC já existe, e o app novo confere em `status` se `background_app` está presente; se não, pede para atualizar o omapasswd.

`bin/install-next` compila e instala os dois pacotes do mesmo código e reinicia o serviço, avisando antes que isso trava o cofre. Assim, quem o usa troca o omapasswd instalado pela versão local, como o `bin/install` já faz. Uma release futura do omapasswd que saia da `main` depois desta change mantém tudo; voltar a uma anterior ignora a escolha e volta ao app atual.

O pacote novo fica fora do `release.yml` nesta change.

### D13. Testes

- Estado e IPC: testes comuns contra um daemon falso em Rust, no molde de `desktop/tests/fakedaemon.h`.
- Telas: `#[gpui_kit::test]` com janelas sem tela, consultando nome, função, foco e estado.
- Com o daemon real, em conta de teste e pasta de dados temporária: roteiro dos painéis (4.6) e da janela (7.2), com resultado registrado.

## Risks / Trade-offs

- [O painel não recebe ou não devolve o teclado direito] → O grupo 1 testa isso antes de tudo e para o trabalho se falhar no Hyprland.
- [Biblioteca jovem, com versão semanal] → Versões exatas e `Cargo.lock` próprio; atualizar é tarefa deliberada.
- [Orca não lê texto digitado] → Medir no protótipo. Nome e função são exigidos; a leitura do texto digitado, não, e a limitação vai para o README do app.
- [Dois ícones durante a troca, ou nenhum] → Cada app decide pelo valor resolvido em `status`; testado nos dois sentidos.
- [Pedido sem painel por 5 s quando o app novo falha] → Aceito: o prazo total é de 90 s.
- [Duas interfaces para manter] → O app atual recebe só correções enquanto o novo evolui.
- [Binário e build pesados] → Medidos no protótipo; o workspace separado limita o efeito a quem compila o app novo.
- [Palavras com dois sentidos, como "claro" e "vivo"] → Afetam só o ícone; a tabela é revisada com testes.

## Migration Plan

1. O daemon com `background_app` sai primeiro, sem efeito visível: o padrão é o app atual.
2. O pacote novo é instalado por quem quiser, com `bin/install-next`.
3. Voltar atrás: escolher o app atual nas Configurações ou remover o pacote. Um daemon antigo ignora o campo novo.
