# Tasks

Leia antes `telas.md` (o que cada tela deve ter, e as capturas) e `icones.md` (regras dos ícones).

Tudo na branch `feat/visual-em-camadas`. Os comandos do Gradle rodam em `mobile/android`. Commits e envio ao GitHub só com autorização do usuário.

## 1. Base que compila

- [x] 1.1 Instalar o SDK do Android em `~/Android/Sdk` (D8) e o `cargo-ndk` 4.1.2, sem mudar arquivos do projeto. Verificar: `./gradlew :app:assembleDebug` na `main` termina sem erro, num worktree temporário, e o emulador API 34 liga e aparece em `adb devices`.
- [x] 1.2 Compilar a branch como está e corrigir o que o commit `aa87027` tiver de errado. Verificar: `./gradlew :app:assembleDebug :app:testDebugUnitTest :app:lintDebug` passa.
  Situação em 2026-12-30: tudo passa. O `lintDebug` foi conferido no GitHub (PR #7), porque nesta máquina ele acusa um erro na `MainActivity` que também aparece na `main`.
- [x] 1.3 Gravar as capturas de "antes" fora do repositório e conferir nelas a tabela do diagnóstico. Verificar: cada linha da tabela é confirmada ou corrigida em `design.md`.

## 2. Tokens, escala e fontes

- [x] 2.1 Criar `Spacing` e `Shapes` (D1) e o teste que lê os `.kt` de `ui/`. Verificar: o teste falha com um `13.dp`, um canto de 20, um `fontSize` e um `FontFamily.Monospace` colocados de propósito, e passa sem eles.
- [x] 2.2 Aplicar a escala de títulos e `SecretText` em todas as telas (D2). Verificar: o teste da 2.1 passa, e um teste confere a família da fonte em senha à mostra, Gerador, código 2FA, chave SSH, Secret Key, impressão digital e código de integridade.

## 3. Fundo e luz

- [x] 3.1 Enquadrar a imagem com a função pura da D4. Verificar com teste: em 390×844, 844×390, 1280×800 e 320×640, a imagem cobre a tela toda, sem distorção, e nos dois primeiros tamanhos e no tablet o volante fica a no máximo 5% do ponto pedido.
- [x] 3.2 Dar a cada rota a sua força e acrescentar a segunda luz (D4). Verificar por teste: cada rota tem o valor de `telas.md`, com o item sozinho e ao lado da lista; com a escala de animação em 0, a troca acontece no quadro seguinte; parado, o fundo não pede quadros novos; ele não tem nó de semântica; e ocupa a janela inteira, também com o teclado aberto.
  O fundo parado com o teclado aberto foi conferido no emulador (celular e tablet), não por teste automático.
- [x] 3.3 Escrever o teste de contraste da D4 com todos os pares da lista, nas duas paletas do app e nos dois esquemas cinza. Verificar: texto com 4,5:1 e ícones e bordas com 3:1, no claro e no escuro. As tarefas 4 a 6 acrescentam à tabela os pares que criarem.

## 4. Camadas e destaque

- [x] 4.1 Criar `LayerCard`, `LayerGroup` e `LayerRow` e trocar os campos de texto pelos preenchidos (D3). Verificar: `EditTest`, `EnterTest` e `UnlockTest` passam, e a captura da edição mostra foco e erro.
- [x] 4.2 Ajustes, Lixeira, aparelhos, Emergency Kit, integridade, sair da conta, compartilhar, convites e leitura de QR em cartões, criando as capturas novas dessas telas. Verificar: `SettingsTest`, `ShareTest` e `Scan2faTest` passam, e as capturas mostram o fundo entre os cartões.
- [x] 4.3 Segurança: cartão "Vazadas" em destaque e achados em grupo (D5). Verificar em `SecurityTest`: com a busca ligada, "Vazadas" ocupa a largura toda; desligada, não existe (captura nova); o cartão escolhido é anunciado como selecionado.
- [x] 4.4 Gerador, cofre, item, edição, entrada, avisos de tela cheia e travado conforme `telas.md`, com as capturas novas, com o brilho da D4 só no botão principal da entrada e do travado. Verificar: `VaultTest`, `ItemTest`, `EditTest`, `EnterTest` e `UnlockTest` passam, e nenhuma captura tem dois botões preenchidos com a cor principal.

## 5. Telas largas e fonte grande

- [x] 5.1 Aplicar `readingWidth()` e o painel do detalhe (D6). Verificar em `TabletTest`: em 1280×800, o conteúdo de cada tela de `telas.md`, menos a lista do cofre, tem no máximo 640 dp, e os passos de entrada e avisos, 560; e no giro para retrato o item aberto continua aberto, e uma edição mantém o texto digitado.
- [x] 5.2 Manter os nomes das abas numa linha (D6). Verificar em `FontScaleTest`: com 200%, em inglês e pt-BR, cada nome ocupa uma linha e não é cortado; os testes de alvo de 48 dp continuam passando.
- [x] 5.3 Criar a verificação de texto cortado e de palavra quebrada (D8) e rodá-la com fonte em 200%, em inglês e pt-BR, em todas as telas de `telas.md`. Verificar: ela reprova "Generator" partido em duas linhas, passa em todas as telas, e a última ação de cada uma é alcançada.

## 6. Ícones por contexto

- [x] 6.1 Criar `icons.rs` no `core` e `tests/fixtures/icons.json` a partir de `icones.md`. Verificar: todos os casos de lá passam, e um teste recusa a mesma palavra em duas regras.
- [x] 6.2 Expor `icon` em `ItemSummary` e a função `item_icon` no `ffi`, e atualizar o cliente falso dos testes. Verificar: um teste em `crates/ffi/tests/items.rs` confere título, site e tipo; `cargo clippy --workspace --all-targets -- -D warnings` passa.
- [x] 6.3 Converter os SVGs com `tools/lucide.py` e incluir o aviso de licença. Verificar: um teste confere que todo `Symbol` tem desenho, e o script gera os mesmos arquivos quando roda de novo.
- [x] 6.4 Criar `ItemAvatar` com os 7 matizes e usá-lo na lista, no detalhe, em Segurança, na Lixeira e em "Novo item". Verificar: com "GitHub", "Banco Exemplo" e "E-mail pessoal", um teste confere que cada um tem o mesmo ícone nas quatro telas e que os três são diferentes entre si; mudar o título muda o ícone na lista e no detalhe; o de contraste cobre os 7 matizes, com 3:1, no claro e no escuro; e o TalkBack não recebe texto do ícone.

## 7. Verificação final

- [x] 7.1 Dar contextos variados ao cofre das capturas, regravar todas e olhar uma por uma. Verificar: toda captura de `telas.md` existe, `verifyRoborazziDebug` passa, e as notas de `docs/mockups.md` trazem as diferenças da D5.
- [x] 7.2 Rodar `cargo fmt --all --check`, `cargo test --workspace`, `./gradlew :app:testDebugUnitTest :app:verifyRoborazziDebug :app:lintDebug` e `tools/connected-test.sh` no emulador, com o servidor de teste. Verificar: tudo passa.
  Situação em 2026-12-30: tudo passa. O `lintDebug` foi conferido no GitHub (PR #7), porque nesta máquina ele acusa um erro na `MainActivity` que também aparece na `main`.
- [x] 7.3 Percorrer o app no emulador com dados de teste, em celular e tablet, claro e escuro. Verificar: a imagem aparece sob a barra de status e a de gestos, o conteúdo fica fora delas, e os ícones da barra de status são legíveis; trocar o papel de parede muda as cores do fundo; e, rolando 500 logins criados por um teste instrumentado com o cliente falso, o percentil 95 do tempo de quadro em `dumpsys gfxinfo` passa no máximo 20% do medido na `main`, no mesmo emulador.
  Medido em 2026-12-30 (mediana de 6 rodadas): 85 ms contra 73 na `main`, 16% a mais. O teste é o `ScrollFramesTest`.
- [x] 7.4 **(usuário, com o agente)** Comparar as capturas com o mockup em `docs/mockups.md`. Verificar: toda linha tem "confere" ou a diferença aceita.
  Em 2026-12-30 o usuário confirmou que a aprovação vale para todas as telas, com as diferenças anotadas.
- [x] 7.5 **(usuário)** Usar o APK novo no Galaxy S20 FE, com as cores do aparelho. Verificar: resultado anotado em `docs/mockups.md`: leitura no claro e no escuro, rolagem e ícones.
  Feito em 2026-12-30, com uma versão de teste instalada ao lado do app. Resultado e ajuste do painel da digital em `docs/mockups.md`.

## Workflow follow-up

- Enviar a branch e conferir o workflow `android` no GitHub, quando o usuário autorizar.
- Depois de juntar `feat/gpui-desktop`, trocar a tabela de ícones do app gpui pela do `core`.
