# data-import Specification

## Purpose

Traz os dados de outros gerenciadores de senha para o omapasswd e permite tirá-los de lá a qualquer momento, sem aprisionamento.

## Requirements

### Requirement: Importadores suportados
O sistema MUST importar exportações do 1Password (`.1pux`), do Apple Senhas (CSV), do Bitwarden (JSON não cifrado) e de um CSV genérico com mapeamento de colunas escolhido pelo usuário.

#### Scenario: Importar 1Password
- **WHEN** o usuário importa um `.1pux` com logins, notas, cartões, TOTP e chaves SSH
- **THEN** cada item vira o tipo equivalente no omapasswd, com campos, tags, URLs, TOTP e anexos preservados

#### Scenario: Importar Apple Senhas
- **WHEN** o usuário importa o CSV exportado do app Senhas
- **THEN** cada linha vira um Login com título, URL, usuário, senha, notas e TOTP, quando houver

#### Scenario: CSV genérico
- **WHEN** o usuário importa um CSV com colunas desconhecidas
- **THEN** o app mostra uma prévia e permite associar cada coluna a um campo antes de importar

### Requirement: Prévia e destino da importação
Antes de gravar, a importação MUST mostrar quantos itens de cada tipo serão criados, quais itens não puderam ser convertidos e em qual cofre serão salvos, e MUST permitir cancelar sem efeito algum.

#### Scenario: Item não suportado
- **WHEN** o arquivo contém um tipo de item sem equivalente
- **THEN** a prévia o lista como "importado como Nota segura", com o conteúdo preservado em campos

### Requirement: Duplicatas
A importação MUST detectar itens que já existem no cofre de destino (mesmo título, URL e usuário) e permitir pulá-los, mesclá-los ou importá-los mesmo assim.

#### Scenario: Reimportar o mesmo arquivo
- **WHEN** o usuário importa duas vezes o mesmo arquivo e escolhe "pular duplicatas"
- **THEN** a segunda importação não cria nenhum item

### Requirement: Arquivo de origem preservado
O sistema MUST NOT alterar o arquivo importado e MUST lembrar o usuário de apagar a exportação em claro depois da importação.

#### Scenario: Fim da importação
- **WHEN** a importação termina
- **THEN** o app mostra o resumo e sugere apagar o arquivo exportado, sem apagá-lo por conta própria

### Requirement: Exportação
O usuário MUST poder exportar um cofre ou a conta inteira em dois formatos: um backup cifrado com senha escolhida, que pode ser restaurado no omapasswd, e um JSON em claro, que exige reconfirmar a senha mestra e mostra um aviso de risco. A exportação MUST ser gravada de forma atômica.

#### Scenario: Backup cifrado
- **WHEN** o usuário exporta a conta com um backup cifrado e depois o restaura num servidor novo
- **THEN** todos os itens, anexos e históricos são recuperados

#### Scenario: Exportação em claro
- **WHEN** o usuário pede o JSON em claro
- **THEN** o app pede a senha mestra e mostra um aviso antes de gravar o arquivo

### Requirement: Backup local automático
O app MUST gravar, por padrão semanalmente, um backup cifrado de todas as contas do dispositivo numa pasta configurável, mantendo as últimas 8 cópias. O backup MUST ser restaurável sem servidor, usando só a senha mestra e a Secret Key do Emergency Kit, sem nenhuma senha adicional.

#### Scenario: Servidor perdido
- **WHEN** o servidor e o banco foram perdidos e o usuário tem um backup automático e o Emergency Kit
- **THEN** ele restaura o backup num servidor novo, ou só localmente, com senha mestra e Secret Key

#### Scenario: Lembrete de testar
- **WHEN** faz 90 dias que nenhum backup foi testado
- **THEN** o app sugere uma verificação, que decifra o backup mais recente em memória e informa se ele está íntegro
