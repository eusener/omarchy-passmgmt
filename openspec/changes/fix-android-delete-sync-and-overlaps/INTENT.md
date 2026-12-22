---
change: fix-android-delete-sync-and-overlaps
created: 2026-12-22
depends_on: []
issues: []
alerts: []
---

# Intent: exclusão que sincroniza e telas do Android sem sobreposição

## Pedido original

> sobre o app android ajuste alguns ppontos:
> - a tela que pede a biometria fica sobrepondo textos da interface
> - o botao de adicionar fica por baixo do teclado
> - apaguei uma nota no desktop e não sincronizou no mobile
> - o app não autocompleta as senhas nem oferece os passkey para auto fill
> - o chrome nao le as passkey
>
> analise e me entreviste para clarificar as duvidas, crie uma change separada para isso

Entrevista de 2026-12-22: os três primeiros pontos ficam nesta change; os dois últimos ficam na `add-android-autofill-passkeys`. A sobreposição da biometria acontece na tela "Cofre travado". Enquanto a digital é pedida, a tela mostra só o título e o cadeado no alto; o campo de senha e os botões aparecem se o usuário cancelar ou escolher a senha.

## Problema

Quem usa o cofre em dois aparelhos apaga um item num deles e continua vendo-o no outro. No celular, o painel da digital cobre o campo de senha e os botões, e o botão "Novo item" some atrás do teclado durante a busca.

## Objetivo

Um item apagado num aparelho some dos outros, e nada da interface do celular fica coberto pelo painel da digital ou pelo teclado.

## Fora de escopo

- Preenchimento automático e passkeys no Android (`add-android-autofill-passkeys`).
- Sincronizar com o app fechado ou em segundo plano.
- Mudar o que acontece quando um aparelho edita e outro apaga o mesmo item ao mesmo tempo: a edição continua ganhando.
- O que o desktop mostra quando o item aberto nele é apagado em outro aparelho.
- Mudar o visual do painel da digital, que é do Android.

## Critérios de sucesso

- Uma nota apagada no desktop some do celular aberto em até 10 segundos, e vai para a Lixeira dele.
- As exclusões que já tinham se perdido se corrigem sozinhas depois da atualização, sem ação do usuário.
- Com o celular em pé e a digital sendo pedida em "Cofre travado", nenhum campo, botão ou texto fica atrás do painel.
- Com o teclado aberto na busca, "Novo item" fica visível e tocável.

## Premissas e restrições

- A causa da exclusão perdida foi reproduzida em 2026-12-22 num teste com servidor real e confirmada: está no `core`, e atinge qualquer par de aparelhos, inclusive dois desktops.
- "O botão de adicionar" é o "Novo item" da tela do cofre: é o único botão flutuante do app, e a única tela com campo de texto que não desvia dele do teclado.
- A correção é de quem recebe: cada aparelho precisa da versão nova para passar a ver as exclusões.
- Com o app aberto, o celular já ouve os avisos do servidor e sincroniza menos de um segundo depois deles. O prazo de 10 segundos não pede mecanismo novo, só um teste. Sem o canal de avisos (proxy que o derruba), vale o intervalo existente de 5 minutos.
- Com o celular deitado, o painel da digital pode cobrir a tela quase toda, e o app não controla isso. O formulário continua escondido durante o pedido.
- O aparelho de teste do usuário é um Galaxy S20 FE.
- A capability `android-app` ainda está na change ativa `add-android-app`, já implementada quase toda. Esta change só acrescenta requisitos a ela e pode ser implementada antes de a outra ser arquivada.
