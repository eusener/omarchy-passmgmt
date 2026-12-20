# Design

## Context

- O `omapasswd-core` (`crates/core`) concentra criptografia, modelo do cofre, cache SQLite, merge, sync, pareamento, TOTP, gerador, Watchtower e consulta de vazamentos. Ele não tem dependências de SO: usa tokio só para rede e tempo, `reqwest` com rustls (ring), `rusqlite` bundled e libcrux. Deve compilar para `aarch64-linux-android` e `x86_64-linux-android`.
- A orquestração que junta essas peças está no daemon (`crates/omapasswd/src/daemon/*`): ela abre conta, destrava, roda o loop de sync, salva itens e cuida de anexos, compartilhamento, Watchtower e dispositivos. O daemon depende de Unix sockets, zbus, libc e libfido2, então não serve para Android como está.
- O design da v1 (D14) já previu um crate `crates/ffi` com UniFFI, a Secret Key protegida pelo Android Keystore e o pareamento por QR como entrada padrão no celular, sem mudar `device.json`, `cache.db` nem o protocolo. O servidor já aceita dispositivos do tipo `mobile`.
- O desbloqueio rápido do desktop (`daemon/quick.rs`) embrulha a chave de conta com uma chave aleatória que existe só na memória do daemon, por 12 horas.
- O release (`.github/workflows/release.yml`, `bin/release-build`) roda num contêiner Arch, gera os pacotes e calcula o `SHA256SUMS` assinado sobre a pasta `out/`. Não há CI de testes hoje.
- Mockups validados: https://claude.ai/artifact/QtgZbgLMsS5cRaKAoEPqZM (telas claras e escuras, celular e tablet).

## Goals / Non-Goals

**Goals:**

- Um app Android em `mobile/android` que entra numa conta existente ou cria uma com convite, destrava com a senha ou a biometria, funciona offline, sincroniza com o app aberto e cobre as telas dos mockups no escopo, em celular e tablet.
- Nenhuma criptografia do cofre reimplementada em Kotlin: o Kotlin chama o Rust e o Android Keystore, nada mais.
- Reaproveitar a orquestração entre o daemon e o celular, sem duas cópias da mesma lógica.
- O APK assinado sai na mesma release dos pacotes do desktop, com o mesmo `VERSION`, e os testes do Android rodam no CI.

**Non-Goals:**

- Os que o INTENT.md lista como fora de escopo: autofill, passkeys, conectar a Wi-Fi e QR de visitas, agente SSH, Google Play, várias contas, FIDO2 por NFC, comparação pela rede local, sync com o app fechado e iOS.
- Mudar o protocolo, o servidor, o formato do `device.json` ou do `cache.db`.
- Importar dados de outros gerenciadores no celular, editar a lista de métodos de desbloqueio da conta (chaves FIDO2), restaurar backups e mexer no histórico de versões dos itens: continuam no desktop.

## Decisions

### D1. Estrutura do projeto Android

- `mobile/android` é um projeto Gradle (Kotlin DSL, catálogo de versões em `gradle/libs.versions.toml`, wrapper versionado) com um módulo `app`. JDK 17, `compileSdk` e `targetSdk` atuais, `minSdk 34`, applicationId `app.omapasswd.android`.
- Um único Activity com Jetpack Compose, Navigation Compose e Material 3. ViewModels por tela, injeção manual por um `AppContainer`; sem Hilt, para manter o build simples.
- O tablet usa as APIs adaptativas do Material 3 (`NavigationSuiteScaffold` e `ListDetailPaneScaffold`), que trocam a barra inferior pela lateral e mostram lista e detalhe lado a lado a partir da largura "expandida".
- Cores: `dynamicLightColorScheme`/`dynamicDarkColorScheme` quando disponíveis, e a paleta verde-azulada dos mockups como fallback. Fontes: Roboto Flex e Roboto Mono, embutidas.

