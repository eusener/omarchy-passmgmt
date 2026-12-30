# Telas: o que cada uma deve ter

Lista fechada das telas desta change. As medidas vêm do código do mockup, copiado em `mockups/` (versão de 2026-12-30 do canvas citado no `INTENT.md`). Os arquivos servem para ler medidas e cores; para ver as telas desenhadas, abra o canvas. Onde a coluna "Vale o app" tem texto, a diferença é intencional.

"Força" é a do fundo (D4). Os nomes de captura ficam em `mobile/android/app/src/test/screenshots/`; **nova** é a que precisa ser criada.

Variantes: as de `mockup/` saem em claro e escuro, em pt-BR e inglês, como hoje. As outras novas saem em claro e escuro, em inglês, com os sufixos `_light` e `_dark`. As que já existem mantêm as variantes atuais; `locked*` e `settings_*` são os arquivos com esse começo que já estão na pasta.

| Tela | Mockup | Força | Deve ter | Vale o app | Capturas |
|---|---|---|---|---|---|
| Entrada (todos os passos) | `Onboarding` | 1,0 | Título 32; botões de 56 dp; um só preenchido, com brilho; dados e impressão digital num cartão | Textos, ordem dos passos e botão tonal do Emergency Kit | `mockup/entrar`, `welcome`, `pair_confirm`, `fingerprint`, `new_account_kit` |
| Sem bloqueio de tela, bloqueio removido, aparelho revogado | não há | 1,0 | Como a entrada, com 560 dp de largura máxima | — | `no_screen_lock`, `screen_lock_removed`, **nova** `revoked` |
| Cofre travado | `Unlock` | 1,0 | Cadeado de 96; campo preenchido; "Destravar" com brilho; biometria em contorno | O painel da digital é do Android | `mockup/destravar`, `locked*` |
| Cofre | `Main` | 0,4 | Título 32; busca de 56 em `cardLayer`; filtros de 32 com canto 8; lista num cartão de canto 24; "Novo item" em `primary` | Cadeado no lugar do avatar | `mockup/cofre`, `vault`, `vault_offline`, **nova** `vault_empty` |
| Folha "Novo item" | `Main` | — | Quadro de 56 com canto 16 e ícone do Lucide; quatro colunas, duas com fonte acima de 130% | Alça de 48 dp | **nova** `new_item` |
| Item | `Item` | 0,7 | Ícone de 64 com canto 16; título 32; campos em cartões de canto 24; aviso com canto 24 | Aviso no alto; anexos nesta tela; barra no 2FA em vez do anel; canto do ícone de 16, da escala, em vez de 20 | `mockup/item`, `mockup/anexos`, `item_login`, `item_wifi` |
| Edição | `Edit` | 0,4 | Título 32 abaixo da barra; campos preenchidos de 56; "Salvar" preenchido na barra | Anexos no detalhe | `mockup/edicao`, `edit_login`, **nova** `edit_error` |
| Gerador | `Generator` | 0,7 | Senha 24 num cartão de canto 28; "Copiar" preenchido; tamanho e opções num grupo | "Salvar como login" em contorno | `mockup/gerador`, `generator_phrase` |
| Segurança | `Watchtower` | 0,7 | "Vazadas" na largura toda, com 112 de altura; os outros em pares, com 96; achados num grupo, com o ícone do item | Nome "Segurança", cartão "Ignorados" e menu de cada achado | `mockup/seguranca`, `security_reused`, **nova** `security_breach_off` |
| Ajustes | `Settings` | 0,4 | Conta num cartão de canto 28; cada seção num grupo de canto 24, com linhas de 72 | "Sincronizar agora" com texto | `mockup/ajustes`, `settings_*` |
| Lixeira, aparelhos, Emergency Kit, integridade, sair da conta | não há | 0,4 | Título 32; linhas em grupos, como em Ajustes | — | `integrity_fork`, **novas** `trash`, `devices`, `kit`, `sign_out` |
| Compartilhar e convites | `Share` | 0,4 | Convite num cartão de canto 28; membros num grupo; inicial da pessoa num círculo | Campos e textos | `mockup/compartilhar`, `share_invited`, **nova** `invites` |
| Ler QR | `Scan2fa` | 0,4 | Câmera com canto 28; dados lidos num cartão | — | `mockup/qr2fa`, `qr_camera_denied` |
| Tablet, lista e detalhe | `Tablet` | 0,4 | Barra lateral; detalhe num painel de canto 28 em `surfaceContainer` | "Novo item" sobre a lista | `mockup/tablet_cofre`, `mockup/tablet_item`, **novas** `mockup/tablet_ajustes`, `mockup/tablet_seguranca`, `mockup/tablet_gerador` |

**Fora das telas próprias:** o painel da digital, o seletor de arquivos e o teclado são do Android. Menus, diálogos, folhas e avisos curtos continuam nas superfícies padrão do Material, sem a imagem por dentro.

**Estados:** carregando e erro mostram o texto no mesmo lugar de hoje. A lista vazia mostra a mensagem num cartão.
