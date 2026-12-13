# Migração da instalação manual

A partir da versão 1.0.0, a aplicação é gerenciada por DEB/RPM. A instalação manual
anterior usava o serviço `a15kb.service`, executáveis em `/usr/local` e um atalho no diretório do
usuário. Os identificadores antigos não são aliases da API nova.

O utilitário `scripts/migrate-legacy.sh` realiza uma migração **local e explícita**,
a partir de um DEB já baixado. Ele não é executado silenciosamente pelo pacote e
não procura arquivos nas pastas de outros usuários.

```bash
./scripts/migrate-legacy.sh /caminho/aero16-control-center-linux_1.1.0_amd64.deb
```

O script verifica a identidade do DEB, cria um backup dos caminhos legados
conhecidos, solicita autenticação, para/desabilita o serviço antigo e instala o
pacote novo com `apt`. Os arquivos pessoais são tratados como o usuário que
executou o script. Se a instalação falhar, há tentativa de recuperação da
instalação anterior; o backup fica disponível para inspeção.

Para a migração deste desenvolvimento, o DEB deve ser o publicado no Release e
seu SHA-256 deve ser verificado contra `SHA256SUMS` antes da execução.

Depois da migração:

```bash
aero16ctl --version
aero16ctl status
systemctl is-active aero16-control-center-linux.service
systemctl is-enabled aero16-control-center-linux.service
```

O resultado esperado é versão 1.1.0, serviço ativo e habilitado, além de um único
atalho global **Aero 16 Control Center**. A pasta de backup não é publicada no Git.
