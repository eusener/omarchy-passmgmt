# Design

## Context

Ver `proposal.md` para a motivação. O app é Jetpack Compose com Material 3 (BOM 2026.12.00, `minSdk` 34). O ponto de partida é o commit `aa87027`, que criou `ui/components/Backdrop.kt` e `cardLayer` e **nunca foi compilado**. As capturas no repositório são anteriores a ele. `telas.md` lista cada tela, com o que ela deve ter e as capturas; `icones.md` traz as regras dos ícones.

### Diagnóstico

Conferido nas capturas do commit `aa87027` em 2026-12-30: as linhas se confirmam, menos a última, corrigida.

Caminhos relativos a `mobile/android/app/src/main/java/app/omapasswd/android/ui/`.

| Tela | Área | Problema encontrado | Correção |
|---|---|---|---|
| Todas | Fundo | `components/Backdrop.kt`: recorte central deixa o volante atrás da lista; a força só muda entre travado e destravado (`AppRoot.kt`) | D4 |
| Todas | Fontes | Segredos usam `FontFamily.Monospace`, a mono do sistema; `RobotoMono` (`theme/Type.kt:19`) está embutida e sem uso | D2 |
| Todas | Fontes | Título de tela em três estilos: `headlineLarge` no cofre, `displaySmall` (36 sp, fora da escala) nas outras abas, `headlineMedium` nos passos | D2 |
| Cofre | Hierarquia | `vault/VaultScreen.kt`: busca mais escura que os cartões; "Novo item" em `primaryContainer`, com menos força que o mockup | D5 |
| Item | Hierarquia | `item/ItemScreen.kt:195`: ícone de 56 dp, 64 no mockup; o detalhe estica no tablet | D5, D6 |
| Segurança | Hierarquia | `security/SecurityScreen.kt:169`: cinco cartões iguais, sem primário | D5 |
| Segurança | Camadas | `:222`: achados soltos sobre a imagem, com a inicial no lugar do ícone | D3, D7 |
| Gerador | Camadas | `generator/GeneratorScreen.kt:185`: tamanho e opções soltos sobre a imagem | D3 |
| Ajustes | Camadas | `settings/SettingsScreen.kt:159,176,216`: `ListItem` tem fundo opaco e corta a imagem em faixas | D3 |
| Edição | Camadas | `components/Steps.kt`: campos só com contorno, texto direto sobre a imagem | D3 |
| Compartilhar, conta, Lixeira | Camadas | Linhas soltas sobre a imagem | D3 |
| Abas | Fonte grande | "Generator" vira "Generat/or" em 200% (`font200_vault_light.png`) | D6 |
| Tablet | Largura | Só os passos têm limite (560 dp); Gerador, Segurança, Ajustes e edição esticam | D6 |
| Espaçamento | Grade | Já está em múltiplos de 4, menos o vão de 2 dp da lista e a borda de 3 dp em Segurança | D1 |
| Travado e entrada | Hierarquia | Cadeado abaixo do título e fora do centro, num círculo; botão apagado sem senha; volante quase invisível. A primeira leitura as deu como boas, e o usuário apontou que diferiam do artefato | D3, D4, D5 |

## Goals / Non-Goals

**Goals:** um só lugar para cada medida, cartão e regra de ícone; tudo verificável na JVM, sem aparelho.

**Non-Goals:** blur ou vidro no Android; biblioteca nova; animação de fundo.

## Decisions

> **Revisão de 2026-12-30.** Ao ver a primeira versão, o usuário disse que as telas estavam diferentes do artefato. A regra passou a ser: no visual, vale o artefato; em texto e comportamento, vale o app. D2 a D6 foram corrigidas abaixo, e o usuário aprovou o resultado lado a lado com os mockups.

### D1. Tokens e teste da grade

`ui/theme/Spacing.kt` e `Shapes` no `MaterialTheme`. Espaços: 4, 8, 12, 16, 24, 32, 48. Cantos: 8 (chips), 12 (ícone de 40), 16 (campos), 24 (cartões e campos), 28 (destaques).

Um teste da JVM lê os `.kt` de `ui/` e recusa `dp` escrito à mão que não seja múltiplo de 4, e `fontSize` fora de `theme/`. Exceções: 1 e 2 dp para fios, e linhas com `// fora da grade: <motivo>`. É a mesma regra de `desktop/tests/grid_check.py`. O teste não exige o token em vez do número: trocar todos os literais aumentaria a change sem mudar a tela.

