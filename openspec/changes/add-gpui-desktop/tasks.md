# Tasks

## 1. Protótipo que decide a continuidade

- [x] 1.1 Criar o workspace `desktop-next/` com os crates `ui`, `platform` e `app`, `gpui-kit = "=1.2.0"` e `Cargo.lock` próprio, excluído do workspace principal; verificar com `cargo build` nos dois e com o `Cargo.lock` principal sem mudança.
- [x] 1.2 Fazer `omapasswd-next --prompt demo` abrir um painel layer-shell com campo de senha e dois botões, sem daemon; verificar no Hyprland que ele aparece abaixo da barra, centrado, no monitor em uso.
- [x] 1.3 Medir, no Hyprland e no Sway aninhado, e registrar em `desktop-next/docs/prototipo.md`: os critérios da tabela de D5, a animação e o modo claro e escuro pelo portal. Verificar: cada linha tem resultado, limite e compositor.
- [x] 1.4 Medir no mesmo documento: árvore de acessibilidade, tempo de abertura comparado ao `omapasswd-gui --prompt`, memória, tamanho do binário, tempo de build, falta de Vulkan, `cargo check` de `ui` para `x86_64-pc-windows-gnu` e um ícone de bandeja com `ksni` num processo gpui sem janela. Verificar: valores registrados, com os dois apps lado a lado onde couber.
- [x] 1.5 **(usuário, com o agente)** Decidir se continua. Um critério de D5 reprovado para o trabalho até o usuário decidir. Verificar: decisão e data escritas em `prototipo.md`.

## 2. Daemon, CLI e app atual

- [x] 2.1 Adicionar `background_app` a `Settings` e o valor resolvido a `status` (D6); verificar com testes de arquivo antigo, valor desconhecido na leitura sem perder as outras opções, valor inválido recusado na gravação e binário ausente.
- [x] 2.2 Emitir `vaults_changed` depois de cada método que muda itens e `settings_changed` depois de `settings.set`; verificar com teste de duas conexões `Gui`, sem servidor.
- [x] 2.3 Fazer `launch_command` escolher o binário e abrir o app atual se ninguém buscar o pedido em 5 segundos; verificar com testes de painel que não inicia, que chega atrasado nas duas ordens, que morre antes e depois dos 5 segundos.
- [x] 2.4 Fazer `omapasswd quick` e o novo `omapasswd tray` escolherem o app, com volta ao atual em falha e com `OMAPASSWD_GUI` vencendo; trocar os dois `.desktop`; verificar com testes de cada caso e `desktop-file-validate`.
- [x] 2.5 No app atual, chamar `omapasswd quick` no menu da bandeja, tirar ou pôr o ícone conforme `status.background_app`, `--fallback` e o nome `dev.omapasswd.Tray` e recarregar as configurações em `settings_changed`; verificar com `desktop/bin/test`, com casos novos para cada um.
- [x] 2.6 Documentar a opção e os comandos no README; verificar que `cargo test --workspace` e `cargo clippy --workspace --all-targets -- -D warnings` passam.

## 3. Base do app

- [x] 3.1 Escrever as traits de `platform` e a implementação Linux (D2); verificar com testes da instância única num barramento privado, do idioma (arquivo, inválido, troca ao vivo, `LC_ALL` e `LANG`), das preferências corrompidas, das animações ligadas e desligadas e da escolha entre painel e modal.
- [x] 3.2 Escrever o cliente IPC (D3) e um daemon falso em Rust; verificar com testes de respostas fora de ordem, notificação no meio de uma chamada, reconexão e daemon ausente.
- [x] 3.3 Escrever `AppState` (D4); verificar com testes de travar e de perder a conexão com item aberto e em edição, com a tela limpa em até 1 segundo, e de mudança vinda de outro cliente em até 2 segundos.
- [x] 3.4 Aplicar o tema, os raios e a fonte embutida (D7), com a preferência lembrada; verificar com teste de contraste de cada par nos dois modos e de troca em até 1 segundo em dois processos.
- [x] 3.5 Escrever os catálogos `en` e `pt-BR` e o plural (D9); verificar com teste de chaves iguais e de textos sem tradução.
- [x] 3.6 Portar a tabela de ícones de `mockups/source/Icons.dc.html` para `ui::icons` (D8), com os SVGs e a licença; verificar com testes de todos os cenários de "Ícone pelo contexto da credencial".
- [x] 3.7 Adicionar o teste da fronteira de `ui` (D2) e o alvo `desktop-next` ao `justfile`; verificar que um `use std::os::unix`, um `cfg(unix)` e uma dependência fora da lista em `ui` fazem o teste falhar.
- [x] 3.8 Aplicar as proteções de memória (D11) e a saída em falha gráfica, com mensagem e notificação; verificar lendo `/proc/<pid>/mem` como o mesmo usuário (negado), com teste de que o estado limpo não guarda o segredo, e simulando a falta de Vulkan.

## 4. Painéis

