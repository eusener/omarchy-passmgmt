---
change: add-android-app
created: 2026-12-18
depends_on: []
---

# Intent: app Android do omapasswd (fundação)

## Pedido original

> agora preciso de uma versao mobile do Omapasswd para celulares, vamos focar primeiro na versao para android , crie os mockups interativos antes de implementar e me entreviste para clarificar as duvidas

> (2026-12-18) Use a skill openspec-propose para propor uma nova change: agora com o artefato https://claude.ai/artifact/QtgZbgLMsS5cRaKAoEPqZM#page-dcb81aee8d83 validado crie uma change para implementação, o projeto fica na pasta mobile/android dentro do repo atual , me entreviste para clarificar as duvidas

## Problema

Hoje o omapasswd só existe no desktop (app Qt, CLI e extensão do navegador). Longe do computador, o usuário não tem acesso às senhas, aos códigos 2FA nem aos cofres compartilhados com a família. Os mockups do app Android foram validados, e falta o plano de implementação.

## Objetivo

Ter um app Android nativo, em `mobile/android`, que entra numa conta existente, destrava com a senha mestra ou a digital, funciona offline, sincroniza com o servidor e permite ver, copiar, criar, editar e compartilhar itens como nos mockups validados, distribuído como APK assinado nas releases do GitHub.

## Fora de escopo

Estas partes ficam para changes seguintes; as telas delas estão nos mockups, mas não são implementadas aqui:

- Serviço de preenchimento automático (Autofill Service) do Android.
- Provedor de passkeys no Gerenciador de credenciais (Credential Manager).
- "Conectar a esta rede" e o QR de visitas para itens Wi-Fi.
- Agente SSH para apps de terminal (Termux).
- Publicação na Google Play.
- Várias contas no mesmo aparelho.
- Destravar com chave FIDO2 por NFC.
- Comparação de cabeças pela rede local (a comparação por QR no pareamento e pelo código curto em "Integridade" entram).
- Sincronização com o app fechado.
- iOS.

## Critérios de sucesso

- Um celular com Android 14 ou mais novo entra numa conta existente das três formas: QR mostrado pelo desktop, Emergency Kit (digitado ou lido por QR) e criação de conta com convite.
- O cofre destrava com a senha mestra e com a digital ou o rosto, e, por padrão, trava ao apagar a tela, ao sair do app e após 10 minutos de inatividade (os dois primeiros podem ser desligados em Ajustes).
- Sem rede, o usuário vê, copia, cria e edita itens; ao voltar a rede, as mudanças sincronizam sem perda, e o desktop vê o que foi feito no celular (e vice-versa). Isso é provado por testes de integração do FFI contra o servidor de teste e conferido à mão num aparelho real.
- As telas dos mockups validados que estão no escopo (entrar, destravar, cofre, item, edição com anexos, gerador, Watchtower, compartilhar cofre, ajustes, ler QR de 2FA, tablet em dois painéis, tema claro e escuro) existem e se comportam como nos mockups, em pt-BR e inglês. A conferência é feita comparando as capturas dos testes de tela, guardadas no repositório, com os mockups.
- A tag de release gera um APK assinado com a keystore de release, publicado junto dos outros arquivos, com checksum assinado. Se o APK não puder ser gerado e assinado, a release inteira não é publicada.
- `cargo test --workspace`, os testes unitários Kotlin, as capturas de tela e os testes de UI Compose no emulador passam no CI; o `desktop/bin/test`, que precisa do Qt, passa localmente depois de cada passo da refatoração do daemon.

## Premissas e restrições

- Mockups validados: https://claude.ai/artifact/QtgZbgLMsS5cRaKAoEPqZM (inclui as variantes escuras).
- Kotlin + Jetpack Compose + Material You (cores dinâmicas do papel de parede), com o Rust do `core` exposto por um crate novo de FFI via UniFFI; o Kotlin não implementa criptografia.
- applicationId `app.omapasswd.android`; Android mínimo 14 (API 34); celular e tablet.
- Uma conta por aparelho nesta etapa.
- Itens Rede Wi-Fi e Chave SSH entram como dados (ver, copiar, criar, editar e, para SSH, gerar ou importar a chave, como no desktop); conectar à rede, o QR de visitas e o agente SSH ficam fora.
- O app exige bloqueio de tela no aparelho, porque a Secret Key fica protegida por ele.
- A lógica que o desktop e o celular compartilham (entrar, destravar, salvar, anexos, compartilhar, dispositivos, Watchtower) sai do daemon e vai para o `core`, usada pelos dois. O usuário aprovou essa refatoração do desktop em 2026-12-18.
- Se o Android não permitir limpar a área de transferência com o app em segundo plano, o app limpa no tempo quando puder e ao voltar ao primeiro plano, e avisa disso na cópia.
- Sincroniza só com o app aberto (avisos do servidor ao vivo e consulta periódica); ao abrir, sincroniza na hora.
- O servidor já aceita dispositivos do tipo `mobile`; a change não deve exigir mudança no protocolo nem no servidor.
- O APK é assinado no CI por uma keystore nova, guardada fora do repositório e nos segredos do GitHub; a keystore nunca é versionada.
- Testes exigidos: Rust do crate de FFI, unitários Kotlin e UI Compose no emulador. Teste de ponta a ponta contra servidor real não é exigido.
- CI: workflow novo para os testes do Android e um job novo no workflow de release para o APK.