### D2. Escala de texto

Tamanhos: 12, 14, 16, 20, 24, 32 e 40 sp. `headlineLarge` (32, Bold) é o título de todas as telas. `displaySmall` (40, Bold) aparece só na chegada, no número de "Vazadas" e no código lido do QR. Um componente `SecretText` aplica `RobotoMono` a senhas (também mascaradas), códigos 2FA, chaves, impressões digitais e código de integridade. O teste da D1 recusa `FontFamily.Monospace`, `FontFamily.Default`, os outros estilos `display` e cantos fora da lista acima.

### D3. Cartões

Em `ui/components/Layers.kt`:

- `LayerCard`: cor `cardLayer`, canto 24, sombra de 4 dp. A variante `hero`, com canto 28, é usada na conta (Ajustes), na senha gerada e no convite (Compartilhar). A sombra maior, de 8, fica na senha gerada, nos campos principais do item e em "Vazadas".
- `LayerGroup`: um `LayerCard` com várias linhas separadas por um fio de 1 dp; no item, o fio começa a 16 dp da borda.
- `LayerRow`: linha com ícone, título, apoio e ação, usada em Ajustes, Segurança, Lixeira, aparelhos e membros.
- `Segments`: escolha entre poucas opções (senha ou frase, permissão, segurança do Wi-Fi), no lugar dos chips.

A lista do cofre continua `LazyColumn`, com cantos por posição, e sem sombra: a sombra de cada linha cairia sobre a vizinha. O vão de 2 dp vira 1 dp. A separação vem do tom: no claro, o fundo já é desenhado entre `surfaceContainerHigh` e branco, e o cartão é branco.

`TextInput` e `PasswordInput` passam de `OutlinedTextField` para `TextField` preenchido, com `surfaceContainerHighest`, canto 24, rótulo acima do campo e sem linha embaixo. O foco é mostrado por uma borda de 2 dp em `primary`, e o erro por uma em `error`. Gerar senha é um ícone dentro do campo.

Alternativa descartada: blur com a biblioteca Haze. Ela traria uma dependência e custo de GPU, e o mockup do Android usa superfícies opacas.

### D4. Fundo e luz

- **Enquadramento:** a imagem do Android é própria (1600×1600, porta inteira, gerada por `desktop/tools/backdrop/render.sh android`). Cada tela tem um `Relief`: força, posição do volante, ampliação e a faixa em que o desenho perde força para descansar atrás do conteúdo. O deslocamento é limitado para a imagem sempre cobrir a tela. A conta é uma função pura, testada em retrato, paisagem, tablet e janela estreita.
- **Por tela:** `ENTRY` 0,70; `LOCKED` 0,88, com o volante no centro, atrás do selo; `FOCUS` 0,72 (item sozinho, Gerador e Segurança); `REST` 0,44 (as demais); `WIDE` 0,80 (lista com o detalhe ao lado). A rota atual do `MainScaffold` decide, e o valor sobe ao `AppRoot`. O fundo ocupa a janela e ignora o teclado. A troca usa `animateFloatAsState`, que o Compose já torna imediata com as animações do sistema desligadas.
- **Custo:** o fundo é desenhado numa camada própria (`CompositingStrategy.Offscreen`). Sem ela, rolar 500 logins levou o percentil 95 do quadro de 73 para 128 ms no emulador; com ela, 85.
- **Luz:** a do alto à esquerda e uma segunda, fraca, embaixo à direita: `primary` a 10% no claro e preto a 44% no escuro.
- **Brilho:** só o botão principal das telas de entrada e de cofre travado projeta sombra na cor `primary`.
- **Contraste:** a imagem é cinza e vira uma cor entre `low` e `high`. O teste usa a mesma função de cor que desenha o fundo e percorre a tela ponto a ponto (imagem enquadrada, máscara e as duas luzes), em retrato, paisagem e tablet, e usa o pior ponto. No escuro, `high` ficou em 44% de `primary`, contra 48% medidos no artefato, para o texto passar de 4,5:1. Um teste percorre uma tabela de pares e calcula o contraste de cada um:
  - sobre a imagem, nos piores pontos: `onSurface`, `onSurfaceVariant`, `primary`, `error`;
  - sobre `cardLayer`, o painel do tablet e os cartões dentro dele: os mesmos quatro;
  - campos: `onSurface` e `onSurfaceVariant` sobre `surfaceContainerHighest`;
  - botões, filtros, abas, avisos e cartões de Segurança: cada cor de texto sobre o próprio fundo;
  - ícones de ação e bordas de foco e de seleção: mínimo de 3:1.

  O teste roda nas duas paletas do app e em dois esquemas cinza com os tons que o Material You usa em cada papel, claro e escuro. O contraste depende quase só do tom, e não do matiz; por isso o cinza representa qualquer papel de parede. Se um par sobre a imagem falhar, a faixa entre `low` e `high` diminui; se outro falhar, troca-se o papel usado, nunca por uma cor fixa.