*Alternativa:* Kotlin Multiplatform para um futuro iOS. Rejeitada agora: o reaproveitamento entre plataformas já vem do Rust, e o KMP aumenta o build sem benefício nesta etapa.

### D2. Crate `crates/ffi` e fachada no `core`

- Novo membro do workspace `crates/ffi` (`omapasswd-ffi`), `crate-type = ["cdylib", "lib"]`, com UniFFI em modo de proc-macros. Ele expõe um objeto `Client` por conta, com métodos assíncronos sobre um runtime tokio próprio. Os tipos de borda são records e enums do UniFFI (itens, campos, cofres, membros, estado de sync), e os erros vêm num enum com motivo estável, que o Kotlin traduz em mensagens.
- **Chamadas de volta para o Kotlin** (interfaces de callback do UniFFI):
  - `SecretStore` sela e abre blobs com o Keystore (D3);
  - `SyncListener` recebe mudanças de estado e de itens;
  - `Clock` só nos testes.
- **Fachada no `core`:** a orquestração que hoje está no daemon e que o celular também precisa vai para um módulo novo do `core` (`omapasswd_core::app`), sem tipos de SO: entrar por pareamento, Kit ou convite, destravar, salvar item, anexos, compartilhar, Watchtower, dispositivos e Emergency Kit. O daemon passa a chamar esse módulo para essas operações. O FFI é só um adaptador fino sobre ele, como o daemon é para o desktop.
- Só a parte de que o celular precisa é movida. O que é exclusivo do desktop (polkit, libfido2, agente SSH, Wi-Fi do sistema, socket local, LAN) continua no daemon.

*Alternativas:*
- Anotar os crates existentes com UniFFI: espalharia atributos de FFI pelo `core` e amarraria a API interna à borda.
- O FFI reimplementar a orquestração do daemon: duplicaria regras de segurança em dois lugares.

### D3. Armazenamento e segredos no aparelho

- **Onde ficam os dados:** em `filesDir/accounts/<account_id>/`, com os mesmos `device.json` e `cache.db` do desktop. Os anexos baixados ficam em `filesDir/accounts/<account_id>/attachments/`, cifrados como no desktop.
- **Selagem pelo Keystore:** o `device.json` (que tem a Secret Key) é gravado selado. O FFI pede ao `SecretStore` para selar e abrir o arquivo inteiro. O `SecretStore` usa uma chave AES-256-GCM do Android Keystore, sem exigência de autenticação, com `setUnlockedDeviceRequired(true)`. O conteúdo decifrado tem exatamente o formato do desktop, conforme o D14 da v1.
- **Backup:** desativado (`android:allowBackup="false"` e regras vazias de extração de dados), para que nenhum dado da conta saia por backup na nuvem ou transferência entre aparelhos.
- **Sair da conta:** apaga a pasta da conta, a chave do `SecretStore` e a chave de biometria (D4).
- **Bloqueio de tela obrigatório:** `setUnlockedDeviceRequired` só funciona com bloqueio de tela. O app confere `KeyguardManager.isDeviceSecure` antes de entrar e a cada abertura.
- **Selagem ilegível:** se a chave do `SecretStore` foi apagada pelo Android (o bloqueio de tela foi removido) ou abrir falha com `KeyPermanentlyInvalidatedException`, o app trata o `device.json` como perdido. Ele mantém o `cache.db`, que está cifrado pelas chaves dos cofres, e pede uma nova entrada pelo QR ou pelo Kit, que regrava o `device.json`.
- **Ordem de uso:** o `device.json` só é aberto depois que o usuário desbloqueou o aparelho e abriu o app. Por isso a exigência de "aparelho desbloqueado" do Keystore nunca conflita com a trava do app.
- **Entrada atômica:** a entrada escreve tudo numa pasta temporária (`filesDir/accounts/.pending/`) e só a renomeia para a pasta da conta depois da senha confirmada e do registro do dispositivo. Ao abrir, o app apaga qualquer `.pending` que tenha sobrado.
- **Nova entrada sobre uma conta existente:** se já existe `accounts/<account_id>/` da mesma conta (caso da selagem ilegível), a renomeação troca só o `device.json` e mantém o `cache.db` e os anexos. Se a pasta existente é de outra conta, ela é apagada antes da troca, depois da confirmação do usuário. O registro antigo do mesmo aparelho continua na lista de dispositivos, e o app avisa que ele pode ser revogado pelo desktop ou em Ajustes.
- **Registro do dispositivo:** acontece no fim da entrada. Se o servidor registrou o dispositivo e o app morreu antes da renomeação, o dispositivo fica na lista da conta e pode ser revogado pelo desktop. O app não tenta reaproveitar esse registro.

