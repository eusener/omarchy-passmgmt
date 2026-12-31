# Capturas do app ao lado dos mockups

Tarefa 8.3 da change `add-android-app`. Cada linha é uma tela do critério de
sucesso, em claro e escuro, em pt-BR e inglês. As imagens saem do teste
`MockupCapturesTest` (`./gradlew :app:recordRoborazziDebug`) e ficam em
`app/src/test/screenshots/mockup/`; o CI roda `verifyRoborazziDebug`, que
falha se uma tela mudar sem a imagem ser regravada.

Mockups: https://claude.ai/artifact/QtgZbgLMsS5cRaKAoEPqZM (a coluna "Mockup"
dá o nome da página no canvas).

Na coluna "Confere?", marque **confere** ou anote a diferença aceita. As
diferenças que já conheço estão em "Notas".

| Tela | Mockup | Claro pt-BR | Escuro pt-BR | Claro inglês | Escuro inglês | Notas | Confere? |
|---|---|---|---|---|---|---|---|
| `entrar` | Entrar na conta | <img src="../app/src/test/screenshots/mockup/entrar_light_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/entrar_dark_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/entrar_light_en.png" width="160"> | <img src="../app/src/test/screenshots/mockup/entrar_dark_en.png" width="160"> | Textos do app. | **confere** |
| `destravar` | Destravar | <img src="../app/src/test/screenshots/mockup/destravar_light_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/destravar_dark_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/destravar_light_en.png" width="160"> | <img src="../app/src/test/screenshots/mockup/destravar_dark_en.png" width="160"> | Com a digital ligada e o painel dela fechado: o painel é do Android. | **confere** |
| `cofre` | Cofre | <img src="../app/src/test/screenshots/mockup/cofre_light_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/cofre_dark_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/cofre_light_en.png" width="160"> | <img src="../app/src/test/screenshots/mockup/cofre_dark_en.png" width="160"> | Cadeado no lugar da inicial da conta. | **confere** |
| `item` | Item (login) | <img src="../app/src/test/screenshots/mockup/item_light_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/item_dark_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/item_light_en.png" width="160"> | <img src="../app/src/test/screenshots/mockup/item_dark_en.png" width="160"> | Com anexos, que no mockup ficam na edição. | **confere** |
| `edicao` | Novo / editar item | <img src="../app/src/test/screenshots/mockup/edicao_light_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/edicao_dark_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/edicao_light_en.png" width="160"> | <img src="../app/src/test/screenshots/mockup/edicao_dark_en.png" width="160"> | No mockup, o botão "Anexar arquivo" fica na edição. No app, os anexos ficam no detalhe do item (linha seguinte), porque o anexo é enviado na hora e um item novo ainda não existe no servidor. | **confere** |
| `anexos` | Novo / editar item (anexos) | <img src="../app/src/test/screenshots/mockup/anexos_light_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/anexos_dark_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/anexos_light_en.png" width="160"> | <img src="../app/src/test/screenshots/mockup/anexos_dark_en.png" width="160"> | Anexos no detalhe do item: abrir, salvar numa pasta e remover. | **confere** |
| `gerador` | Gerador | <img src="../app/src/test/screenshots/mockup/gerador_light_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/gerador_dark_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/gerador_light_en.png" width="160"> | <img src="../app/src/test/screenshots/mockup/gerador_dark_en.png" width="160"> | Captura no modo "Senha"; a frase fica a um toque. | **confere** |
| `seguranca` | Watchtower | <img src="../app/src/test/screenshots/mockup/seguranca_light_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/seguranca_dark_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/seguranca_light_en.png" width="160"> | <img src="../app/src/test/screenshots/mockup/seguranca_dark_en.png" width="160"> | Com o cartão "Reutilizadas" escolhido. "Ignorados" e o nome "Segurança" são do app. | **confere** |
| `compartilhar` | Compartilhar cofre | <img src="../app/src/test/screenshots/mockup/compartilhar_light_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/compartilhar_dark_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/compartilhar_light_en.png" width="160"> | <img src="../app/src/test/screenshots/mockup/compartilhar_dark_en.png" width="160"> | Textos do app. | **confere** |
| `ajustes` | Ajustes | <img src="../app/src/test/screenshots/mockup/ajustes_light_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/ajustes_dark_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/ajustes_light_en.png" width="160"> | <img src="../app/src/test/screenshots/mockup/ajustes_dark_en.png" width="160"> | Inatividade e área de transferência só existem no app. | **confere** |
| `qr2fa` | Ler QR de 2FA | <img src="../app/src/test/screenshots/mockup/qr2fa_light_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/qr2fa_dark_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/qr2fa_light_en.png" width="160"> | <img src="../app/src/test/screenshots/mockup/qr2fa_dark_en.png" width="160"> | Depois da leitura: a câmera não aparece na captura (o teste a troca por um botão). | **confere** |
| `tablet_cofre` | Tablet | <img src="../app/src/test/screenshots/mockup/tablet_cofre_light_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/tablet_cofre_dark_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/tablet_cofre_light_en.png" width="160"> | <img src="../app/src/test/screenshots/mockup/tablet_cofre_dark_en.png" width="160"> | Lista sem item escolhido, com os filtros. "Novo item" na barra lateral. | **confere** |
| `tablet_item` | Tablet | <img src="../app/src/test/screenshots/mockup/tablet_item_light_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/tablet_item_dark_pt.png" width="160"> | <img src="../app/src/test/screenshots/mockup/tablet_item_light_en.png" width="160"> | <img src="../app/src/test/screenshots/mockup/tablet_item_dark_en.png" width="160"> | Item aberto ao lado da lista. | **confere** |

Fora desta tabela, outras capturas dos testes (fonte em 200%, telas de erro,
celular sem bloqueio de tela) ficam em `app/src/test/screenshots/`.

## Uso no aparelho

Tarefa 7.5 da change `polish-android-visual`. Em 2026-12-30, o usuário usou o
app num Galaxy S20 FE (Android 17), com as cores do aparelho, e respondeu que
funcionou, com um ajuste: no painel da digital, o aviso do sensor sob a tela
cobria o botão "Usar senha mestra". O botão ficou invisível, e uma linha
centralizada diz para tocar no X. O usuário aprovou o painel novo.

Não testado em aparelho: o painel com o leitor de tela ligado e no Android 14
a 16, onde o botão continua visível.