### D5. Destaque por tela

| Tela | Primário | O que muda |
|---|---|---|
| Cofre | "Novo item" | Botão em `primary`; a busca passa para `cardLayer`. No tablet, a lista fica solta sobre o fundo, e o botão vai para a barra lateral |
| Item | Título e campos | Ícone de 64 dp; usuário, senha e 2FA na mesma peça, com o tempo do código num anel; avisos depois dos campos |
| Segurança | Vazadas | Cartão de largura toda, com 112 dp de altura mínima; "Reutilizadas", "Fracas" e "Sem 2FA" em três colunas (duas se não couberem ou com fonte grande), e "Ignorados" numa linha |
| Gerador | A senha gerada | Cartão com sombra maior; "Copiar" é o único botão preenchido; tamanho e opções num grupo |
| Ajustes | Conta | Grupos em cartões; sincronizar é um ícone na conta; "Sair" preenchido em `errorContainer` |
| Edição | "Salvar" | Título grande abaixo da barra, em até duas linhas |
| Travado | "Destravar" | Selo sobre o volante; o botão fica aceso e, sem senha, leva ao campo |

No celular, a barra de abas só aparece nas quatro telas principais: item, edição, compartilhar e as telas abertas por Ajustes ocupam a janela toda, como no artefato.

Onde o mockup muda comportamento ou texto, vale o app: o cadeado no lugar do avatar, "Segurança" em vez de "Watchtower", anexos no detalhe, "Ignorados", o tempo de inatividade, o campo do segredo 2FA e o painel da digital, que é do Android e esconde o formulário enquanto está aberto.

O cartão escolhido em Segurança tem borda de 2 dp e é anunciado como selecionado.

O painel da digital é do Android, e o app só controla os textos. Com o sensor sob a tela, o aviso dele cobre o botão obrigatório do canto. No Android 17 ou mais novo, que tem um X no painel, o botão recebe um caractere invisível e a descrição diz "ou toque no X para usar a senha"; com o leitor de tela ligado, ele mantém o nome. Nos anteriores, continua visível, com linhas vazias que o levam para cima do aviso.

### D6. Telas largas e fonte grande

- `Modifier.readingWidth()` limita a 640 dp e centraliza, em qualquer janela, nas telas de `telas.md`, menos a lista do cofre e a folha "Novo item", que tem a largura do Material. A câmera do QR entra no limite. Os passos de entrada e os avisos de tela cheia ficam em 560.
- A lista e o detalhe continuam lado a lado a partir da largura que o `ListDetailPaneScaffold` já usa (840 dp), e a barra lateral aparece quando o `NavigationSuiteScaffold` decide. Janela dividida e dobrável seguem a largura da janela. O giro no meio de uma edição já preserva o texto (o estado está no `EditViewModel`), e não muda.
- Com lista e detalhe lado a lado, o detalhe fica numa superfície `surfaceContainer` com canto 28 e margem de 24 dp, ou mais onde as barras do sistema e o teclado pedem. Os cartões dentro dela mudam para um tom acima, para não sumirem no escuro.
- Os nomes das abas ficam numa linha só, e a escala da fonte deles é limitada a 1,3. É o que o Android faz nas próprias barras: o ícone e o leitor de tela continuam identificando a aba. Alternativa descartada: esconder os nomes, porque o ícone do Gerador não é óbvio.

### D7. Ícones por contexto