### D4. Destravar com biometria

**Ao ativar** (só logo depois de um desbloqueio completo com a senha):

1. O `core` gera uma KEK aleatória e grava em disco o envelope da chave de conta embrulhada por ela. É o mesmo mecanismo do `quick.rs`, mas persistido.
2. O Kotlin cria uma chave AES-GCM no Keystore com:
   - `setUserAuthenticationRequired(true)` e `setUserAuthenticationParameters(0, AUTH_BIOMETRIC_STRONG)`, que exigem autenticação a cada uso;
   - `setInvalidatedByBiometricEnrollment(true)`.
3. Ele cifra a KEK com essa chave dentro de um `BiometricPrompt` com `CryptoObject` e grava o resultado.

**Ao destravar:** o `BiometricPrompt` libera o `Cipher`, o Kotlin decifra a KEK e a entrega ao `core`, que abre a chave de conta e apaga a KEK da memória.

**Regras:**

| Situação | Comportamento |
|---|---|
| Biometria nova cadastrada no aparelho | O Keystore invalida a chave (`KeyPermanentlyInvalidatedException`), o app desativa a biometria e pede a senha. |
| Aparelho reiniciado | O app guarda `Settings.Global.BOOT_COUNT` a cada desbloqueio completo. Se o valor mudou, a biometria não é oferecida até a senha ser usada. |
| 14 dias sem a senha mestra | O `core` registra a data do último desbloqueio com a senha. Depois de 14 dias, a biometria não é oferecida. |
| `BOOT_COUNT` ilegível | O app trata como reinício e pede a senha. |
| Chave de conta trocada em outro dispositivo | Offline, o envelope guardado ainda abre a chave de conta antiga, que só decifra a cópia local antiga. No primeiro sync depois de destravar, o `core` compara o registro de chave da conta vindo do servidor com o da sessão. Se mudou, o FFI avisa o `SyncListener`, e o app trava, apaga a KEK e o envelope e pede a senha nova. O desktop já troca a chave de conta ao trocar a senha ou remover uma chave FIDO2, então o envelope antigo nunca abre a conta nova. |
| Biometria desativada ou saída da conta | O app apaga a chave do Keystore, a KEK cifrada e o envelope. |

*Alternativa:* guardar a KEK só na memória, como no desktop. Rejeitada: o processo do app é encerrado pelo Android a qualquer momento, e a biometria quase nunca funcionaria.

### D5. Bloqueio

- **Gatilhos de bloqueio:**
  - `ProcessLifecycleOwner` em `ON_STOP` dispara "ao sair do app";
  - um `BroadcastReceiver` dinâmico de `ACTION_SCREEN_OFF` dispara "ao apagar a tela";
  - um temporizador de inatividade, reiniciado a cada interação, dispara depois do tempo configurado;
  - o botão "Travar".
- **Saídas esperadas:** ao abrir o seletor de arquivos, o "Salvar como" ou o app escolhido para abrir um anexo, o app liga uma marca de "saída esperada" que suspende o gatilho de `ON_STOP` até o resultado voltar.
  - A marca expira em 5 minutos, ou quando o app volta sem resultado (o usuário cancelou).
  - O gatilho da tela apagada e o de inatividade continuam valendo.
  - Se o processo morrer, a marca some com ele, e o cofre já está travado ao reabrir.
