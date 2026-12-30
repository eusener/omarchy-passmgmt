# App desktop novo do omapasswd

Um segundo app desktop, em Rust com [gpui-kit](https://crates.io/crates/gpui-kit), feito para chegar a outros sistemas. Por enquanto ele roda só no Linux, ao lado do app atual (`desktop/`, em Qt), que continua sendo o principal. Os dois usam o mesmo serviço local e o mesmo cofre, inclusive abertos ao mesmo tempo.

## Instalar

Você precisa do Arch ou do Omarchy, do Rust pelo [rustup](https://rustup.rs), do Node e do grupo `base-devel`. O rustup baixa sozinho a versão do Rust que este app pede.

```sh
bin/install-next
```

O comando compila dois pacotes deste código, `omapasswd` e `omapasswd-desktop-next`, e só depois os instala. **Ele troca o omapasswd que você tem instalado e reinicia o serviço, então o cofre trava**; por isso pergunta antes. Como no `bin/install`, a compilação sobe a versão e cria um commit e uma tag no repositório local.

Se o omapasswd já estava aberto ou na bandeja, saia dele e abra de novo. O app novo aparece no lançador como **Omapasswd (novo)**.

## Usar no segundo plano

O ícone na bandeja, o início com a sessão, o acesso rápido e os pedidos de outros programas ficam com um app por vez. O padrão é o atual. Para passar ao novo, abra **Configurações › App do segundo plano** nele e escolha **Este**.

Para voltar ao atual, escolha **Atual** no mesmo lugar. Se o app novo não abrir:

```sh
omapasswd-next --use-current
```

Se o app novo falhar ao mostrar um painel ou o ícone, o atual assume sozinho.

## Remover

```sh
sudo pacman -R omapasswd-desktop-next
```

O app atual, o serviço, o cofre e as configurações ficam como estavam. Se o novo cuidava do segundo plano, o atual volta a atender os pedidos na hora, e o ícone dele volta na próxima sessão.

## O que ainda fica no app atual

O app novo tem um botão que abre o atual para:

- integridade, lixeira, importar e backup, e redes Wi-Fi salvas no sistema;
- criar e renomear cofres, e os membros deles;
- anexos, códigos de recuperação e histórico do item;
- entrar numa conta, dispositivos e chaves de segurança;
- criar chaves SSH.

## Limites conhecidos

- **Só Linux.** O código que depende do sistema está em `crates/platform`; macOS e Windows ainda não têm o seu.
- **Painel que desce da barra só no Hyprland.** Nos outros ambientes, os pedidos abrem numa janela no centro. Compositores que encaixam as janelas lado a lado não a deixam flutuar.
- **X11:** copiar não funciona, porque o serviço só usa o `wl-copy`. Sem um compositor, os painéis ficam com a barra de título e cantos pretos.
- **Placa de vídeo:** o app desenha com Vulkan ou OpenGL. Sem nenhum dos dois, ele sai com erro.
- **Leitor de tela:** os controles têm nome e função, mas não houve teste com o Orca.
- **Fora das releases:** o pacote só existe para quem compila.

## Desenvolver

Este diretório é um workspace próprio, com `Cargo.lock` e versão do Rust próprios, para o servidor, o app Android e o app atual compilarem sem o gpui.

| Crate | O que tem |
|---|---|
| `crates/ui` | telas, estado e textos, sem código de sistema (`tests/boundary.rs` confere) |
| `crates/platform` | o que muda por sistema: bandeja, painel, tema, idioma, conexão com o serviço |
| `crates/app` | o binário `omapasswd-next` |

```sh
bin/test                          # formatação, lint e testes
cargo run -p omapasswd-next       # usa o serviço que já está rodando
```

O que foi verificado com o app rodando está em [docs/paineis.md](docs/paineis.md) e [docs/prototipo.md](docs/prototipo.md). As licenças da fonte e dos ícones estão em [third-party/README.md](third-party/README.md).
