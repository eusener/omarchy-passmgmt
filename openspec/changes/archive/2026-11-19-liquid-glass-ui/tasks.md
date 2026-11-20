# Tasks

## 1. Referências e dependências de build

- [x] 1.1 Salvar em `docs/mockups/liquid-glass/` capturas PNG a 1× dos 8 artboards do canvas "omapasswd — visual C" (4 de vidro e 4 opacos, no tema roxo e com os valores padrão dos ajustes), mais um `README.md` com o link do canvas. Verificar que as 8 imagens abrem e têm o tamanho do artboard (1280×800, 960×600, 1280×760 e 720×480).
- [x] 1.2 Adicionar Outfit (variável) e JetBrains Mono (OFL) e os SVGs do Lucide usados pelas telas (ISC) em `desktop/src/fonts/` e `desktop/src/icons/`, com as licenças em `desktop/src/third-party/`, e registrar tudo no `resources.qrc`. Verificar que `desktop/bin/build` compila e que `rcc --list` mostra os arquivos.
- [x] 1.3 Fazer `desktop/bin/build`, `desktop/bin/test` e o `build()` do PKGBUILD compilarem `desktop/src/ui/shaders/*.frag` com `qsb --qt6`, com os `.qsb` no `.gitignore` e erro claro quando o `qsb` faltar. Adicionar `qt6-shadertools` a `makedepends` e instalar as licenças de terceiros em `/usr/share/licenses/omapasswd/`. Verificar com um build limpo e com `makepkg -f` gerando o pacote, além de `pacman -Qlp` listando as licenças.

## 2. Tema completo e detecção do vidro (Theme)

- [x] 2.1 Fazer o `Theme` ler todas as chaves de cor e o `mode` do `colors.toml` e expor `palette` e `dark`, caindo na paleta padrão quando faltar alguma cor. Verificar com novos testes em `desktop/tests/omapasswd_tests.cpp`: tema completo, tema claro, chave ausente e troca de arquivo ao vivo emitindo `changed`.
- [x] 2.2 Ler `decoration:blur:enabled` na consulta periódica ao `hyprctl` e expor `blur`, falso fora do Hyprland. Verificar com teste usando um `hyprctl` falso (o construtor já aceita o caminho) que alterna o valor e emite `changed`.
- [x] 2.3 Calcular o percentil 95 da luminância do papel de parede atual (reduzido a 64×36 px, recalculado quando o arquivo muda) e expor `wallpaperLuminance`. Verificar com testes sobre uma imagem branca, uma preta e uma metade clara e metade escura.

## 3. Sistema de design (Style e componentes base)

- [x] 3.1 Trocar o estilo para `Basic` em `main.cpp`, registrar as fontes embutidas, definir Outfit como fonte do app e pedir superfície com canal alfa. Verificar que o app abre com o mesmo conteúdo, ainda sem o visual novo, e que `gui_tests` passa.
- [x] 3.2 Criar `desktop/src/ui/Style.qml` (singleton) com os tokens da tabela do design: mapeamento da paleta, modo claro, `glassAlpha` pela regra de contraste, `glass` (blur, Hyprland e preferência), escala tipográfica, espaçamentos, raios e cores de avatar por FNV-1a. Verificar com um teste QML (`qmltestrunner` em `desktop/bin/test`) dos valores no tema roxo, do contraste ≥ 4,5:1 de `muted` sobre fundo branco e preto, e da estabilidade da cor do avatar.
- [x] 3.3 Escrever `ui/shaders/glass.frag` e `ui/GlassPanel.qml` (tinta em degradê, contorno, linha de luz no topo, brilho, borda especular e granulado, com modo opaco). Verificar com uma captura `OMAPASSWD_SHOTS` de um painel isolado comparada ao cartão do artboard `GlassUnlock`.
- [x] 3.4 Criar os componentes base em `desktop/src/ui/`: `Icon`, `Kbd`, `Avatar`, `NavEntry`, `ItemRow`, `SearchField`, `Card`, `FieldRow` (rótulo, valor, atalho, ações), `Hairline`, `GButton` (primário, secundário, fantasma), `GTextField`, `GSwitch`, `GMenu`, `GDialog`, `GToolTip`, `Tag`, `StrengthMeter`, `TotpRing`, `StatusDot` e `FooterBar`, seguindo as medidas do design, com foco por teclado visível e `Accessible.name`. Verificar com testes QML de foco por teclado e de espelhamento da direita para a esquerda em `NavEntry`, `ItemRow` e `FieldRow`.
- [x] 3.5 Adicionar a preferência "Transparência" em `SettingsPage` (ligada por padrão, guardada nas configurações locais do app) e ligá-la a `Style.glass`. Verificar em `gui_tests` que desligar troca a janela para o fundo opaco e que o valor persiste ao reabrir.