- **Atraso de senha errada:** a curva (`unlock_delay`) vai para o `core` como função pura, usada pelo daemon e pelo FFI. Só o FFI guarda o número de falhas e a hora da última na pasta da conta, para que fechar o app não zere a contagem. O daemon continua guardando em memória, então o comportamento do desktop não muda.
- **Ao travar:**
  - o `core` zera as chaves (`zeroize`) e o loop de sync para;
  - os ViewModels descartam os dados decifrados e voltam ao estado "travado";
  - a pasta de anexos decifrados para abrir (D9) é apagada.
- A janela usa `FLAG_SECURE` sempre que houver dados do cofre. Isso cobre capturas, gravação e a miniatura dos apps recentes.

### D6. Sincronização com o app aberto

- Ao destravar, o FFI roda um sync completo e inicia o `SyncLoop` do `core` no runtime dele, usando os avisos SSE e a consulta a cada 5 minutos como no daemon.
- O estado chega ao Kotlin pelo `SyncListener`. Ao travar ou em `ON_STOP`, o loop é cancelado.
- Não há WorkManager nem serviço em primeiro plano para sync: sem o app aberto e destravado, não há chaves para validar o que chega, e o usuário escolheu não sincronizar em segundo plano.
- A verificação de versão mínima e a fixação da chave do servidor são as mesmas do `core`.

### D7. Área de transferência

- O app copia com `ClipDescription.EXTRA_IS_SENSITIVE`, que no Android 13 e mais novos oculta a prévia e impede o envio a históricos.
- Ele guarda em memória e no armazenamento do app o hash do que copiou e a hora em que a limpeza vence.
- **No tempo:** um `OneTimeWorkRequest` do WorkManager com o atraso configurado tenta limpar. Se o app está em primeiro plano, ele confere o conteúdo pelo hash e limpa. Em segundo plano, o Android não deixa ler a área de transferência; nesse caso o app limpa só se o `OnPrimaryClipChangedListener` não registrou nenhuma cópia nova desde a dele.
- **Ao voltar:** em `ON_START`, se a limpeza venceu e não aconteceu, o app confere o conteúdo pelo hash e limpa.
- **Ao travar por sair do app:** não limpa. Copiar e mudar de app é o uso normal.
- **Aviso:** se a tarefa 1.4 mostrar que o Android não deixa limpar em segundo plano, o aviso de cópia passa a dizer "fica disponível até você voltar ao omapasswd ou o Android limpar". O resultado da 1.4 é registrado em `mobile/android/docs/clipboard.md`.

### D8. Leitura de QR

- Uma tela de câmera própria com CameraX e o leitor de códigos de barras do ML Kit na versão empacotada no APK, que funciona sem os Google Play Services.
- A mesma tela lê os QRs de pareamento (`omapasswd-pair:1:`), do Emergency Kit (`omapasswd-kit:1:`) e de 2FA (`otpauth://`). A interpretação de cada formato fica no `core`.
- O único uso da câmera é a leitura. A permissão é pedida na hora do uso, e há alternativa digitada para todos os casos.

### D9. Anexos

- **Anexar:** `ACTION_OPEN_DOCUMENT`. O FFI recebe o descritor de arquivo, recusa acima de `MAX_ATTACHMENT_BYTES` (50 MB, do `core`) antes de ler, e cifra e envia como o desktop.
- **Abrir:** o anexo é decifrado em `filesDir/open/` e compartilhado com o app escolhido por um `FileProvider`, com permissão de leitura só para aquele URI. A pasta é apagada ao travar e ao iniciar o app.
- **Salvar:** `ACTION_CREATE_DOCUMENT`, com o conteúdo decifrado gravado direto no destino escolhido.

### D10. Watchtower e vazamentos

