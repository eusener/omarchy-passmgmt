# Tasks

Os testes Rust que falam com o servidor precisam do PostgreSQL de teste na porta 55432 (`podman start omapasswd-test-pg`).

## 1. Exclusão no sync

- [x] 1.1 Criar em `crates/ffi/tests/sync.rs` o teste de exclusão entre o desktop do `core` e o celular: com o app aberto, com o app travado, restaurar nos dois sentidos, edição concorrente, os dois apagando sem rede, e mover entre cofres. O caso com o app aberto usa o laço de sync real e o canal de avisos, com limite de 10 segundos. Verificar: antes da 1.2 falham os casos com o app aberto, com o app travado e o de mover, no ponto em que o item deveria sumir. O caso de restaurar também para nesse ponto, porque confere antes que o item sumiu. Edição concorrente e os dois apagando já passam e servem de proteção.
- [x] 1.2 Aplicar a D1 em `apply_remote`. Verificar: o teste da 1.1 passa, e a nota aparece em `trash()` do celular.
- [x] 1.3 Testar a resposta perdida no `core`: item salvo e entregue ao servidor sem a confirmação chegar, apagado em seguida, e depois sync. Verificar: o item continua apagado nesse aparelho e fica apagado no outro; o teste falha se a condição da D1 for trocada pela versão descartada nela.
- [x] 1.4 Implementar a D2 (recuperação pelo log). O estado da versão antiga é montado num sync real, desfazendo no cache o que ela não fazia: `items.deleted_at` nulo, base e log como estão, e marcador ausente. Verificar: a nota vai para a Lixeira com a data da exclusão; item restaurado depois, restauração ainda não baixada, item editado depois e item com alteração na fila ficam, sem passar pela Lixeira; a fila não cresce; um sync que falha no download não avança o marcador; um cofre congelado não muda nem avança; apagar o marcador só até um `seq` anterior (volta de versão) recupera o que veio depois; e uma entrada ilegível não impede as outras.
- [x] 1.5 Ajustar `save_item` e `get` em `crates/ffi/src/items.rs` (D3). Verificar em `crates/ffi/tests/items.rs`: salvar um login e uma nota que estão na Lixeira os traz de volta com os dados editados e com os campos que o Kotlin não vê, a alteração entra na fila e o item volta à lista do desktop depois do sync; um item que saiu do cofre devolve `NotFound`; e uma falha ao decifrar não devolve `NotFound`.

## 2. Telas do Android

- [x] 2.1 Aplicar a D3 em `ItemViewModel`, `ItemScreen` e no painel do tablet, com o texto do aviso em pt-BR e inglês. Verificar, com o cliente falso: o detalhe fecha e avisa; o tablet esvazia o painel; apagar pela própria tela mostra só "Desfazer"; um erro de outro tipo não fecha a tela; salvar uma edição de item apagado o traz de volta com o aviso; e salvar um item que saiu do cofre mostra o erro e mantém o texto, também depois de girar a tela. Com a edição aberta, a exclusão não fecha nada; cancelar volta ao detalhe, que então fecha com o aviso, no celular e no tablet.
- [x] 2.2 Aplicar a D4 em `LockedViewModel` e `LockedScreen`. Verificar em `UnlockTest`: durante o pedido estão na tela o título, o motivo com a conta e o cadeado, e não existem o campo de senha nem os botões; "Usar biometria" depois de cancelar os esconde de novo; sem `Activity` disponível eles aparecem; o progresso aparece depois da digital aceita; cancelar, usar senha, erro e chave invalidada os trazem de volta; sem biometria disponível eles aparecem desde o começo; e o pedido automático ocorre uma vez.
- [x] 2.3 Aplicar a D5 ao botão e ao aviso de `VaultScreen` e `MainScaffold`. Verificar com um teste instrumentado que abre o teclado na busca, no emulador da API 34: a base do botão fica acima do topo do teclado, a menos de 32 dp dele, e o botão não cobre o campo de busca; com o teclado fechado, ele volta à posição de antes; e um aviso mostrado com o teclado aberto fica acima dele.
- [x] 2.4 Atualizar as capturas de "Cofre travado", com a captura do estado pedindo a biometria em claro e escuro. Verificar: `verifyRoborazziDebug` passa, e só as capturas dessa tela mudaram.

## 3. Verificação final

- [x] 3.1 Rodar `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `desktop/bin/test` e, em `mobile/android`, `./gradlew :app:testDebugUnitTest :app:verifyRoborazziDebug :app:lintDebug :app:connectedDebugAndroidTest`. Verificar: tudo passa.
- [x] 3.2 Preparar o APK e o pacote do desktop desta versão, com as notas pedindo para atualizar todos os aparelhos. A versão nova só é criada e publicada quando o usuário pedir. Verificar: os dois instalam por cima da versão atual.
- [ ] 3.3 **(usuário, com o agente)** No Galaxy S20 FE, com o APK novo por cima do atual e o desktop atualizado: a nota que tinha ficado para trás some depois do sync (instalar por cima, sem limpar os dados; se ela não existir mais, apagar outra no desktop com o app antigo ainda no celular, conferir que ela ficou, e só então atualizar); uma nota apagada no desktop some do celular aberto em até 10 segundos; o painel da digital não cobre texto, também com a fonte do sistema no máximo; e "Novo item" fica acima do teclado do Samsung. Verificar: resultado de cada item anotado no fim do `REVIEW.md` desta change, na seção "Verificação no aparelho".

## Workflow follow-up

- Arquivar com `openspec-archive-change`. Se a `add-android-app` ainda estiver ativa, arquivá-la depois preserva os requisitos desta em `openspec/specs/android-app/spec.md`.