## 4. Recursos novos (backend e daemon)

- [x] 4.1 Daemon: incluir `strength` (0–4) na resposta de `get` para itens com senha, pelo `strength_memo`, e criar o método `strength { password, context }`. Verificar com testes Rust do daemon (campo presente, memorizado, ausente em item sem senha) e com `cargo clippy -D warnings`.
- [x] 4.2 Backend: adicionar `filter` e `counts`, guardar a lista sem busca do cofre em `m_vaultItems` e filtrar `items` por favorito e `kind` junto com busca e cofre. Verificar com testes em `omapasswd_tests.cpp` para cada filtro, para filtro com busca, para a contagem de uma categoria vazia e para a troca de cofre recalculando as contagens.
- [x] 4.3 Backend: expor `strengthFor(password)` com atraso de 150 ms, chamando o método `strength`, e um ajudante `watchtowerFor(vaultId, itemId)` que devolve o problema prioritário ou nenhum, respeitando os dispensados. Verificar com testes contra o `FakeDaemon`.
- [x] 4.4 Adicionar as strings novas (categorias, rótulos de força, faixas da Watchtower, rodapés, "Transparência") a `i18n/en.json` e `i18n/pt-BR.json`, com plurais. Verificar com o teste de tradução existente e conferindo que nenhum texto novo aparece em inglês com o idioma pt-BR.

## 5. Telas dos mockups (fidelidade de pixel)

- [x] 5.1 `Main.qml` e `VaultView.qml`: janela de vidro, barra lateral com Todos, Favoritos, Cofres, Categorias com contagens, Segurança e Ferramentas (Lixeira, Importar e backup, Wi-Fi, Integridade, Configurações), status de sync e travar, lista com busca, rótulo de grupo e `ItemRow` com avatar e ponto de aviso. Manter todos os `objectName`. Verificar com `gui_tests` (navegação por setas e Enter, filtro por categoria, favoritos, busca dentro do filtro, categoria vazia com ação de criar) e com a captura comparada a `GlassMain.png`, diferença de no máximo 1 px nas bordas.
- [x] 5.2 `ItemDetail.qml` em modo de leitura: cabeçalho com avatar 54, cartões com `FieldRow`, `StrengthMeter`, código 2FA com `TotpRing`, site, etiquetas, faixa da Watchtower com "Corrigir" e rodapé de atalhos. Verificar com `gui_tests` (atalho "Ctrl C" ao lado da senha, "Forte · 20 caracteres", faixa "Nenhum problema", faixa de reutilizada abrindo a edição, dispensado sem faixa) e com a captura comparada a `GlassMain.png`.
- [x] 5.3 `ItemDetail.qml` em modo de edição e criação: campos com `GTextField`, gerador (`GeneratorPopup.qml`), medidor que se atualiza ao digitar, desfazer e refazer, salvar e cancelar, nos mesmos cartões. Verificar com os testes de edição existentes em `gui_tests` e com um novo, de força que muda ao digitar.
- [x] 5.4 `UnlockView.qml`: cartão de vidro 380 com conta, senha mestra, Destravar, chave de segurança e atalhos, incluindo o estado de pedido de desbloqueio vindo de outro programa. Verificar com `gui_tests` (desbloqueio pelo Enter, erro de senha visível, pedido externo) e com a captura comparada a `GlassUnlock.png`.
- [x] 5.5 `WatchtowerPage.qml`: título, 4 blocos com contagens, seções Vazadas, Reutilizadas, Fracas e Sem 2FA em cartões, "Trocar senha" e "Corrigir", estado limpo e verificando. Verificar com `gui_tests` (grupo "Reutilizadas (3)", Corrigir abrindo o item em edição, dispensar) e com a captura comparada a `GlassWatchtower.png`.
- [x] 5.6 `QuickAccess.qml`: cartão de raio 22 com busca grande, rótulo de grupo, linhas com avatar e atalho na linha ativa, rodapé de atalhos, cofre travado pedindo desbloqueio antes. Verificar com `gui_tests` (Ctrl+C copia e fecha, travado mostra desbloqueio) e com a captura comparada a `GlassQuick.png`.
- [x] 5.7 Recuo opaco das 4 telas acima. Verificar com `gui_tests` em modo opaco comparando com `Main.png`, `Unlock.png`, `Watchtower.png` e `Quick.png`.

