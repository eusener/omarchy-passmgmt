# Design

## Context

Ver `proposal.md` para a motivação. O app é Jetpack Compose com Material 3 (BOM 2026.12.00, `minSdk` 34). O ponto de partida é o commit `aa87027`, que criou `ui/components/Backdrop.kt` e `cardLayer` e **nunca foi compilado**. As capturas no repositório são anteriores a ele. `telas.md` lista cada tela, com o que ela deve ter e as capturas; `icones.md` traz as regras dos ícones.

### Diagnóstico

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
| Travado e entrada | Todas | Boas: uma ação principal e largura limitada. Só ganham os campos da D3 e o brilho da D4 | — |

## Goals / Non-Goals

**Goals:** um só lugar para cada medida, cartão e regra de ícone; tudo verificável na JVM, sem aparelho.

**Non-Goals:** blur ou vidro no Android; biblioteca nova; animação de fundo.

## Decisions

### D1. Tokens e teste da grade

`ui/theme/Spacing.kt` e `Shapes` no `MaterialTheme`. Espaços: 4, 8, 12, 16, 24, 32, 48. Cantos: 8 (chips), 12 (ícone de 40), 16 (campos), 24 (cartões), 28 (destaques).

Um teste da JVM lê os `.kt` de `ui/` e recusa `dp` escrito à mão que não seja múltiplo de 4, e `fontSize` fora de `theme/`. Exceções: 1 e 2 dp para fios, e linhas com `// fora da grade: <motivo>`. É a mesma regra de `desktop/tests/grid_check.py`. O teste não exige o token em vez do número: trocar todos os literais aumentaria a change sem mudar a tela.

### D2. Escala de texto

Tamanhos: 12, 14, 16, 20, 24 e 32 sp. `headlineLarge` (32, SemiBold) é o título de todas as telas. `headlineMedium` deixa de ser usado para isso, e nenhum estilo `display` é usado; o número de "Vazadas" usa `headlineLarge`. Um componente `SecretText` aplica `RobotoMono` a senhas à mostra, códigos 2FA, chaves, impressões digitais e código de integridade. O teste da D1 recusa `FontFamily.Monospace`, `FontFamily.Default` e cantos fora da lista acima.

### D3. Cartões

Em `ui/components/Layers.kt`:

- `LayerCard`: cor `cardLayer`, canto 24, sombra pequena. A variante `hero`, com canto 28, é usada na conta (Ajustes), na senha gerada e no convite (Compartilhar); só a da senha gerada tem sombra maior.
- `LayerGroup`: um `LayerCard` com várias linhas separadas por um fio de 1 dp em `outlineVariant`.
- `LayerRow`: linha com ícone, título, apoio e ação, usada em Ajustes, Segurança, Lixeira, aparelhos e membros. `ListItem` fica com `containerColor` transparente dentro dela.

A lista do cofre continua `LazyColumn`, com cantos por posição, e sem sombra: a sombra de cada linha cairia sobre a vizinha. O vão de 2 dp vira 1 dp. A separação vem do tom: no claro, o fundo já é desenhado entre `surfaceContainerHigh` e branco, e o cartão é branco.

`TextInput` e `PasswordInput` passam de `OutlinedTextField` para `TextField` preenchido, com `surfaceContainerHighest`, canto 16 e sem linha embaixo. O foco é mostrado por uma borda de 2 dp em `primary`, e o erro por uma em `error`. Os demais `OutlinedTextField` das telas seguem o mesmo estilo.

Alternativa descartada: blur com a biblioteca Haze. Ela traria uma dependência e custo de GPU, e o mockup do Android usa superfícies opacas.

### D4. Fundo e luz