- O Watchtower usa as funções do `core` (`vault/watchtower.rs`, `breach.rs`): consulta k-anônima por prefixo, verificação ao salvar e verificação completa ao destravar quando a última tem mais de 7 dias.
- O "ignorar" de cada item é o mesmo campo sincronizado do desktop. A opção de desligar a verificação fica no aparelho, como o `breach_check` dos ajustes locais do desktop.

### D11. Idiomas

- `values/strings.xml` em inglês, como fallback, e `values-pt-rBR/strings.xml`. As mensagens de erro do FFI vêm como códigos e são traduzidas no Kotlin.
- O idioma só do app usa o recurso nativo do Android 13 e mais novos (`locales_config.xml` e `AppCompatDelegate.setApplicationLocales`).
- Um teste verifica que as duas línguas têm as mesmas chaves e os mesmos marcadores.

### D12. Build do Rust para o Android

- O Gradle chama `cargo ndk -t arm64-v8a -t x86_64 build --release -p omapasswd-ffi` antes de empacotar e copia as `.so` para `jniLibs`.
- Os bindings Kotlin saem do `uniffi-bindgen` em modo biblioteca, gerados para `build/generated/` e nunca versionados.
- `arm64-v8a` cobre os aparelhos com Android 14; `x86_64`, o emulador do CI. O `armeabi-v7a` fica de fora: aparelhos com Android 14 só de 32 bits são raros.
- O `rust-toolchain.toml` ganha os dois alvos Android.

### D13. Versão, assinatura e release

- **Versão:** `versionName` vem de `VERSION`, e `versionCode = major*10000 + minor*100 + patch`. O `bin/version-bump` não precisa mexer no Gradle, porque o Gradle lê o `VERSION` direto.
- **Keystore:** criada uma vez com `keytool` fora do repositório, em `~/.config/omapasswd-release/android-release.jks`, junto da chave da extensão Chromium. Ela vai em base64 para os segredos `ANDROID_KEYSTORE_B64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS` e `ANDROID_KEY_PASSWORD`. Sem os segredos, o build local gera um APK de release sem assinatura. A keystore nunca é versionada, e o `.gitignore` bloqueia `*.jks` e `*.keystore`.
- **Release:**
  0. Sem os quatro segredos, o job `android` falha com mensagem clara. Ele nunca gera um APK sem assinatura para a release.
  1. Um job novo `android` no `release.yml`, num runner Ubuntu, gera `omapasswd-$VERSION.apk` assinado (apksigner, esquemas v2 e v3) e o sobe como artefato.
  2. O job `build`, que já existe, passa a depender dele, baixa o APK para `out/` antes do `bin/release-build` e assim o inclui no `SHA256SUMS` assinado e na release.
- **Release bloqueada:** como o `build` depende do `android`, uma falha do APK impede a release inteira, como o usuário escolheu. O `workflow_dispatch` com `publish` desmarcado, que já existe, serve para ensaiar.
- **CI de testes:** um workflow novo `android.yml` dispara em push e pull request que mexam em `mobile/`, `crates/` ou `Cargo.*`. Ele tem três jobs:
  - `rust`: `cargo test --workspace` e `cargo clippy --workspace -- -D warnings`, com um serviço PostgreSQL na porta 55432 para o servidor de teste (D15). Isso também protege a refatoração do daemon. O `desktop/bin/test` precisa do Qt e continua rodando localmente em cada tarefa da seção 2, como hoje;
  - `unit`: `./gradlew testDebugUnitTest lint`;
  - `ui`: emulador com API 34 em x86_64 pelo `reactivecircus/android-emulator-runner` e `./gradlew connectedDebugAndroidTest`.

### D14. Compatibilidade com as specs do desktop

- **Integridade:** o celular compara cabeças no pareamento e pelo código curto (`integrity_code` do `core`). Ele não anuncia nem escuta na rede local. O delta de `sync` registra isso.
- **Contas:** uma conta por aparelho e sem FIDO2. O delta de `vault-unlock` registra isso.
- **Proteção da memória:** o isolamento por app do Android já impede que outros apps leiam a memória do processo, e o Android não grava core dumps de apps.

