# Spec Delta

## MODIFIED Requirements

### Requirement: Verificação do usuário
O provedor MUST sinalizar verificação do usuário (UV) apenas quando o cofre foi destravado com a senha mestra, chave FIDO2 ou autenticação do sistema há menos de 5 minutos. Quando o site exigir UV e o último desbloqueio for mais antigo, o provedor MUST pedir uma nova verificação, pela autenticação do sistema, antes de assinar.

#### Scenario: Site exige verificação
- **WHEN** um site pede `userVerification: required` e o cofre foi destravado há 2 horas
- **THEN** o omapasswd pede uma nova verificação antes de concluir a autenticação

#### Scenario: Verificação com o app na bandeja
- **WHEN** a nova verificação é pedida com o app na bandeja ou fechado
- **THEN** aparece a janela de autenticação do sistema, sem depender da janela principal
