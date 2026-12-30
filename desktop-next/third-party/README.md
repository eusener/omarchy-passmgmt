# Terceiros embutidos no omapasswd-next

| O quê | Onde | Licença |
|---|---|---|
| JetBrains Mono, pesos 400, 500 e 600 | `crates/ui/fonts/` | SIL Open Font License 1.1, `JetBrainsMono-OFL.txt` |
| Ícones Lucide | `crates/ui/icons/` e a biblioteca gpui-kit | ISC, `Lucide-LICENSE.txt` |

Os três arquivos da fonte são instâncias da fonte variável de github.com/google/fonts (`ofl/jetbrainsmono`), geradas com o `fontTools.varLib.instancer`: de uma fonte variável, o gpui só desenha o peso normal. Os textos das licenças ficam em `desktop/src/third-party/` e vão no pacote.
