# Acessibilidade do app Android

Tarefa 8.2 da change `add-android-app`. O requisito "Idiomas, temas e
acessibilidade" pede três coisas: alvo de toque de pelo menos 48 dp em todo
controle, rótulo para leitores de tela e uso normal com a fonte do sistema em
200%.

## O que os testes conferem

**Testes de UI na JVM (Robolectric).** O `enableAccessibilityChecks()` do
Compose não roda no Robolectric: só registra um aviso. O Accessibility Test
Framework (ATF) também não enxerga os nós do Compose ali. Por isso
`app/src/test/.../ui/A11y.kt` liga uma verificação própria no mesmo ponto do
ATF. Ela roda antes de cada clique ou digitação de todos os testes de UI e
confere, em todas as janelas abertas (tela, menus, folhas, diálogos):

- todo controle clicável ou editável e habilitado tem rótulo: texto,
  `contentDescription` ou estado;
- todo controle visível tem pelo menos 48 × 48 dp. A medida é a do nó de
  layout, que inclui o `minimumInteractiveComponentSize` do Material.

O `AccessibilityChecksTest` prova que a verificação reprova um alvo de 10 dp
sem rótulo.

**Testes instrumentados (emulador).** O `SecureWindowTest` e o
`LanguageSwitchTest` ligam o `enableAccessibilityChecks()` de verdade. O ATF
confere alvo, rótulo, contraste e rótulos duplicados.

**Fonte em 200%.** O `FontScaleTest` (`fontScale = 2.0`) percorre estas
telas: destravar, cofre, item, novo login, Gerador, Segurança e Ajustes. Em
cada uma, a última ação precisa estar ao alcance rolando a tela. As capturas
ficam em `app/src/test/screenshots/font200_*.png`.

**Rótulo do cenário do spec.** O `VaultTest` toca no botão pelo rótulo "Copy
password of Banco Exemplo". Em pt-BR, o mesmo recurso (`copy_of`) diz "Copiar
senha de Banco Exemplo".

## O que as verificações acharam e foi corrigido

- A alça da folha "Novo item" tinha 32 dp de largura, o padrão do Material.
  Agora tem 48 dp.
- No Gerador, com a fonte em 200%, "Gerar outra" e "Copiar" ficavam lado a lado
  e "Copiar" era espremido para 46 dp de largura, com o texto quebrado letra por
  letra. Agora o segundo botão desce para a linha de baixo quando não cabe.

## Passagem manual com o TalkBack

O emulador do projeto usa a imagem `google_apis`, que não traz o TalkBack. Por
isso a passagem manual é feita num aparelho real (Android 14 ou mais novo),
com o TalkBack ligado. Em cada linha, anote o resultado: "ok" ou o que o
TalkBack leu de errado.

| Tela | O que fazer | O que o TalkBack deve ler | Resultado |
|---|---|---|---|
| Destravar | Focar o campo e o botão | "Senha mestra, campo de edição"; "Destravar, botão" | |
| Cofre | Deslizar pela lista | Título e detalhe de cada item; "Copiar senha de Banco Exemplo, botão" | |
| Cofre | Focar "Pessoal" no topo | "Trocar de cofre" | |
| Item | Focar os botões do topo | "Voltar", "Editar", "Mais opções" | |
| Item | Focar o código 2FA | O código e "Copiar código 2FA de …" | |
| Edição | Focar o olho da senha | "Mostrar senha" | |
| Gerador | Focar o controle deslizante | "Tamanho: 20" e o ajuste com dois dedos | |
| Segurança | Focar um cartão | "2 Reutilizadas", com estado selecionado | |
| Compartilhar | Focar "Mudar" de um membro | "Mudar a permissão de …" | |
| Ajustes | Focar cada interruptor | Título, descrição e estado (ligado/desligado) | |
| Barra de abas | Focar cada aba | "Cofre, selecionado, aba 1 de 4" | |

Data da passagem: ____ · Aparelho: ____ · Feita por: ____
