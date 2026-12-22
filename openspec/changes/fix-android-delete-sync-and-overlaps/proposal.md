# Proposal

## Why

Um item apagado num aparelho nunca some dos outros: o sync ignora a exclusão. Um segredo que o usuário acha que apagou continua à vista. No celular, o painel da digital cobre a tela de destravar, e o teclado cobre o botão de criar item.

## What Changes

- O sync passa a aplicar a exclusão recebida de outro aparelho: o item sai da lista e vai para a Lixeira.
- As exclusões perdidas nas versões anteriores são recuperadas do registro que o aparelho já guarda, no primeiro sync depois da atualização.
- No Android, o detalhe de um item apagado em outro aparelho fecha com um aviso, em vez de continuar mostrando o item. Quem estava editando não perde o que digitou: salvar traz o item de volta da Lixeira.
- Em "Cofre travado", enquanto a digital é pedida, a tela mostra só o título, o motivo e o cadeado no alto. O campo de senha e os botões aparecem quando o pedido termina sem destravar.
- O botão "Novo item" do cofre sobe com o teclado.

## Capabilities

### New Capabilities

Nenhuma.

### Modified Capabilities

- `sync`: requisito novo para a exclusão de itens entre dispositivos e para a recuperação das exclusões perdidas.
- `android-app`: requisitos novos para o item apagado em outro aparelho, o pedido de biometria e o teclado. A capability nasce na change `add-android-app`, ainda não arquivada.

## Impact

- `crates/core/src/sync.rs` e `crates/core/src/vault/cache.rs`: usados pelo desktop e pelo celular. Protocolo, servidor e formato do cache não mudam.
- `mobile/android`: `LockedScreen`, `LockedViewModel`, `VaultScreen`, `ItemViewModel`, `ItemScreen`, textos em pt-BR e inglês e capturas.
- Desktop e celular precisam ser atualizados.
