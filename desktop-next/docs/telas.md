# Telas: verificação do app novo

## Fluxo pela tela (7.2)

Feito em 2026-12-30 com o binário de release deste branch, num Hyprland aninhado, separado da sessão do usuário, com o daemon, um servidor e uma conta de teste de verdade. Teclado e ponteiro virtuais; cada passo foi conferido na resposta do daemon, e não só na tela.

| Passo | Resultado |
| --- | --- |
| Destravar, com uma senha errada antes | passa |
| Buscar e ver um item | passa |
| Copiar a senha, o usuário e o código 2FA | passa, conferido na área de transferência |
| Criar um login com Ctrl+N e Enter | passa, também 5 vezes seguidas |
| Editar o título | passa |
| Favoritar e desfavoritar | passa |
| Apagar e desfazer | passa |
| Corrigir na Watchtower com uma senha gerada | passa, o alerta some |
| Ignorar um alerta e desfazer | passa |
| Travar por inatividade, limpar a área de transferência | passa |
| Procurar senhas vazadas, comparar com outros dispositivos | passa |
| Desbloqueio rápido (só a opção) | passa |
| Ícone na bandeja, início com a sessão | passa |
| App do segundo plano | passa, com um ícone só em cada troca |
| Tema | passa |
| Travar com Ctrl+L | passa |

O ícone também foi visto na barra do Omarchy, travado e destravado. Ele começa na gaveta (‹) até ser fixado.

Não testado com aparelho de verdade: digital e chave FIDO2.

### Defeitos achados aqui e corrigidos

- O menu Novo às vezes abria sem o teclado, e o Enter não escolhia nada.
- Um item novo podia ir para um cofre compartilhado sem ninguém escolher, porque o serviço devolve os cofres em ordem aleatória. Os não compartilhados agora vêm primeiro.

## Comparação com os mockups (7.3)

Preencher com o usuário: "confere" ou a diferença aceita.

| Tela | Mockup | Claro | Escuro | pt-BR | en |
| --- | --- | --- | --- | --- | --- |
| Travado | `travado-claro.png` | | | | |
| Cofre e detalhe | `cofre-claro.png` | | | | |
| Alerta no item | `item-vazado-claro.png` | | | | |
| Edição | `edicao-escuro.png` | | | | |
| Gerador | `gerador-windows-escuro.png` | | | | |
| Watchtower | `watchtower-escuro.png` | | | | |
| Configurações | `configuracoes-claro.png` | | | | |
| Destravar no painel | `destravar-claro.png` | | | | |
| Aprovação SSH | `assinatura-ssh-escuro.png` | | | | |
| Acesso rápido | `acesso-rapido-claro.png` | | | | |

Diferenças conhecidas, à espera da decisão do usuário:

- Botões e campos têm 28 px de altura, o padrão da biblioteca; nos mockups, 32 px.
- O número ao lado de Watchtower conta só as senhas vazadas, como no mockup, e fica em 0 mesmo com senhas fracas ou repetidas.
- A edição tem um campo para o segredo do 2FA e esconde os segredos.

## Uma semana de uso (7.4)

Início: a definir pelo usuário. Um problema que perca dados ou deixe um pedido sem resposta é corrigido, e a semana recomeça.

| Data | O que aconteceu | Perdeu dados ou deixou pedido sem resposta? | Situação |
| --- | --- | --- | --- |