- [x] 4.1 Implementar o painel de destravar com os métodos disponíveis; verificar com testes de tela dos cenários de "Campos do painel de desbloqueio".
- [x] 4.2 Implementar as aprovações de terminal e SSH, com os botões inativos por 500 ms; verificar com testes de digitação, clique duplo, Tab com Enter e Esc.
- [x] 4.3 Implementar o acesso rápido, inclusive com o cofre travado; verificar com testes de busca, cópia, Esc, perda de foco e o mesmo ícone da lista.
- [x] 4.4 Implementar o modal para X11 e compositores sem painel; verificar numa sessão X11 aninhada e com `OMAPASSWD_NO_PANEL=1`.
- [x] 4.5 Buscar o pedido só depois do primeiro quadro (D6); verificar que um pedido real, sem Vulkan e também com o binário trocado por um que aborta, abre no app atual e pode ser aprovado.
- [x] 4.6 Rodar no Hyprland os cenários dos dez requisitos citados em "Painéis do app portável" contra o daemon real; verificar com o resultado de cada um em `desktop-next/docs/paineis.md`.

## 5. Janela principal

- [x] 5.1 Implementar a janela única, o desbloqueio e os estados sem conta, serviço parado, reconexão e servidor inacessível; verificar com testes de senha errada, métodos indisponíveis, segunda abertura e cada estado, e a imagem ao lado de `mockups/travado-claro.png`.
- [x] 5.2 Implementar a barra lateral e a lista com busca, contagens e teclado; verificar com testes de filtro, busca dentro do filtro e categoria vazia, e com 2.000 itens criando só as linhas visíveis, com busca respondida em até 100 ms.
- [x] 5.3 Implementar o detalhe, com copiar, revelar, força, 2FA e alerta; verificar com testes de cada cenário de "Detalhe do item".
- [x] 5.4 Implementar criação, edição e favoritos sem perda de dados (D10); verificar com testes que mudam só o título de um item com segredos, anexos, tags e campos extras e comparam o resto do JSON, e com teste de cofre só de leitura.
- [x] 5.5 Implementar o aviso de item mudado ou apagado, a falha ao salvar, a confirmação ao descartar e o desfazer da exclusão; verificar com testes de cada cenário.
- [x] 5.6 Implementar o gerador; verificar com testes de tamanho, símbolos e frase-senha, usando `generate` do daemon.
- [x] 5.7 Implementar a Watchtower, com ignorar e desfazer; verificar com testes de contagem, de correção e do mesmo ícone da lista.
- [x] 5.8 Implementar as Configurações, com as listas dos mockups (`source/Main.dc.html`); verificar com testes de valor fora da lista e de mudanças alternadas nos dois apps.
- [x] 5.9 Implementar as ações que levam ao app atual; verificar que cada função listada em "Funções que ficam no app atual" tem a ação, que ela mostra a janela do atual (também com ele na bandeja) e que a ausência do binário é explicada.
- [x] 5.10 Implementar os atalhos e a sobreposição de `?`, e nomear todos os controles; verificar com testes de tela que nenhum controle fica sem nome e que os segredos ocultos não aparecem na árvore de acessibilidade.

- [x] 5.11 Implementar o ícone na bandeja, o menu, o início com a sessão a troca do app do segundo plano e `--use-current` (D6); verificar os cenários de bandeja e de "Escolha do app do segundo plano" com um StatusNotifierWatcher de teste, contando um ícone só em cada passo, e uma vez na barra do Omarchy.

## 6. Pacote e CI

- [x] 6.1 Criar o PKGBUILD, o `.desktop` e o `bin/install-next` (D12); verificar instalando, abrindo os dois apps, atualizando só o omapasswd, removendo o app novo com ele escolhido e abrindo o atual.
- [x] 6.2 Incluir o workspace novo em `bin/version-bump`; verificar com `tests/test_version_bump.py` e um build com `--locked`.
- [ ] 6.3 Criar o workflow com `fmt`, `clippy`, testes e fronteira do workspace novo; verificar rodando os mesmos comandos localmente e, quando o usuário autorizar o push, com o workflow verde e o `android.yml` sem baixar o gpui.
- [x] 6.4 Documentar instalação, limites e telas que ficam no app atual em `desktop-next/README.md`; verificar seguindo os passos do zero.

## 7. Verificação final

- [ ] 7.1 Rodar `just check` e os testes de `desktop-next`; verificar tudo verde.
- [ ] 7.2 Percorrer no Omarchy, com o daemon real e uma conta de teste, o fluxo destravar, buscar, ver, copiar, criar, editar, favoritar, apagar, desfazer, corrigir na Watchtower e mudar cada configuração; verificar com o resultado de cada passo em `desktop-next/docs/telas.md`.
- [ ] 7.3 **(usuário, com o agente)** Comparar cada tela com `mockups/`, em claro e escuro e nos dois idiomas; verificar com cada tela marcada como "confere" ou com a diferença aceita em `desktop-next/docs/telas.md`.
- [ ] 7.4 **(usuário)** Usar o app novo por uma semana, também no segundo plano, com os problemas anotados em `desktop-next/docs/telas.md`; um que perca dados ou deixe um pedido sem resposta é corrigido e a semana recomeça. Verificar: uma semana sem nenhum desses.