- **Enquadramento:** a imagem (1920×1200, volante no centro) é ampliada 1,6 vez além do recorte que cobre a tela, com o volante em 76% da largura e 27% da altura. O deslocamento é limitado para a imagem sempre cobrir a tela. A conta é uma função pura, testada em retrato, paisagem, tablet e janela estreita.
- **Força por tela:** entrada e travado 1,0; item, Gerador e Segurança 0,7; lista, Ajustes, edição e demais 0,4. O valor de cada tela está em `telas.md`. A rota atual do `MainScaffold` decide, e o valor sobe ao `AppRoot`. O item não tem rota própria: vale 0,7 quando ele está sozinho na tela, e 0,4 com a lista ao lado. O fundo ocupa a janela e ignora o teclado, então não se move quando ele abre. A troca usa `animateFloatAsState`, que o Compose já torna imediata com as animações do sistema desligadas.
- **Luz:** a do alto à esquerda, que já existe, e uma segunda, fraca, embaixo à direita: `primary` a 10% no claro e preto a 44% no escuro, como no mockup.
- **Brilho:** só o botão principal das telas de entrada e de cofre travado projeta sombra na cor `primary`.
- **Contraste:** a imagem é cinza e vira uma cor entre `low` e `high`. A força mistura essa cor com `background`, e as duas luzes vêm por cima. O teste chama a mesma função de cor que desenha o fundo, com as duas pontas, as três forças (0,4, 0,7 e 1,0) e cada luz em zero e no máximo, e usa o pior resultado. Um teste percorre uma tabela de pares e calcula o contraste de cada um:
  - sobre a imagem, nos piores pontos: `onSurface`, `onSurfaceVariant`, `primary`, `error`;
  - sobre `cardLayer`, o painel do tablet e os cartões dentro dele: os mesmos quatro;
  - campos: `onSurface` e `onSurfaceVariant` sobre `surfaceContainerHighest`;
  - botões, filtros, abas, avisos e cartões de Segurança: cada cor de texto sobre o próprio fundo;
  - ícones de ação e bordas de foco e de seleção: mínimo de 3:1.

  O teste roda nas duas paletas do app e em dois esquemas cinza com os tons que o Material You usa em cada papel, claro e escuro. O contraste depende quase só do tom, e não do matiz; por isso o cinza representa qualquer papel de parede. Se um par sobre a imagem falhar, a faixa entre `low` e `high` diminui; se outro falhar, troca-se o papel usado, nunca por uma cor fixa.

### D5. Destaque por tela

| Tela | Primário | O que muda |
|---|---|---|
| Cofre | "Novo item" | Botão em `primary`; a busca passa para `cardLayer` |
| Item | Título e campos | Ícone de 64 dp; aviso de senha fraca ou repetida depois dos campos continua onde está, no alto |
| Segurança | Vazadas | Cartão de largura toda, com 112 dp de altura mínima; os outros em pares |
| Gerador | A senha gerada | Cartão com sombra maior; "Copiar" é o único botão preenchido; tamanho e opções num grupo |
| Ajustes | Conta | Grupos em cartões; "Sair" continua em contorno |
| Edição | "Salvar" | Título grande abaixo da barra, em até duas linhas |

Onde o mockup muda comportamento ou texto, vale o app: o cadeado no cofre em vez do avatar, "Segurança" em vez de "Watchtower", anexos no detalhe, o cartão "Ignorados" e o botão "Novo item" sobre a lista no tablet.

O cartão escolhido em Segurança tem borda de 2 dp e continua anunciado como selecionado. A borda usa a cor de texto do próprio cartão, que contrasta com o fundo dele.

### D6. Telas largas e fonte grande

- `Modifier.readingWidth()` limita a 640 dp e centraliza, em qualquer janela, nas telas de `telas.md`, menos a lista do cofre e a folha "Novo item", que tem a largura do Material. A câmera do QR entra no limite. Os passos de entrada e os avisos de tela cheia ficam em 560.
- A lista e o detalhe continuam lado a lado a partir da largura que o `ListDetailPaneScaffold` já usa (840 dp), e a barra lateral aparece quando o `NavigationSuiteScaffold` decide. Janela dividida e dobrável seguem a largura da janela. O giro no meio de uma edição já preserva o texto (o estado está no `EditViewModel`), e não muda.
- Com lista e detalhe lado a lado, o detalhe fica numa superfície `surfaceContainer` com canto 28 e margem de 16 dp. Os cartões dentro dela mudam para um tom acima, para não sumirem no escuro.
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
