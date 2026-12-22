# Design

## Context

Ver `proposal.md` (Why). O que a análise de 2026-12-22 encontrou:

- `VaultStore::trash_item` manda para a fila o mesmo envelope cifrado que já estava no item, só com `deleted: true`.
- Quem recebe chama `apply_remote` (`crates/core/src/sync.rs`). A primeira comparação trata "envelope igual ao local" como a própria alteração voltando do servidor: atualiza a base e sai, sem olhar `entry.deleted`. A exclusão se perde, e o cursor do log já avançou: nenhum sync futuro a traz de volta.
- Um teste temporário com servidor real (desktop do `core` e `Client` do FFI) falhou nesse ponto com o app aberto e a rede boa. Nenhum teste do repositório apagava um item num lado e olhava o outro.
- O cache guarda todas as entradas do log de itens recebidas (`append_log`, tabela `logs`), inclusive as exclusões ignoradas.
- `ItemViewModel.load` ignora o erro de `getItem` quando já há um item na tela.
- `LockedScreen` chama `autoPrompt` ao abrir, e o painel do `BiometricPrompt` sobe por cima do formulário. O app não controla a posição nem a altura do painel.
- O `ExtendedFloatingActionButton` de `VaultScreen` não considera o teclado. A janela é de ponta a ponta (`enableEdgeToEdge`), então o Android não redimensiona o conteúdo.

## Goals / Non-Goals

**Goals:**
- Corrigir no `core`, uma vez, para desktop e celular.
- Recuperar as exclusões perdidas sem rede extra e sem escrever no log compartilhado.

**Non-Goals:**
- Mudar o protocolo, o servidor ou as regras de merge.
- Rever as margens de todas as telas.

## Decisions

### D1. Aplicar a exclusão quando o envelope é igual
No ramo de envelope igual de `apply_remote`, depois de atualizar a base: se `entry.deleted`, o item local não está apagado e não há alteração local na fila, gravar o item com `deleted_at = entry.timestamp` e `rev` da entrada. Nos outros casos, o ramo continua como hoje.

Não basta trocar a condição por "envelope igual e mesmo estado de exclusão". Quando um item é salvo, a resposta se perde e o usuário o apaga em seguida, a primeira entrada volta do servidor com o mesmo envelope e `deleted: false`. Ela cairia no merge, que tiraria da fila a exclusão feita aqui.

Por que os aparelhos convergem quando há algo na fila:

- **Exclusão na fila aqui e no outro lado:** os dois já estão apagados. A daqui é enviada em cima da outra. As datas mostradas podem diferir em cada aparelho, sem efeito.
- **Edição ou restauração na fila:** `seal_item` cifra de novo, então o envelope é outro e o caso não passa por este ramo. Ele já funciona: a entrada apagada não entra no merge, e a alteração local é enviada depois e vence.

Quando a exclusão e a restauração chegam no mesmo download, o item é marcado como apagado e desmarcado logo depois, dentro do mesmo sync. O app só relê a lista e o detalhe quando o sync termina, então nada disso aparece na tela.

Mover um item entre cofres também enfileira a exclusão com o envelope antigo (`move_item`), então o item hoje fica nos dois cofres dos outros aparelhos. A mesma correção resolve. Hoje nenhum programa chama `move_item`: mover entre cofres existe só no núcleo, e o caso fica coberto para quando houver uma tela para isso.

Alternativa descartada: cifrar de novo em `trash_item`, para o envelope mudar. Resolveria sem atualizar quem recebe, mas cada exclusão criaria uma versão repetida no histórico do item, e não recuperaria as exclusões já perdidas.

### D2. Recuperar pelo log local, com um marcador por cofre
`meta["deletes_checked:<cofre>"]` guarda até que `seq` do log de itens as exclusões já foram conferidas; ausente vale zero. Em `sync_vault`, depois que `pull_items` termina sem erro e antes do envio:

1. Ler do cache as entradas do log com `seq` maior que o marcador e ficar com a última de cada item.
2. Se ela é `deleted`, o item existe, não está apagado e não tem nada na fila, gravar `deleted_at = entry.timestamp`, mantendo o envelope.
3. Avançar o marcador até a cabeça do log, na mesma transação dos itens.

- **Depois do download:** uma restauração ainda não baixada já está no log quando a conferência roda, então o item nunca passa pela Lixeira.
- **Marcador por `seq`, e não "já feito":** cobre a volta à versão antiga, que avança o log sem mexer no marcador, e um processo morto entre gravar o log e aplicar a exclusão. Nos syncs seguintes só as entradas novas são lidas.
- **Cofre congelado:** não passa por `sync_vault`, e seu marcador fica parado até ele voltar.
- **O log é confiável:** o que é baixado e o que este aparelho envia são gravados com o `seq` definitivo, depois de verificados. Entrada sem confirmação não entra. Um aparelho instalado depois de uma limpeza do log começa do checkpoint e já aplica o estado atual; nele não há exclusão perdida anterior.
- **Entrada ilegível:** é pulada, com registro. Não se espera nenhuma: o próprio app as gravou.

