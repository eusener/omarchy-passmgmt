# Proposal

## Why

O app desktop funciona, mas parece um protótipo. Ele usa o estilo Material do Qt sem ajustes e tem cerca de 100 cores fixas espalhadas pelos QML, 11 tamanhos de fonte avulsos e quase nenhum ícone. Do tema do Omarchy, aproveita só a cor de destaque: o fundo é sempre `#0e0e10`, então o app destoa de qualquer tema e não funciona com temas claros. O resto do desktop do usuário (menu e dock do `omarchy-launcher`) já usa uma linguagem de vidro líquido, e o omapasswd deve parecer parte dele.

Os mockups validados estão no canvas "omapasswd — visual C" (artboards `GlassMain`, `GlassUnlock`, `GlassWatchtower` e `GlassQuick`). Esta mudança leva o app até eles com fidelidade de pixel.

## What Changes

- **Novo visual de vidro líquido** em todo o app desktop. A janela fica translúcida sobre o blur do Hyprland. Os painéis internos (barra lateral, cartões, busca, acesso rápido) têm borda iluminada, brilho no topo e granulado, com shader próprio inspirado no `pill.frag` e no `glass.frag` do launcher. O item ativo usa o degradê do destaque com borda interna.
- **Tema completo do Omarchy**: o app passa a ler a paleta inteira do `colors.toml` (`background` e variações, `foreground` e variações, cores semânticas, `selection` e `mode`), além do destaque e do arredondamento, e atualiza tudo ao vivo.
- **Recuo para o opaco**: sem Hyprland, com o blur desligado ou com a transparência desativada nas configurações, o app usa as mesmas camadas do tema em fundo opaco. É a direção "opaco" do mesmo canvas.
- **Sistema de design próprio**: tokens centralizados (cores semânticas, escala tipográfica, espaçamentos, raios e opacidades), fonte **Outfit** na interface e JetBrains Mono para segredos e atalhos, ícones de traço no estilo Lucide e avatares coloridos com a inicial de cada item. Os controles próprios substituem os do Material.
- **Todas as telas** migram para o novo sistema: as 4 telas dos mockups seguem o desenho com fidelidade de pixel, e as demais (configurações, dados, Wi-Fi, integridade, cofre, onboarding, Emergency Kit, pedidos, diálogos, toasts e sobreposição de atalhos) usam os mesmos componentes e tokens.
- **Recursos que os mockups mostram e o app ainda não tem**:
  - filtros **Favoritos** e **Categorias** (Logins, Cartões, Notas seguras, Identidades, Redes Wi-Fi, Chaves SSH) na barra lateral, com contagens;
  - **medidor de força da senha** no detalhe do item, com a estimativa zxcvbn que o daemon já calcula;
  - **estado da Watchtower no item**: uma faixa no detalhe, "nenhum problema" ou o problema encontrado, com a ação de corrigir;
  - **atalhos visíveis** ao lado das ações de copiar e num rodapé de atalhos.
- A extensão de navegador fica fora desta mudança.

## Capabilities

### New Capabilities

Nenhuma.

### Modified Capabilities

- `desktop-app`: "Segue o tema do Omarchy" passa a cobrir a paleta inteira e o modo claro ou escuro. "Janela principal em três colunas" ganha os filtros de favoritos e categorias com contagens. Entram requisitos novos para a aparência de vidro com recuo para o opaco, a força da senha no detalhe, o estado da Watchtower no item e os atalhos visíveis nas ações.

## Impact

- **Código**: `desktop/src/` inteiro (os 21 arquivos QML, `theme.cpp/h`, `main.cpp`, `backend.cpp/h` e `resources.qrc`), com novos componentes QML, ícones SVG, shaders e fontes. Os `objectName` usados por `desktop/tests/gui/gui_tests.cpp` são mantidos.
- **Daemon**: a resposta de `get` passa a incluir a força estimada da senha (`crates/omapasswd/src/daemon/`), reaproveitando o `strength_memo` da Watchtower.
- **Dependências**: `qt6-shadertools` para compilar os shaders (`qsb`) no build. A fonte Outfit (licença OFL) e os ícones Lucide (licença ISC) vão embutidos no binário, com as licenças no pacote.
- **Pacote**: `pkgbuild/PKGBUILD` ganha `qt6-shadertools` em `makedepends` e as licenças das fontes e dos ícones.
- **Specs**: delta em `desktop-app`.
- **Testes**: `gui_tests` continua passando, e as capturas `OMAPASSWD_SHOTS` servem para comparar com os mockups.
