# Proposal

## Why

O omapasswd só existe no desktop: longe do computador, o usuário não tem as senhas, os códigos 2FA nem os cofres da família. O `core` em Rust e o protocolo foram desenhados desde a v1 para receber um app móvel (D14 do design da v1). Os mockups do app Android foram validados e falta o plano para construí-lo.

## What Changes

- Novo app Android nativo em `mobile/android` (Kotlin, Jetpack Compose, Material You), applicationId `app.omapasswd.android`, Android 14 (API 34) ou mais novo, celular e tablet, pt-BR e inglês, tema claro e escuro.
- Novo crate `crates/ffi` que expõe ao Kotlin, via UniFFI, uma fachada de alto nível sobre o `omapasswd-core`: entrar, destravar e travar, sincronizar, listar, buscar, ler, criar e editar itens, anexos, gerador, Watchtower, compartilhamento e TOTP. Toda a criptografia continua no Rust.
- Entrada no aparelho pelas três formas dos mockups: QR mostrado pelo desktop (pareamento já existente), Emergency Kit (digitado ou lido por QR) e criação de conta com convite.
- Destravar com a senha mestra ou com a digital ou rosto (Android Keystore com biometria forte). O cofre trava ao apagar a tela, ao sair do app e por inatividade.
- Cofre offline com a cópia local cifrada já usada no desktop (`cache.db`) e a fila de alterações; sincroniza enquanto o app está aberto, com avisos do servidor ao vivo e consulta periódica.
- Telas dos mockups no escopo: entrar, destravar, cofre com busca e filtros, item, edição com anexos de até 50 MB, gerador, Watchtower, compartilhar cofre, ajustes, ler QR de 2FA e o layout em dois painéis no tablet.
- Comparação de integridade no celular pelo pareamento por QR e pelo código curto em "Integridade"; a comparação automática pela rede local continua só no desktop.
- CI: workflow novo que roda os testes do Android (Rust do FFI, unitários Kotlin e UI Compose no emulador); o workflow de release ganha um job que gera o APK assinado com uma keystore nova e o publica na release, com checksum assinado.
- Ficam para changes seguintes, apesar de estarem nos mockups: preenchimento automático, provedor de passkeys, conectar a redes Wi-Fi e QR de visitas, agente SSH para o Termux, Google Play, várias contas, FIDO2 por NFC e sync com o app fechado.

## Capabilities

### New Capabilities

- `android-app`: o app Android do omapasswd — entrada no aparelho, destravamento e bloqueio, cofre offline e sincronização, telas e navegação, tablet, área de transferência, idiomas e temas, e a distribuição do APK.

### Modified Capabilities

- `vault-unlock`: "Várias contas destravadas ao mesmo tempo" e "Desbloqueio por chave de segurança FIDO2" passam a valer para o desktop; o app Android, nesta etapa, tem uma conta por aparelho e não destrava por FIDO2.
- `sync`: "Detecção de bifurcação entre dispositivos" passa a dizer que a comparação automática pela rede local é feita pelos dispositivos desktop; o celular compara pelo QR do pareamento e pelo código curto.

## Impact

- **Código novo:** `mobile/android/` (projeto Gradle), `crates/ffi/` (novo membro do workspace).
- **Código existente:** a orquestração que o celular também precisa sai do daemon (`crates/omapasswd/src/daemon/*`) para um módulo novo `omapasswd_core::app`, e o daemon passa a chamá-lo; o suporte de testes do servidor sai de `crates/omapasswd/tests/support` para um crate só de testes, `crates/test-support`. O comportamento do desktop não muda. Nenhuma mudança de protocolo, de formato do `device.json` ou do `cache.db`, nem do servidor, que já aceita dispositivos `mobile`.
- **Dependências:** UniFFI, `cargo-ndk` e o NDK do Android no build; Gradle, Kotlin, Jetpack Compose, Material 3, CameraX e ML Kit (leitura de QR), AndroidX Biometric.
- **CI e release:** `.github/workflows/android.yml` (novo) e um job novo em `.github/workflows/release.yml`; segredos novos no GitHub para a keystore. O Gradle lê a versão direto de `VERSION`, então `bin/version-bump` não muda. Se o APK não puder ser gerado e assinado, a release não é publicada.
- **Docs:** README com instalação do APK e verificação do checksum.
