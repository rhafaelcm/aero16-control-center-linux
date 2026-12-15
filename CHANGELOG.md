# Changelog

Este projeto usa versionamento semântico e tags `vMAJOR.MINOR.PATCH`.

## [1.2.2] - 2026-12-15

### Alterado

- Uma consulta a cada abertura da interface, sem intervalo normal de 15 minutos; consultas adicionais somente pelo botão Verificar atualizações.
- Atualizações disponíveis são apenas anunciadas. Download, autenticação e instalação começam somente pelo botão Atualizar agora ou pelo comando explícito de atualização no terminal.
- Removidos o modo de janela oculta, o argumento `--background-update` e a entrada de atualização no login. O DEB remove a configuração antiga durante o upgrade; o RPM deixa de distribuir o arquivo.
- Pausas por falhas e limitações do servidor continuam persistidas entre aberturas; o fluxo `update.json`, as verificações de integridade e o serviço de ventilação são preservados.

### Adicionado

- `aero16ctl update`: consulta e instala a versão nova usando o mesmo auxiliar da interface, sem depender do serviço de ventilação. Com `sudo`, não solicita autenticação gráfica.
- Cobertura no Actions para notificações sem instalação, reabertura da interface, cancelamento, exclusão de instalações concorrentes e migração do autostart antigo em DEB e RPM.

## [1.2.1] - 2026-12-14

### Corrigido

- Consulta de atualizações passa a baixar `update.json` pelo endereço estável `releases/latest/download/update.json`, sem usar a API REST do GitHub no aplicativo.
- O auxiliar administrativo também deixa de consultar a API: baixa o manifesto da versão solicitada por um endereço fixado à tag, evitando troca de versão durante a autenticação.
- Validação do formato do manifesto, versão estável, origem oficial, nomes, tamanhos, duplicações e hashes de todos os arquivos antes da instalação.
- Download do pacote e de `SHA256SUMS` verificado contra o manifesto, preservando as verificações de identidade, arquitetura e versão pelo gerenciador de pacotes.
- Intervalo de 15 minutos entre verificações automáticas e pausa persistida após falhas; consultas manuais respeitam `Retry-After` em segundos e `X-RateLimit-Reset` quando fornecidos pelo servidor.

### Adicionado

- Publicação automática de `update.json` pelo Actions, junto do DEB, RPM e `SHA256SUMS`, antes de tornar a release pública.
- Testes dos hashes e URLs do manifesto publicado, rejeição de metadados inconsistentes e intervalos de consulta.

## [1.2.0] - 2026-12-13

### Adicionado

- Abas Ventilação, Sensores e Bateria na interface Rust.
- Temperaturas do pacote e dos núcleos da CPU, SSD NVMe e adaptador Wi-Fi pelas interfaces hwmon do Linux, com fontes, limites e alertas disponíveis.
- Painel de bateria com estado, percentual, tensão, corrente, carga elétrica e energia atual, plena e de projeto.
- Exibição do brilho da tela e do estado de bloqueio dos rádios Wi-Fi e Bluetooth, sem alterar suas configurações.
- Coleta de sensores sem privilégios, independente da conexão ao serviço de ventilação, com descarte de leituras ausentes e indicação de coleta atrasada.
- Relatório da validação de firmware e plano para recursos ainda não comprovados.

### Alterado

- Títulos das Releases passam a usar somente a versão, como `1.2.0`.
- Leituras térmicas adicionais se limitam a drivers com sensores identificados; zonas ACPI com possíveis valores de fallback não são promovidas a sensores físicos.
- Ciclos, temperatura e desgaste da bateria permanecem indisponíveis na interface até validação; valores ausentes não são apresentados como zero.

## [1.1.0] - 2026-12-13

### Adicionado

- Versão instalada e botão de verificação manual sempre visíveis acima da área de rolagem.
- Download e instalação automáticos após uma consulta válida encontrar versão nova, com autenticação administrativa pelo Linux.
- Verificação em segundo plano ao entrar na sessão gráfica; a janela aparece quando há uma atualização para instalar.
- Bloqueios de concorrência por usuário e no auxiliar administrativo para evitar instalações simultâneas.

### Alterado

- CI automática limitada a pull requests, com cancelamento de execuções anteriores do mesmo PR. Tags continuam executando testes, pacotes e publicação em um único workflow Release, sem duplicação por push em branches.
- Consulta ao GitHub a cada abertura do aplicativo e no login, sem esperar a expiração do cache de 24 horas. O cache serve para exibição e não autoriza instalação sem uma consulta nova.
- Estado de ventilação exibido como "Perfil sincronizado", separado do estado de atualização do aplicativo.

## [1.0.1] - 2026-12-13

### Corrigido

- Compatibilidade da validação do script de migração com ShellCheck 0.9 do Ubuntu 24.04: a função de recuperação é chamada indiretamente pelo trap de saída. A exceção fica restrita a essa função, sem alterar o comportamento da migração.
- Registro da versão do ShellCheck nos logs da CI para facilitar a reprodução de falhas entre ambientes.
- Parâmetro da API usado para consultar um Release pela tag, com testes da publicação dos pacotes, checksums e recuperação de drafts incompletos.
- Leitura da data do commit em contêineres com proprietário diferente do checkout, preservando a geração dos metadados DEB/RPM sem alterar a configuração global do Git.

## [1.0.0] - 2026-12-13

Primeira versão distribuída como **Aero 16 Control Center Linux**, baseada em mjguynn/a15kb.

### Adicionado

- Interface nativa Rust para Aero 16 KE5 / P86VE / BIOS FB12.
- Quiet, Normal, Gaming e Manual, com intensidade conjunta de 0 a 100 e RPMs separados.
- Serviço systemd, CLI Rust e integração global ao menu de aplicativos.
- Pacotes DEB para Ubuntu/Kubuntu 24.04+ e Debian 13+, e RPM para Fedora 44+.
- Atualizações pela interface a partir de Releases oficiais, com confirmação, autenticação e verificação SHA-256.
- CI, publicação por tag, testes de manutenção de pacotes e checksums de download.

### Alterado

- Identidade do projeto, nomes dos executáveis, serviço e interface D-Bus voltados ao Aero 16.
- Serviço habilitado e iniciado na primeira instalação do pacote.
- Preservação da habilitação administrativa em atualizações e limpeza na remoção.

### Compatibilidade

- Acesso ao EC limitado à identificação de hardware e firmware validada.
- O suporte ao Aero 15 e o applet Qt antigo não são distribuídos.
- Perfis automáticos são do firmware; a aplicação não grava preferências permanentes no BIOS.
