# Design

## Context

- O app é Qt Quick (Qt 6.12) com `QQuickStyle::setStyle("Material")` (`desktop/src/main.cpp`). São 21 arquivos QML, cerca de 4.600 linhas, com cores e tamanhos fixos espalhados em cada um.
- `Theme` (`desktop/src/theme.cpp`) observa `~/.local/state/omarchy/current/theme/colors.toml`, mas lê só `accent`. Ele já consulta o `hyprctl` a cada segundo para o arredondamento. O `colors.toml` traz a paleta completa: `background`, `dark_`/`darker_`/`lighter_background`, `foreground`, `dark_`/`light_`/`bright_foreground`, as cores ANSI normais e `bright_*`, `selection`, `muted` e `mode`.
- A lista vem do daemon (`list` por cofre, `search` com busca), e `Backend::loadItems` já filtra no cliente quando há busca e cofre ao mesmo tempo. Cada resumo traz `kind` e `favorite`.
- A força da senha já existe no núcleo (`omapasswd_core::vault::generator::strength`, zxcvbn), memorizada por sessão no daemon (`strength_memo`, `daemon/watchtower.rs`). Só a Watchtower a usa hoje.
- `desktop/tests/gui/gui_tests.cpp` dirige o QML real offscreen contra um daemon falso, encontra elementos por `objectName` e, com `OMAPASSWD_SHOTS=<dir>`, salva uma captura de cada estado.
- O Hyprland desfoca o que está atrás de qualquer janela com pixels translúcidos quando `decoration:blur:enabled` está ligado. Aqui está ligado: size 11, 3 passes.
- Referência visual: canvas "omapasswd — visual C" (https://claude.ai/artifact/YSXmSCQyBcg9Q54DKmVVsN), artboards `GlassMain`, `GlassUnlock`, `GlassWatchtower` e `GlassQuick` para o vidro, e `Main`, `Unlock`, `Watchtower` e `Quick` para o recuo opaco. As medidas que valem estão na tabela abaixo.

## Goals / Non-Goals

**Goals:**
- Reproduzir as 4 telas de vidro com fidelidade de pixel no tema roxo atual, com a janela na mesma escala do mockup.
- Ter um único lugar de verdade para cores, tipografia, espaçamentos, raios e opacidades, para que as outras telas herdem o visual sem valores soltos.
- Manter acessibilidade de teclado, leitores de tela, espelhamento da direita para a esquerda e todos os `objectName` atuais.

**Non-Goals:**
- Refração do desktop atrás da janela. Uma janela comum do Wayland não consegue ler o que está atrás dela, e num gerenciador de senhas é bom que seja assim. A lente do `glass.frag` fica de fora.
- Animações novas além das transições curtas de estado (hover, foco, seleção).
- Mudar o fluxo ou o conteúdo das telas que não aparecem nos mockups. Elas só trocam de componentes.
- Extensão de navegador.

## Decisions

### 1. Estilo Basic com controles próprios, no lugar do Material

O app passa a usar o estilo `Basic` do Qt Quick Controls, com um conjunto de componentes em `desktop/src/ui/`. Eles derivam dos `QtQuick.Templates` (Button, ItemDelegate, TextField, Switch, Menu, Dialog, ToolTip...), o que preserva foco, teclado, acessibilidade e `objectName`.

- *Alternativa*: domar o Material com `Material.background` e afins. Descartada porque ripple, elevação e campos preenchidos não chegam ao mockup e brigam com o vidro.
- *Alternativa*: Fusion. Descartada pelo mesmo motivo, com aparência de desktop clássico.

### 2. Paleta no `Theme` (C++), tokens num singleton `Style` (QML)

- `Theme` lê todas as chaves de cor do `colors.toml` e o `mode`, e as expõe como `QVariantMap palette` mais `dark` (bool). Uma cor ausente cai na paleta escura padrão, que é a do tema roxo atual. Também passa a ler `decoration:blur:enabled` na mesma consulta periódica que já faz para o arredondamento.
- `desktop/src/ui/Style.qml` (`pragma Singleton`) transforma a paleta em tokens semânticos. É o único arquivo QML que conhece nomes de cor do tema. Mapeamento no modo escuro (no claro, as `bright_*` viram as normais e os brancos translúcidos viram pretos translúcidos):

| Token | Origem | Tema roxo |
|---|---|---|
| `tint` | `dark_background` | `#1c071e` |
| `text` | `bright_foreground` | `#eee8f8` |
| `muted` | mistura 50% `foreground` e `dark_foreground` | `#b9b1c4` |
| `faint` | `dark_foreground` | `#978da4` |
| `line` | `text` a 10% | |
| `accent` | `accent` | `#a4a7ff` |
| `accentHi` | `accent` misturado com branco a 35% | `#c4c6ff` |
| `accentFg` | `darker_background` ou branco, o que tiver mais contraste | `#130114` |
| `accA` / `accB` / `accLine` / `accGlow` | `accent` a 24% / 12% / 30% / 35% | |
| `danger` / `warn` / `ok` / `info` | `bright_red` / `bright_yellow` / `bright_green` / `bright_blue` | |
| `avatar[0..4]` | `accent`, `bright_cyan`, `bright_red`, `bright_blue`, `bright_yellow` | |
| opaco: `side` / `list` / `detail` / `raised` | `darker_` / `dark_` / `background` / `lighter_background` | |

- *Alternativa*: tokens em C++. Descartada porque misturas e transparências são mais legíveis e fáceis de ajustar em QML, e o C++ fica só com a leitura do arquivo.

### 3. Vidro: janela translúcida + blur do Hyprland + painéis iluminados

- `main.cpp` pede um formato de superfície com canal alfa, e `ApplicationWindow.color` fica `transparent`. Um `Rectangle` de fundo pinta `Style.tint` com a opacidade calculada (decisão 4). O Hyprland desfoca o que está atrás, sem regra de janela.
- `GlassPanel.qml` envolve um `ShaderEffect` com `ui/shaders/glass.frag`, que vem do `pill.frag` do launcher sem a sombra externa. Ele desenha: degradê vertical de tinta, contorno de 1 px, linha de luz no topo que some nos cantos, brilho vindo de cima até a metade, borda especular com luz de cima à esquerda e granulado preso à tela. É usado no fundo da janela, na barra lateral, nos cartões, no cartão de desbloqueio e no cartão do acesso rápido.
- Linhas da lista, botões, campos e etiquetas são `Rectangle`s com degradê e borda, porque o shader não compensa em elementos pequenos e numerosos.
- Sem brilhos coloridos: os halos dos mockups (avatar ativo, botão principal, ícone do desbloqueio, pontos de status) foram removidos a pedido do usuário. Ficam só as sombras pretas de menus, diálogos e do cartão de desbloqueio (`RectangularShadow` e `MultiEffect`).
- *Alternativa*: desfocar dentro do app com `ShaderEffectSource`. Descartada porque não enxerga o que está fora da janela e custa caro.

### 4. Opacidade mínima calculada, não fixa

O mockup usa tinta a 60%, medida sobre um papel de parede escuro. Sobre um papel de parede claro, 60% deixa o texto `muted` abaixo de 4,5:1. O `Theme` calcula o percentil 95 da luminância do papel de parede atual (`~/.local/state/omarchy/current/background`, reduzido a 64×36 px, recalculado quando o arquivo muda). `Style.glassAlpha` passa a ser `max(0,60; o alfa mínimo para que muted fique ≥ 4,5:1 sobre esse fundo)`. Para o papel de parede do mockup, o resultado continua 0,60. Sem papel de parede legível, o pior caso é branco puro para tema escuro e preto puro para tema claro.

- *Alternativa*: opacidade fixa alta (0,85). Descartada porque apaga o efeito justamente no caso que o usuário validou.

### 5. Recuo opaco

`Style.glass` = blur ligado (do `Theme`) **e** compositor é o Hyprland **e** a preferência "Transparência" está ativa (nova chave nas configurações locais do app, ligada por padrão). Quando falso, a janela pinta as camadas opacas (`side`/`list`/`detail`/`raised`) e o `GlassPanel` desliga o degradê translúcido, mas mantém contorno e linha de luz. Assim, os dois modos compartilham componentes.

### 6. Tipografia e ícones embutidos

- Outfit (fonte variável, OFL) e JetBrains Mono (OFL) vão no `resources.qrc` e são registradas em `main.cpp` com `QFontDatabase::addApplicationFont`. A fonte padrão do app vira Outfit. Embutir garante as mesmas métricas em qualquer máquina, condição para a fidelidade de pixel.
- Escala tipográfica do `Style`: 11 (rótulos em caixa alta e atalhos), 12 (secundário), 13 (navegação e corpo), 14 (títulos de linha e valores), 16 (marca), 20 (código 2FA), 22 (busca do acesso rápido e título do desbloqueio), 24 (título do item) e 26 (título de página). Pesos: 300, 400, 500, 600 e 700.
- Ícones: SVGs do Lucide (ISC) em `desktop/src/icons/`, com traço de 1,75, desenhados por um componente `Icon` sobre `IconImage`, que já colore ícones monocromáticos. Licenças em `desktop/src/third-party/` e instaladas pelo PKGBUILD em `/usr/share/licenses/omapasswd/`.

### 7. Shaders compilados no build

`desktop/bin/build`, `desktop/bin/test` e o `build()` do PKGBUILD rodam `qsb --qt6` (de `qt6-shadertools`) sobre `desktop/src/ui/shaders/*.frag`, gerando os `.qsb` que o `resources.qrc` referencia. Os `.qsb` gerados ficam no `.gitignore`.

- *Alternativa*: versionar os `.qsb`, como no launcher. Descartada porque deixa o binário do shader fora de sincronia com o código-fonte sem ninguém perceber.

### 8. Filtros e contagens no `Backend`

- `Backend` ganha `filter` (`"all"`, `"favorites"` ou um `kind`) e `counts` (`QVariantMap`: `all`, `favorites` e um por `kind`). As contagens são calculadas sobre a lista sem busca do cofre atual, que passa a ficar guardada à parte (`m_vaultItems`). `items` aplica o filtro no cliente, em cima do que a busca e o cofre já devolvem, como `loadItems` já faz com o cofre.
- Categorias da barra lateral e seus `kind`: Logins (`login`), Cartões (`card`), Notas seguras (`secure_note`), Identidades (`identity`), Redes Wi-Fi (`wifi_network`), Chaves SSH (`ssh_key`). Os outros tipos só aparecem em "Todos os itens".
- As entradas atuais da barra lateral que não estão no mockup (Lixeira, Importar e backup, Wi-Fi, Integridade, Configurações) continuam lá, num grupo "Ferramentas" abaixo de "Segurança", com o mesmo componente e os mesmos `objectName`.

### 9. Força da senha pelo daemon

- A resposta de `get` passa a incluir `strength` (0–4) para itens com senha, pelo mesmo `strength_memo` da Watchtower.
- Novo método `strength { password, context }` para a edição. O app o chama com atraso de 150 ms enquanto o usuário digita. A senha só trafega pelo socket local do usuário, como já acontece ao salvar.
- O rótulo usa o score do zxcvbn (0 Muito fraca, 1 Fraca, 2 Razoável, 3 Boa, 4 Forte). O medidor tem 4 barras, e o score 0 mostra uma barra em `danger`.
- *Alternativa*: estimar no app em C++. Descartada porque duplicaria o zxcvbn, que já está no núcleo, e daria um resultado diferente do da Watchtower.

### 10. Watchtower no item e avatares

- O detalhe consulta `backend.watchtower`, já carregado desde o desbloqueio, pelo `vault_id`/`item_id`. A prioridade é vazada > reutilizada > fraca > sem 2FA. Item dispensado não mostra alerta. "Corrigir" reaproveita `VaultView.fixItem`.
- Cor do avatar: FNV-1a de 32 bits do `id` do item, módulo 5, indexando `Style.avatar`. É estável entre telas e entre aberturas. A inicial é o primeiro grafema do título em maiúscula, ou "?" se o título estiver vazio.

### 11. Acesso rápido e pedidos descem da barra (layer-shell)

Pedido do usuário depois de ver o app no Omarchy real: menos cara de "app solto", mais integrado ao sistema. No Wayland, os modos `--quick` e `--prompt` viram uma superfície layer-shell (biblioteca `layer-shell-qt`, que o pacote passa a exigir), com namespace `omapasswd`, camada overlay, presa só ao topo (fica centrada e logo abaixo da barra, que a empurra pela zona exclusiva) e com 8 px de margem. O próprio QML anima a descida e a subida; a regra do Hyprland (instalada em `/usr/share/omapasswd/hypr/omapasswd.lua`) dá o blur e desliga a animação do compositor, como o Omarchy faz com o `omarchy-menu`. Sem a regra, a tinta do painel sobe para 0,86. O cartão do painel tem o raio do Hyprland e borda de 2 px no tom do destaque, como as janelas do Omarchy; o pedido de destravar junta o pedido e o desbloqueio num cartão só, com Negar e Destravar lado a lado. O acesso rápido usa foco sob demanda e fecha ao perder o foco; o pedido usa foco exclusivo. Também saíram os ícones com fundo (o cadeado do desbloqueio e o logo da barra lateral), que pareciam genéricos.

- *Alternativa*: um plugin do Omarchy shell com ícone na barra. Descartada por enquanto: depende da API de plugins e de falar com o daemon pelo socket a partir do Quickshell.

### Medidas dos mockups (vidro, em px lógicos)

| Elemento | Medidas |
|---|---|
| Janela | raio = `theme.radius` (14 no mockup); contorno branco 10%; luz do topo branca 16%; tinta `tint` a `glassAlpha` |
| Barra lateral | largura 232; padding 14/10; espaço entre grupos 18; véu preto 16%; divisória `line` |
| Marca | quadrado 28, raio 9, degradê `accentHi`→`accent`, brilho 0/4/12 `accGlow`, ícone 15; nome 16/600 |
| Entrada de navegação | altura 32, raio 10, padding 0/10, espaço 10, ícone 16, texto 13 `muted`; ativa: degradê `accA`→`accB`, luz interna no topo branca 10%, anel `accLine`, texto `text` 500 |
| Rótulo de grupo | 11/500, caixa alta, espaçamento 0,08em, `faint`, padding 0/10, 4 abaixo |
| Coluna da lista | largura 340; divisória `line` |
| Busca | altura 40, raio 12, fundo branco 6%, contorno `line`, luz no topo 8%, ícone 17, texto 14/300, atalho à direita |
| Linha da lista | padding 8/10, espaço 12, raio 12; avatar 34 (raio 10, inicial 14/700, luz no topo branca 35%); título 14/500; subtítulo 12 `muted`; ativa: como a navegação ativa, mais brilho 0/4/14 `accGlow` no avatar |
| Detalhe | padding 26/30, espaço 18; avatar 54 (raio 16, 22/700, brilho 0/8/24); título 24/600; subtítulo 12 `muted`; botão Editar altura 34, raio 10, fundo branco 7% |
| Cartão | raio 14; fundo branco a `0,03 + (1 − glassAlpha) × 0,06`; contorno `line`; luz no topo 9%; linhas com padding 13/16; rótulo 12 `faint`; valor 14; separador de 1 px branco 12% que some nos 10% das pontas |
| Senha | mono 14, espaçamento 0,14em; barras 22×4, raio 2, espaço 3, brilho 6 da cor |
| Código 2FA | mono 20/500 `accent`, espaçamento 0,05em, brilho 18 `accGlow`; anel 26, traço 3, trilho branco 12% |
| Atalho (kbd) | mono 11, padding 1/6, raio 6, contorno `line`, fundo branco 4% |
| Etiqueta | 12, padding 3/10, pílula, fundo `accB`, anel `accLine` |
| Rodapé | padding 10/20, divisória no topo, véu preto 14%, 12 `muted` |
| Desbloqueio | cartão 380, padding 36/32/28, raio 22, degradê branco 10%→4%, contorno 12%, luz no topo 22%, sombra 0/24/60 preto 35%; ícone 60 (raio 18); título 22/600; campo altura 44, raio 14, fundo preto 22%, contorno `accent` a 55%, anel de foco 4 `accB`; botão altura 44, raio 14, degradê `accentHi`→`accent`, brilho 0/8/24 |
| Watchtower | título 26/600; 4 blocos em grade, espaço 12, padding 16, raio 16, número 30/600; bloco de vazadas com fundo `danger` 10% e contorno `danger` 40%; seções em cartão de raio 16 |
| Acesso rápido | cartão 680, raio 22, tinta em degradê de `glassAlpha − 0,08` a `glassAlpha + 0,06` (padrão 0,7); busca altura 64, ícone 22, texto 22/300, cursor `accent`; linhas com padding 9/12, raio 12 |

O desfoque em si é do Hyprland. Os 28 px do mockup só simulam o efeito e não viram parâmetro do app.

## Risks / Trade-offs

- [O desfoque deixa vultos do desktop visíveis atrás do cofre] → É só o que está atrás, e o conteúdo do cofre nunca vai para outro lugar. Quem preferir pode desligar "Transparência".
- [Fidelidade de pixel depende da escala da tela e da renderização de fonte] → As fontes vão embutidas. A comparação é feita a 1× com `OMAPASSWD_SHOTS` contra capturas dos artboards na mesma escala, com tolerância de 1 px em antisserrilhado.
- [Papel de parede muito variado, com regiões claras e escuras] → O percentil 95 protege o pior trecho, ao custo de um vidro mais opaco nesses casos.
- [Custo de GPU do shader em vários painéis] → Os painéis são poucos (no máximo 6 por tela), e o shader não lê textura de fundo. Itens repetidos não usam shader.
- [Reescrever 21 telas pode quebrar comportamento] → Os componentes mantêm `objectName` e sinais, e `gui_tests` roda a cada etapa. A migração vai tela a tela, com o app funcionando ao fim de cada uma.
- [Temas claros saem menos testados que os escuros] → O tema claro entra na verificação final, com captura e checagem de contraste.
- [`qsb` vira dependência de build] → Vai para `makedepends`. Sem ele, `desktop/bin/build` falha com mensagem dizendo qual pacote instalar.

## Migration Plan

Sem dados para migrar. A preferência "Transparência" é nova e começa ligada. Para desfazer a mudança, basta reverter os commits, já que o daemon só ganha campos e um método novos e nada existente muda de formato.
