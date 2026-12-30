# Protótipo do painel

Medido em 2026-12-30 num notebook com Radeon, gpui-kit 1.2.0, gpui 0.3.0 e Rust 1.101.0, com o binário de release. Os testes rodaram num Hyprland 0.57.2 e num Sway 1.12 próprios, separados da sessão do usuário, com uma barra de 26 px, sem animações do compositor e com teclado e ponteiro virtuais. O roteiro é `tools/prototipo.py`.

## Critérios que reprovam (D5)

| Critério | Limite | Hyprland (painel) | Sway (modal) |
| --- | --- | --- | --- |
| Digitar sem clicar | 0 falhas em 20 | passa, 0 em 20 | passa, 0 em 20 |
| Devolver o teclado à janela clicada | nenhuma falha | passa | passa |
| Recuperar o foco recriando a janela, com o texto mantido | nenhuma falha | passa | passa |
| Abrir no monitor em foco | nenhuma falha | passa, com 3 monitores | não medido |
| Tempo até ter o teclado | até 1 s | mediana 183 ms, máximo 205 ms | mediana 241 ms, máximo 257 ms |
| Nome e função no Orca | anunciados | dispensado pelo usuário; a árvore que o Orca lê está certa | não medido |

A primeira abertura depois de compilar levou 935 ms.

**Sway com o painel:** reprovado. O painel aparece, mas as teclas vão para a janela de baixo até alguém clicar nele. Por isso, fora do Hyprland, o app usa o modal. O Sway encaixa o modal lado a lado com as outras janelas, porque o gpui não informa tamanho máximo; o cartão fica no centro, com a largura certa.

## Acessibilidade

Árvore AT-SPI do painel, com "abc" digitado:

```text
application | omapasswd-next
  frame
    password text | Senha mestra | (sem texto) | foco
    button | Negar
    button | Destravar
```

O foco acompanha o Tab, e o texto oculto não é exposto.

## Comparação com o app atual

O app atual é o pacote 0.6.2, com um daemon falso. O protótipo não fala com daemon nenhum, então parte da diferença de tempo vai diminuir.

| Medida | App atual (Qt) | Protótipo (gpui) |
| --- | --- | --- |
| Até a superfície aparecer, mediana de 10 | 589 ms | 197 ms |
| Memória do painel (RSS / só do processo) | 152 / 42 MB | 85 / 16 MB |
| Processo só com o ícone na bandeja | não medido | 25 MB |
| Binário | 1 MB, mais 41 MB de bibliotecas Qt do sistema | 30 MB, com fonte e ícones da biblioteca |
| Build de release do zero | não medido | 4 min 21 s (16 threads) |
| Pasta `target` (dev e release) | não medido | 6,2 GB |

## Outros resultados

- **Tema:** claro e escuro mudam ao vivo pelo portal (`color-scheme`), testado com um portal falso.
- **Animação:** o cartão desce da barra; `OMAPASSWD_NO_ANIMATION=1` o mostra parado.
- **Sem Vulkan:** desenha por OpenGL.
- **Sem Vulkan e sem OpenGL:** sai com erro 1 e o motivo no terminal.
- **Sem sessão gráfica:** o gpui abria uma janela imaginária e o processo ficava preso. O app agora confere antes e sai com erro.
- **Bandeja:** `ksni` mostra ícone, título e menu num processo gpui sem janelas.
- **Windows:** `cargo check` de `ui` para `x86_64-pc-windows-gnu` para no `build.rs` do gpui, que precisa do `windres`. Não entra no CI.
- **Rust:** o gpui 0.3.0 não compila com o 1.99.1 do projeto. `desktop-next/` fixa o 1.101.0 só para si.
- **Moldura:** `gpui_kit::open_window` põe em toda superfície layer-shell uma moldura quadrada com sombra. Os painéis abrem com `cx.open_window`, sem o `Root` da biblioteca, e tratam o Tab por conta própria.
- **Pânico conhecido:** o gpui aborta se um teclado virtual manda teclas modificadoras antes do mapa de teclado. Só ocorreu com um teclado virtual avulso num compositor sem teclado.

## Decisão

**Continua.** Decidido pelo usuário em 2026-12-30, que dispensou o teste com o Orca e pediu o Rust mais novo (1.101.0) no app novo.
