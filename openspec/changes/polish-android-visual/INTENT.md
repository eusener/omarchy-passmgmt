---
change: polish-android-visual
created: 2026-12-30
depends_on: []
---

# Intent: visual do app Android em camadas, com ícones por contexto

## Pedido original

> crie uma change para atualizar o visual do app mobile

Feito pela skill `mobile-visual:polish` (grade e fontes, hierarquia, imagem de ponta a ponta, camadas e luz ambiente). Respostas do usuário em 2026-12-30:

- Direção: "Cofre em camadas", com a nota "tem o artefato linkado no projeto com as telas".
- Ícones por contexto, como no app gpui: "Sim, nesta change".

Em 2026-12-30, ao ver a primeira versão:

> as telas estao diferentez do artefato

No visual, passa a valer o artefato, inclusive a barra de abas escondida nas telas internas do celular. Depois de comparar as telas lado a lado, o usuário respondeu "ok" e "perfeito".

## Problema

A branch `feat/visual-em-camadas` tem uma primeira versão desse visual, escrita sem compilar. Ela deixou telas pela metade: em Ajustes, faixas lisas tapam o fundo; em Segurança e no Gerador, o conteúdo fica solto sobre a imagem; e o volante do cofre cai atrás da lista. Além disso, todos os logins têm o mesmo ícone de chave, e fica difícil achar um item de relance.

## Objetivo

O app Android fica com a aparência do mockup em todas as telas, no celular e no tablet, e cada item é reconhecido pelo ícone.

## Fora de escopo

- App de iOS: ele não existe no projeto. As telas de iOS do mockup não são implementadas aqui.
- Telas do mockup que o app ainda não tem: preenchimento automático e passkeys.
- Mudar fluxos, textos ou comportamento. Onde o mockup faz isso, vale o app.
- O visual do app desktop atual e do app gpui.
- Trocar a tabela de ícones do app gpui pela do `core`, que fica para depois de as duas branches se juntarem.
- Publicar uma versão nova do app.

## Critérios de sucesso

- O app compila, e os testes, as capturas e o lint passam.
- O usuário compara as capturas novas com o mockup, tela por tela, e marca "confere" ou aceita a diferença.
- Todo texto tem contraste de pelo menos 4,5:1, também sobre a imagem, no claro e no escuro.
- Com a fonte do sistema em 200%, nenhum texto fica cortado ou quebrado no meio da palavra. Títulos e nomes de itens na lista já podem terminar em reticências hoje, e continuam assim.
- Um login do GitHub, um do banco e um do e-mail aparecem com ícones diferentes na lista, no detalhe, em Segurança e na Lixeira.

## Premissas e restrições

- Os nomes das abas crescem só até 130%, como nas barras do próprio Android; acima disso não caberiam inteiros. É um limite assumido aqui, sem perguntar ao usuário.
- Referência visual: https://claude.ai/artifact/QtgZbgLMsS5cRaKAoEPqZM, já citado em `mobile/android/docs/mockups.md`. As telas usadas estão copiadas em `mockups/`, e `telas.md` diz o que cada uma deve ter.
- "App mobile" é o app Android, em Jetpack Compose, para Android 14 ou mais novo.
- As cores continuam vindo do Material You do aparelho; a paleta verde do mockup é o fallback e a das capturas.
- O usuário já autorizou instalar na máquina as ferramentas para desenvolver em Android. Falta o SDK; o `adb` e o Java já existem.
- O trabalho continua na branch `feat/visual-em-camadas`, que não foi enviada ao GitHub. O envio depende de autorização.
- A capability `android-app` nasce na change `add-android-app`, ainda ativa. Esta change só acrescenta requisitos e pode ser feita antes de ela ser arquivada, como fez a `fix-android-delete-sync-and-overlaps`.