## 6. Demais telas no novo sistema

- [x] 6.1 `SettingsPage.qml` e `IntegrityPage.qml` com `Card`, `FieldRow`, `GSwitch` e `GButton`. Verificar com os testes existentes em `gui_tests` e revisando as capturas `OMAPASSWD_SHOTS`, sem nenhuma cor fixa restante (`grep -n '"#' desktop/src/SettingsPage.qml desktop/src/IntegrityPage.qml` vazio).
- [x] 6.2 `DataPage.qml` (importar, exportar e backup) e `WifiPage.qml` com `WifiQrDialog.qml`. Verificar com os testes existentes e com o mesmo `grep` vazio nesses arquivos.
- [x] 6.3 `VaultPage.qml` (membros e compartilhamento) e os diálogos de `VaultView.qml` (chave SSH, novo cofre, aceitar convite) com `GDialog`. Verificar com os testes de compartilhamento e de chave SSH em `gui_tests`.
- [x] 6.4 `OnboardingView.qml`, `AddDeviceView.qml` e `KitView.qml` (Emergency Kit). Verificar com os testes de onboarding e do kit, e conferindo que a impressão do kit continua igual (o `KitWriter` não muda).
- [x] 6.5 `PromptPanel.qml` (pedidos de terminal, SSH e passkey, também no modo `--prompt`), `ServiceMissing.qml`, `Toast.qml`, `ShortcutsOverlay.qml` e `ThemedDialog.qml`. Verificar com os testes de pedidos, de serviço ausente e de atalhos (`?` e Esc) em `gui_tests`.
- [x] 6.6 Remover os imports de `QtQuick.Controls.Material` e as cores fixas que sobraram. Verificar que `grep -rn 'Material\|"#[0-9a-fA-F]' desktop/src/*.qml` só encontra o que está em `ui/Style.qml`.

## 7. Verificação integrada

- [x] 7.1 Rodar `just check` (Rust, desktop e extensão) e verificar que tudo passa.
- [x] 7.2 Verificar no Omarchy real, com o pacote instalado: trocar o tema com o app aberto (roxo, outro escuro e um claro), desligar e religar o blur do Hyprland e trocar o papel de parede por um claro. Conferir o recuo opaco e a legibilidade em cada caso, e guardar as capturas em `docs/mockups/liquid-glass/real/`.
- [x] 7.3 Atualizar as capturas do README com `OMAPASSWD_GRAB` e documentar a preferência "Transparência" e a dependência do blur do Hyprland. Verificar que as imagens do README mostram o visual novo.

## 8. Painéis que descem da barra

- [x] 8.1 Integrar o `layer-shell-qt` ao build e ao `main.cpp`: no Wayland, `--quick` e `--prompt` viram superfície layer-shell (namespace `omapasswd`, overlay, topo, abaixo da barra), com `OMAPASSWD_NO_PANEL=1` para a janela comum. Verificar ao vivo no Hyprland com `hyprctl layers` que a superfície fica centrada logo abaixo da `omarchy-bar`.
- [x] 8.2 Main em modo painel: cartão com o raio do Hyprland e borda de 2 px, descida e subida animadas, `finish()` no lugar de `Qt.quit()`, altura acompanhando o conteúdo; pedido de destravar num cartão só com Negar ao lado de Destravar; sem ícones com fundo. Verificar com as cenas `promptPanelScene` e `quickPanelScene` em `gui_tests` e com a captura ao vivo do acesso rápido.
- [x] 8.3 Pacote e documentação: `layer-shell-qt` em `depends`, a regra do Hyprland em `/usr/share/omapasswd/hypr/omapasswd.lua` e o README explicando o painel e a regra. Verificar com `makepkg -f` e `pacman -Qlp`.
- [ ] 8.4 Verificar com o usuário, no Omarchy real e com a regra de blur aplicada, o acesso rápido e um pedido de destravar vindo da extensão. (Deixada de lado a pedido do usuário em 2026-11-19, no arquivamento.)

## Workflow follow-up

- Revisar com o usuário as capturas reais contra os mockups antes de arquivar.
- Arquivar a mudança com `/opsx:archive` depois da revisão, o que aplica o delta em `openspec/specs/desktop-app/spec.md`.
