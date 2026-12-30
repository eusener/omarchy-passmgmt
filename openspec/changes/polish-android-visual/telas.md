# Telas: o que cada uma deve ter

Lista fechada das telas desta change. As medidas vêm do código do mockup, copiado em `mockups/` (versão de 2026-12-30 do canvas citado no `INTENT.md`). Os arquivos servem para ler medidas e cores; para ver as telas desenhadas, abra o canvas. Onde a coluna "Vale o app" tem texto, a diferença é intencional.

"Força" é o nome do `Relief` do fundo (D4). Os nomes de captura ficam em `mobile/android/app/src/test/screenshots/`; **nova** é a que precisa ser criada.

Variantes: as de `mockup/` saem em claro e escuro, em pt-BR e inglês, como hoje. As outras novas saem em claro e escuro, em inglês, com os sufixos `_light` e `_dark`. As que já existem mantêm as variantes atuais; `locked*` e `settings_*` são os arquivos com esse começo que já estão na pasta.

| Tela | Mockup | Força | Deve ter | Vale o app | Capturas |
|---|---|---|---|---|---|
| Entrada (todos os passos) | `Onboarding` | `ENTRY` | Selo de 96 e título 40 na chegada, 32 nos passos; botões de 56 dp no rodapé; um só preenchido, com brilho; dados e impressão digital num cartão | Textos e ordem dos passos | `mockup/entrar`, `welcome`, `pair_confirm`, `fingerprint`, `new_account_kit` |
| Sem bloqueio de tela, bloqueio removido, aparelho revogado | não há | `ENTRY` | Como a entrada, com 560 dp de largura máxima | — | `no_screen_lock`, `screen_lock_removed`, **nova** `revoked` |
| Cofre travado | `Unlock` | `LOCKED` | Selo de 96 sobre o volante; campo preenchido; "Destravar" com brilho; biometria em contorno | O painel da digital é do Android | `mockup/destravar`, `locked*` |
| Cofre | `Main` | `REST` | Título 32; busca de 56 em `cardLayer`; filtros de 32 com canto 8; lista num cartão de canto 24; "Novo item" em `primary` | Cadeado no lugar do avatar | `mockup/cofre`, `vault`, `vault_offline`, **nova** `vault_empty` |
| Folha "Novo item" | `Main` | — | Quadro de 56 com canto 16 e ícone do Lucide; quatro colunas, duas com fonte acima de 130% | Alça de 48 dp | **nova** `new_item` |
| Item | `Item` | `FOCUS` | Ícone de 64 com canto 16; título 32; campos em cartões de canto 24; anel no 2FA; aviso depois dos campos; sem a barra de abas | Anexos nesta tela; canto do ícone de 16, da escala, em vez de 20 | `mockup/item`, `mockup/anexos`, `item_login`, `item_wifi` |
| Edição | `Edit` | `REST` | Título 32 abaixo da barra; rótulo acima de cada campo preenchido de 56; gerar senha dentro do campo; "Salvar" preenchido na barra | Anexos no detalhe; campo do segredo 2FA | `mockup/edicao`, `edit_login`, **nova** `edit_error` |
| Gerador | `Generator` | `FOCUS` | Senha 24 num cartão de canto 28; "Copiar" preenchido; tamanho e opções num grupo | "Salvar como login" em contorno | `mockup/gerador`, `generator_phrase` |
| Segurança | `Watchtower` | `FOCUS` | "Vazadas" na largura toda, com 112 de altura; os outros três lado a lado, com 96; achados num grupo, com o ícone do item | Nome "Segurança", cartão "Ignorados" e menu de cada achado | `mockup/seguranca`, `security_reused`, **nova** `security_breach_off` |
| Ajustes | `Settings` | `REST` | Conta num cartão de canto 28, com sincronizar em ícone; cada seção num grupo de canto 24, com linhas de 72; "Sair" em `errorContainer` | Inatividade e área de transferência | `mockup/ajustes`, `settings_*` |
| Lixeira, aparelhos, Emergency Kit, integridade, sair da conta | não há | `REST` | Título 32; linhas em grupos, como em Ajustes | — | `integrity_fork`, **novas** `trash`, `devices`, `kit`, `sign_out` |
| Compartilhar e convites | `Share` | `REST` | Convite num cartão de canto 28; membros num grupo; inicial da pessoa num círculo | Campos e textos | `mockup/compartilhar`, `share_invited`, **nova** `invites` |
| Ler QR | `Scan2fa` | `REST` | Câmera com canto 28; dados lidos num cartão | — | `mockup/qr2fa`, `qr_camera_denied` |
| Tablet, lista e detalhe | `Tablet` | `WIDE` | Barra lateral com "Novo item"; lista solta sobre o fundo; detalhe num painel de canto 28 em `surfaceContainer` | Filtros na lista | `mockup/tablet_cofre`, `mockup/tablet_item`, **novas** `mockup/tablet_ajustes`, `mockup/tablet_seguranca`, `mockup/tablet_gerador` |

**Fora das telas próprias:** o painel da digital, o seletor de arquivos e o teclado são do Android. Menus, diálogos, folhas e avisos curtos continuam nas superfícies padrão do Material, sem a imagem por dentro.

**Estados:** carregando e erro mostram o texto no mesmo lugar de hoje. A lista vazia mostra a mensagem num cartão.