Nada vai para a fila. A Lixeira não apaga itens sozinha hoje: `purge_expired_trash` existe, mas nenhum programa a chama. Por isso um item com data antiga pode ser restaurado. Quem for ligar essa limpeza precisa considerar os itens recuperados aqui.

Alternativa descartada: zerar o cursor e baixar tudo de novo. Usa rede, e o servidor pode já ter limpado entradas antigas.

### D3. Detalhe de item que sumiu
O FFI já devolve um erro próprio quando o item não existe ou está na Lixeira. `ItemViewModel.load`, ao receber esse erro com um item na tela, limpa o item e marca `gone`; a tela volta para a lista (ou esvazia o painel no tablet) e mostra o aviso. Outros erros continuam sem apagar a tela. Se a exclusão foi feita nesta mesma tela, o aviso "Desfazer" existente é o único que aparece.

Enquanto a edição está aberta, o detalhe por baixo não navega: guarda o `gone` e só o trata quando volta a ser a tela da frente. Se o usuário cancela a edição, o detalhe então fecha com o aviso. Se salva, o detalhe recarrega o item e `gone` é limpo. No tablet vale o mesmo para o painel.

`EditScreen` não recarrega sozinha, mas salvar um item que foi para a Lixeira hoje falha: o `save_item` do FFI lê o item guardado com `get_item`, que recusa itens apagados. Ele passa a usar também a versão da Lixeira como base, porque dela vêm os campos que o Kotlin não recebe. Gravar tira o item da Lixeira (`VaultStore::save_item` grava `deleted_at` nulo), como na edição concorrente, e a tela avisa que ele tinha sido apagado. Não havia pedido do usuário para isso: é a consequência de não perder o que foi digitado. Se o item não existe mais no cofre (movido para outro), o erro aparece na própria `EditScreen`, que já fica aberta com o conteúdo quando salvar falha. O `get` do FFI também passa a devolver `NotFound` só para item inexistente ou apagado: hoje uma falha ao decifrar vira o mesmo erro, e fecharia a tela com um aviso falso.

### D4. Estado "pedindo a biometria"
`LockedViewModel` ganha `prompting`, verdadeiro desde a criação quando a biometria está disponível, para o formulário não piscar antes do painel. Fica falso quando o pedido termina sem destravar (cancelar, usar senha, erro, chave invalidada). `LockedScreen` só compõe o campo, os botões e as notas com `prompting` falso. Depois da digital aceita, o cadeado dá lugar ao indicador de progresso até o cofre abrir.

O pedido automático continua acontecendo uma vez por tela. Se a `Activity` não está disponível ou o pedido não pode abrir, `prompting` fica falso: o usuário nunca fica sem um jeito de destravar.

Alternativa descartada: mover o formulário para cima. A altura do painel muda por aparelho, tamanho de fonte e orientação.

### D5. Botão acima do teclado
O botão desconta da altura do teclado a distância entre a base do conteúdo e a base da janela (`Modifier.aboveKeyboard()`, em `ui/components/Keyboard.kt`), e não usa `imePadding()`: o conteúdo já termina acima da barra de abas, e `imePadding()` somaria a altura da barra, deixando o botão alto demais.

O aviso (`SnackbarHost`, em `MainScaffold`) não precisou mudar: ele é posicionado na janela inteira, e o `safeDrawingPadding()` que já usa inclui o teclado. O teste instrumentado confere os dois.

Alternativa descartada: `Modifier.fitInside(WindowInsetsRulers.Ime.current)`. A API existe na versão do Compose do projeto, mas nos testes de tela, sem teclado, o aviso saiu deslocado e cortado.

## Risks / Trade-offs

- [Um aparelho desatualizado continua mostrando itens apagados] → As notas da versão pedem para atualizar todos. O aparelho antigo não desfaz a exclusão sozinho, mas editar nele um item já apagado o traz de volta em todos, porque a edição vence. Não exigimos versão mínima: bloquearia o cofre por um caso raro.
- [Um item apagado há muito tempo some de repente do celular] → É o efeito esperado. Ele fica na Lixeira, de onde pode ser restaurado.
- [Com fonte grande, o painel pode chegar ao cadeado] → Ele é decorativo; o título e o motivo ficam acima dele. Conferir no aparelho com a fonte no máximo. Em paisagem não há garantia (ver INTENT).

- [O cursor do log é gravado antes de as entradas serem aplicadas; se o app morrer nesse intervalo, uma edição ou restauração recebida pode se perder] → Já é assim hoje, foi visto lendo o código e não foi reproduzido. O marcador da D2 recupera só exclusões. Fica fora desta change, para uma correção própria.

## Migration Plan

1. Publicar uma versão com o pacote do desktop e o APK.
2. Atualizar os aparelhos em qualquer ordem. A recuperação roda no primeiro sync de cada um.

**Volta:** a versão anterior abre o mesmo cache, porque o esquema não muda. Ela volta a ignorar exclusões novas, que são recuperadas na próxima atualização (D2).
