# Proposal

## Why

O visual em camadas do Android foi escrito sem compilar e ficou pela metade: partes das telas tapam o fundo, outras ficam soltas sobre ele, e nada disso foi visto rodando. E, como todos os logins têm o mesmo ícone, a lista não ajuda a achar um item de relance.

## What Changes

- O que já está na branch passa a compilar e a ser conferido por testes e capturas.
- O cofre ao fundo ganha o enquadramento do mockup, e uma força para cada tipo de tela: forte na entrada e no travado, médio em telas de leitura, fraco em listas e formulários.
- Ajustes, Segurança, Gerador, edição, compartilhar, Lixeira, aparelhos, Emergency Kit, integridade e sair da conta passam a ter o conteúdo em cartões sobre o fundo, sem faixas lisas nem texto denso direto na imagem.
- Cada tela destaca uma coisa só: "Novo item" no cofre, as senhas vazadas em Segurança, a senha gerada no Gerador. `telas.md` traz a lista completa.
- Títulos, espaçamentos e cantos seguem uma escala única, conferida por um teste. Senhas e códigos usam a Roboto Mono que o app já embute, e não a fonte mono do sistema.
- No celular, a barra de abas só aparece nas quatro telas principais, como no mockup.
- Correções achadas no caminho: voltar depois de criar um item não fazia nada, e voltar para a aba do cofre abria o teclado.
- Em telas largas, formulários e textos têm largura limitada, e o detalhe do item fica num painel próprio.
- Com a fonte do sistema em 200%, os nomes das abas não quebram mais no meio da palavra.
- Cada item aparece com um ícone e uma cor escolhidos pelo título e pelo site, com as mesmas regras do app gpui (em `icones.md`) e sem consultar a rede.

## Capabilities

### New Capabilities

Nenhuma.

### Modified Capabilities

- `android-app`: requisitos novos para o fundo, as camadas, o destaque de cada tela, a largura em telas grandes, a fonte grande, a fonte de segredos e os ícones por contexto. A capability nasce na change `add-android-app`, ainda não arquivada.

## Impact

- `mobile/android`: tema, componentes, todas as telas, capturas e `docs/mockups.md`. Sem dependência nova.
- `crates/core`: módulo novo com as regras de ícones, sem mudar formato, protocolo ou servidor.
- `crates/ffi`: o resumo do item ganha o ícone, e uma função devolve o ícone para o detalhe.
- Ícones do Lucide (licença ISC) convertidos para o Android, com o aviso de licença.
- Tarefas 8.2 e 8.3 da change `add-android-app`: as capturas que o usuário ainda ia julgar são trocadas pelas novas.
