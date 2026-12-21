# Área de transferência em segundo plano (tarefa 1.4)

Pergunta: o app consegue limpar a área de transferência no tempo configurado quando já está em segundo plano (D7 do design)?

Método: a sonda `ClipboardProbeActivity`, que só existe no build de depuração, copia um texto marcado com `EXTRA_IS_SENSITIVE` e agenda um `OneTimeWorkRequest` de 20 s que chama `clearPrimaryClip()`. Em seguida o app vai para segundo plano com HOME. No caso "morto", o processo também é encerrado com `am kill`. Depois da espera, a sonda reabre o app e lê a área de transferência com a janela em foco. O roteiro está em `docs/clipboard-probe.sh`:

```sh
./gradlew installDebug
docs/clipboard-probe.sh vivo
docs/clipboard-probe.sh morto
```

## Resultados

| Aparelho | Caso | Resultado | Quando limpou (pedido: 20 s) |
|---|---|---|---|
| Emulador API 34 (Pixel 6, google_apis x86_64) | processo vivo | limpou | 35 a 60 s depois da cópia, ainda em segundo plano |
| Emulador API 34 (Pixel 6, google_apis x86_64) | processo encerrado | limpou | 35 a 47 s depois da cópia; o Android subiu um processo novo só para o worker |
| Galaxy S20 FE (SM-G780G), Android 17 (API 37), One UI | processo vivo | limpou | 22 s depois da cópia, ainda em segundo plano |
| Galaxy S20 FE (SM-G780G), Android 17 (API 37), One UI | processo encerrado | limpou | 24 s depois da cópia; o Android subiu um processo novo só para o worker |

Data do teste no emulador: 2026-12-18. Data do teste no aparelho real: 2026-12-21, com o aparelho na tomada e a tela ligada.

## Observações

- **O atraso não é exato.** O JobScheduler agrupa as tarefas, e a limpeza saiu de 15 a 40 s depois do pedido. Num aparelho real com Doze ou economia de bateria, o atraso pode ser maior.
- **Em segundo plano o app não enxerga a área de transferência.** No worker, `hasPrimaryClip()` responde `false` e `primaryClipDescription` vem nulo, mesmo com o texto ainda lá. Mesmo assim, `clearPrimaryClip()` funciona. Então, em segundo plano, o app limpa sem conferir o que está lá. Se o usuário copiou outra coisa em outro app depois, essa outra cópia também é apagada. O D7 previa usar o `OnPrimaryClipChangedListener` para evitar isso, mas esse aviso também depende de o app poder ler a área de transferência. A implementação (tarefa 6.3) registra o listener e só deixa de limpar quando ele avisou de uma cópia nova. Sem aviso, limpa.

- **No aparelho real, o worker também não enxerga a área de transferência** (`hasPrimaryClip=false`), e o `clearPrimaryClip()` funciona do mesmo jeito.
- **O teclado Samsung guarda um histórico próprio da área de transferência.** O `clearPrimaryClip()` não mexe nele. O app marca toda cópia de segredo com `EXTRA_IS_SENSITIVE`, que pede ao teclado para não guardá-la; conferir no painel de área de transferência do teclado é parte da verificação final (9.5).

## Texto de aviso

Resultado no emulador e no aparelho real: limpou nos dois casos. Por isso o aviso de cópia fica:

- pt-BR: "Copiado. A área de transferência será limpa em {segundos} s."
- en: "Copied. The clipboard will be cleared in {seconds} s."

Se o teste no aparelho real mostrar "não limpou" em algum caso, o aviso passa a ser o previsto no D7:

- pt-BR: "Copiado. Fica disponível até você voltar ao omapasswd ou o Android limpar."
- en: "Copied. It stays available until you return to omapasswd or Android clears it."
