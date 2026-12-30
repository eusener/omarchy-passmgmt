---
change: add-gpui-desktop
created: 2026-12-30
depends_on: []
---

# Intent: app desktop novo em Rust, em paralelo ao atual

## Pedido original

> vamos fazer um brainstorm sobre migrar a interface desktop para rust com a lib gpui kit ao final se aprovado use o openspec-propose para criar uma change

> vamos criar os mockups interativos sem usar o visual vidro, usando o visual padrao da lib, com suporte a modo claro e escuro , não vamos descartar o client atual, vamos criar o novo em paralelo , o principal objetivo seria facilitar ports para outros sistemas (mac e Windows e outras distros ) no futuro , faz sentido ?

> troca a fonte dos mockups por jetbains mono no mockup do gpui kit

> os icones das credencias , ao inves de serem as Letras, crie uma biblioteca em svg com icones para serem usados de forma automatica relacionados com o contexto da credencial, amplie para o app todo

> simule com 20 as interface

> aprovado, cria a change add-gpui-desktop com o openspec-propose

A aprovação respondeu a: "Você prefere os painéis com 20 px fixos em todos os sistemas, ou seguindo o Hyprland no Omarchy e com 20 px só nos demais?". O recorte apresentado antes foi "só para Linux, com o app Qt mantido, JetBrains Mono, claro e escuro e esta biblioteca de ícones".

Respostas do usuário em 2026-12-30, durante a revisão:

> Bandeja e início com a sessão: "Também no app novo"

> Cantos dos painéis: "20 px fixos (Recomendado)"

## Problema

A interface desktop atual é QML e C++ e foi feita para o Omarchy. Levá-la a macOS, Windows e outras distros exigiria carregar essa integração junto. O resto do client já é Rust.

## Objetivo

Um app desktop em Rust com gpui-kit, utilizável no Linux ao lado do atual, cujas telas não dependam do sistema, para que os ports futuros troquem só a camada de integração.

## Fora de escopo

- Remover, substituir ou redesenhar o app atual (Qt).
- Rodar em macOS ou Windows, e portar o daemon para eles.
- Visual de vidro e cores do tema do Omarchy no app novo.
- Telas e ações que os mockups não desenharam, para as quais o app novo leva ao atual: Integridade, Lixeira, Importar e backup, Wi-Fi, criar e renomear cofres, membros de cofres, anexos, histórico do item, entrada em conta, dispositivos, chaves de segurança e chaves SSH novas.

## Critérios de sucesso

- O usuário instala o app novo sem perder nada do atual, e os dois funcionam na mesma máquina com o mesmo cofre.
- No Omarchy, destravar, buscar, ver, copiar, criar, editar e apagar itens, a Watchtower e as configurações desenhadas funcionam no app novo como nos mockups, em claro e escuro.
- O usuário pode escolher que o app novo cuide do ícone na bandeja, do início com a sessão, do acesso rápido e dos pedidos, e voltar atrás. Nunca há dois ícones.
- O código das telas não tem nada específico de Linux, Hyprland ou Omarchy, e uma verificação automática impede que passe a ter. Provar que o app roda em outro sistema fica para os ports.

## Premissas e restrições

- Os mockups em `mockups/` são a referência visual aprovada; o texto deles vale em pt-BR.
- "Amplie para o app todo" vale para o app novo: ícones por contexto em toda tela que mostra um item, e ícones da mesma família na navegação e nos botões. O app atual continua com as iniciais.
- Quem não entrou em nenhuma conta neste dispositivo faz isso no app atual, uma vez.
- A biblioteca é o gpui-kit, escolhido pelo usuário. Se o protótipo do painel falhar num dos critérios que reprovam, listados no design (D5), o trabalho para e o usuário decide. O usuário aprovou esses limites em 2026-12-30.
- Nada é publicado: o pacote novo é compilado e instalado na máquina, junto com a versão correspondente do omapasswd.
