# wifi-backup Specification

## Purpose

Guarda no cofre as redes Wi-Fi conhecidas do sistema e as restaura numa máquina nova ou reinstalada, sem precisar redigitar senhas.

## Requirements

### Requirement: Detectar o gerenciador de rede
O sistema MUST detectar se a máquina usa NetworkManager ou iwd e operar sobre o que estiver ativo. Sem nenhum dos dois, MUST informar que o recurso não está disponível.

#### Scenario: Nenhum gerenciador suportado
- **WHEN** nem NetworkManager nem iwd estão em execução
- **THEN** a tela de Wi-Fi explica que nenhum gerenciador suportado foi encontrado

### Requirement: Backup das redes
O usuário MUST poder listar as redes Wi-Fi salvas no sistema e importar as escolhidas para o cofre como itens Rede Wi-Fi, com SSID, tipo de segurança, senha e se a rede é oculta. Quando o acesso às senhas exigir privilégio, o sistema MUST pedir autorização ao usuário pelo mecanismo padrão do sistema.

#### Scenario: Backup com NetworkManager
- **WHEN** o usuário escolhe "Fazer backup das redes Wi-Fi" e seleciona 4 redes
- **THEN** 4 itens Rede Wi-Fi são criados, e redes que já existem no cofre são atualizadas em vez de duplicadas

#### Scenario: Autorização negada
- **WHEN** o sistema pede autorização de administrador e o usuário cancela
- **THEN** nenhuma rede é importada, e o app explica por quê

#### Scenario: Senha guardada só no chaveiro do usuário
- **WHEN** uma rede do NetworkManager guarda a senha no agente de segredos do usuário, e não no sistema
- **THEN** a rede aparece na lista marcada como "senha não disponível para backup", em vez de ser salva sem senha

#### Scenario: SSID com caracteres especiais
- **WHEN** uma rede tem SSID com espaços, acentos ou emoji
- **THEN** o backup e a restauração preservam o SSID exatamente, nos dois gerenciadores

### Requirement: Escrita privilegiada restrita
Qualquer operação com privilégio de administrador MUST se limitar a ler e gravar perfis de rede Wi-Fi, e MUST validar tanto o nome quanto o conteúdo gravado, aceitando só os campos de SSID, segurança, senha, rede oculta e conexão automática.

#### Scenario: Conteúdo malicioso no cofre
- **WHEN** um item Wi-Fi do cofre contém campos extras, como configuração de IP ou caminhos de arquivo, ou um SSID com `../`
- **THEN** a restauração grava só os campos permitidos, com nome de arquivo seguro, ou recusa a rede

### Requirement: Restauração das redes
O usuário MUST poder restaurar no sistema redes do cofre, uma a uma ou em lote. Antes de substituir uma rede já configurada com o mesmo SSID, o sistema MUST pedir confirmação.

#### Scenario: Máquina reinstalada
- **WHEN** o usuário restaura todas as redes do cofre numa instalação nova
- **THEN** as redes ficam configuradas no gerenciador de rede, e a máquina conecta sozinha à rede disponível

#### Scenario: Rede já existe
- **WHEN** uma rede do cofre tem o mesmo SSID de uma rede configurada com senha diferente
- **THEN** o app pergunta se deve substituir antes de alterar

### Requirement: Compartilhar rede por QR code
Um item Rede Wi-Fi MUST poder exibir um QR code no formato padrão de Wi-Fi, para conectar celulares de visitantes.

#### Scenario: Mostrar QR
- **WHEN** o usuário clica em "Mostrar QR code" numa rede
- **THEN** aparece um QR code que, lido pela câmera do celular, conecta à rede