- **Regras no `core`:** `crates/core/src/vault/icons.rs`, função pura que recebe tipo, título e site e devolve `Symbol` e `Hue`, dois enums. As 31 regras, a leitura do texto, os matizes e os casos de teste estão em `icones.md`, com o commit de origem. Em Kotlin, a regra seria escrita pela terceira vez no futuro app de iOS.
- **Vetores compartilhados:** `tests/fixtures/icons.json`, como `formats.json`. O app gpui passa a usar o mesmo arquivo quando as branches se juntarem.
- **Ponte:** `ItemSummary` ganha `icon`, calculado em `summary()` com a primeira URL. Assim o site não precisa ir para a lista em Kotlin. O detalhe usa a função exportada `item_icon(kind, title, site)`. O resumo é montado a cada leitura e não fica guardado em cache; por isso o ícone acompanha uma edição, vale para itens antigos e para os da Lixeira, e nada precisa ser migrado. Só o app Android e o cliente falso dos testes usam `ItemSummary`.
- **Desenhos:** SVGs do Lucide (ISC), os mesmos do app gpui, convertidos por `mobile/android/tools/lucide.py` para `res/drawable/ctx_*.xml`. O script roda à mão, e os XML entram no repositório, como já acontece com `symbols.py`. Aviso em `third_party/icons/`. Os botões continuam com Material Symbols; dentro do quadrado do item, só Lucide.
- **Cores:** os 7 matizes da mesma tabela entram em `ExtraColors`, claros e escuros. O matiz neutro usa `secondaryContainer`, para os logins sem contexto seguirem as cores do aparelho.
- **Uso:** um componente `ItemAvatar`, em 40 e 64 dp, na lista, no detalhe, em Segurança, na Lixeira e na folha "Novo item". O desenho não tem descrição para o leitor de tela. `kindIcon` e `kindColors` saem; hoje só a lista, a folha "Novo item", o detalhe e a Lixeira os usam. Compartilhar, convites e integridade não listam itens. Iniciais continuam só para pessoas.

### D8. Verificação

- **SDK:** `~/Android/Sdk`, com as `cmdline-tools` do Google e, pelo `sdkmanager`, `platform-tools`, a plataforma do `compileSdk` (37.2), o NDK 29.0.14206865, `emulator` e a imagem API 34 `google_apis` x86_64. `ANDROID_HOME` é passado nos comandos, sem mudar o shell do usuário. A máquina tem `/dev/kvm` liberado.
- **Servidor de teste:** `tools/connected-test.sh` já o compila e inicia. Ele precisa de um PostgreSQL: `podman run -d --rm --name omapasswd-test-pg -e POSTGRES_USER=omapasswd -e POSTGRES_PASSWORD=omapasswd -e POSTGRES_DB=omapasswd -p 127.0.0.1:55432:5432 postgres:16`. O servidor local do usuário (porta 8443) não é usado.
- **Se algo não funcionar na máquina:** o CI roda os mesmos testes, mas exige enviar a branch, o que pede autorização. A tarefa fica aberta até um dos dois passar.
- **Fonte grande:** o `FontScaleTest` hoje cobre travado, cofre, item, novo login, Gerador, Segurança e Ajustes, mas só confere se a última ação é alcançada. A verificação roda no celular em todas as telas e, no tablet, na lista com o detalhe. Uma verificação nova lê o layout de cada texto na tela e recusa linha que termina no meio de uma palavra e texto cortado. Ficam de fora os títulos e nomes que podem ter reticências, e senhas, códigos e endereços, que quebram em qualquer ponto.
- **Antes e depois:** as capturas de `aa87027` ficam fora do repositório, só para comparar. As novas são regravadas com `recordRoborazziDebug` no fim de cada grupo de tarefas, e olhadas uma a uma antes do commit: a regravação aceita qualquer tela, inclusive uma quebrada.
- **Dados das capturas:** o cofre de teste ganha itens com contextos variados.
- **Aprovação:** as linhas de `docs/mockups.md`, com as diferenças da D5 já anotadas.

## Risks / Trade-offs

- [O código da branch pode não compilar] → É a primeira tarefa, antes de qualquer mudança.
- [Cores dinâmicas dão combinações que os testes não cobrem] → Só papéis do Material são usados, com pares de tons que ele garante; o teste usa amostras, e o usuário confere no aparelho dele.
- [Imagem em tela cheia pode pesar na rolagem] → O fundo não depende da rolagem e não é redesenhado com ela; conferido no emulador e no aparelho.
- [As capturas em revisão na `add-android-app` mudam] → A tabela é a mesma; a tarefa 8.3 de lá passa a julgar as novas.
- [Tabela de ícones repetida em duas branches] → Vetores compartilhados, e a troca no app gpui anotada no fim de `tasks.md`.
- [Palavras com dois sentidos, como "claro" e "vivo"] → Afetam só o ícone.

## Migration Plan

Nada muda nos dados. O APK novo instala por cima do atual, e voltar ao anterior não perde nada.