### D15. Estratégia de testes

- **Servidor de teste:** os testes de integração do daemon já sobem o servidor real no próprio processo (`crates/omapasswd/tests/support/mod.rs`), com um PostgreSQL de teste em `127.0.0.1:55432`. Esse suporte vai para um crate só de testes, `crates/test-support`, usado pelos testes do daemon e do FFI.
- **FFI:** os testes Rust do `omapasswd-ffi` usam esse servidor. Eles provam os fluxos de rede, inclusive o critério de sucesso "editar offline no celular e o desktop ver": um `Client` do FFI e uma sessão do `core` fazendo o papel do desktop na mesma conta.
- **Telas:**
  - Os ViewModels falam com uma interface Kotlin (`VaultClient`) implementada pelo FFI real e por um `FakeVaultClient` em memória.
  - Os testes unitários e os de UI Compose usam o falso, sem servidor nem rede, e o relógio é injetável (`java.time.Clock`). Assim, a contagem do TOTP, os 90 s da área de transferência e os 14 dias não esperam tempo real.
- **No emulador:** testes instrumentados usam o FFI real só para o contrato (carregar a biblioteca, selar com o Keystore, abrir o `cache.db`).
- **Biometria:** a lógica fica atrás de uma interface (`BiometricGate`), testada com um falso. A autenticação biométrica real com `CryptoObject` é conferida à mão na tarefa 9.5.
- **Capturas de tela:** testes de captura do Compose (Roborazzi, na JVM, sem `FLAG_SECURE`) geram uma imagem de cada tela do escopo, em claro e escuro e em pt-BR e inglês, no perfil de celular. A tela do cofre e a do item também saem no perfil de tablet. As imagens ficam em `mobile/android/app/src/test/screenshots/`, gravadas com `recordRoborazziDebug`. O CI roda `verifyRoborazziDebug`, que falha se uma tela mudar sem a imagem ser regravada. A comparação com os mockups é feita uma vez pelo usuário (tarefa 8.3), com as capturas e os mockups lado a lado.

## Risks / Trade-offs

- [Mover orquestração do daemon para o `core` pode quebrar o desktop] → Mover em passos pequenos, com o daemon passando a chamar a função movida no mesmo commit, e manter verdes `cargo test --workspace` e `desktop/bin/test` a cada passo.
- [Cross-compilar `ring`, `rusqlite` e libcrux com o NDK] → Spike na primeira tarefa: compilar o `core` para os dois alvos e rodar um teste de fumaça no emulador antes de escrever telas.
- [UniFFI com métodos assíncronos e callbacks pode ter arestas no Kotlin] → Manter a superfície pequena e de alto nível; testes de contrato no Kotlin chamando o FFI real no emulador.
- [Limpar a área de transferência em segundo plano depende do comportamento do Android] → Comprovar num aparelho na tarefa 1.4. O requisito já foi escrito para o caso de não ser possível (limpar ao voltar e avisar na cópia), como o usuário decidiu.
- [Perder a keystore de release impede atualizar o app sem desinstalar] → Documentar o backup da keystore junto do da chave GPG e da chave da extensão; guardar a senha fora do aparelho.
- [Testes de UI no emulador são lentos e às vezes instáveis] → Rodar só no `android.yml`, com cache do AVD e testes focados nas telas principais; o release não depende deles.
- [ML Kit empacotado aumenta o APK em alguns MB] → Aceito em troca de funcionar sem os Google Play Services.

## Migration Plan

- Não há dados para migrar: o celular é um dispositivo novo da conta. O desktop só recebe a refatoração da orquestração, sem mudança de formato.
- Para desfazer, basta não publicar o APK: os pacotes do desktop não dependem do Android.

## Open Questions

- Nenhuma em aberto que bloqueie o início. A limpeza da área de transferência em segundo plano (D7) é verificada na tarefa 1.4, e o usuário já decidiu o que fazer se ela não for possível.
