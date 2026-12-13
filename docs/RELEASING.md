# Publicação

Repositório: https://github.com/rhafaelcm/aero16-control-center-linux

1. Atualize a versão do pacote em `Cargo.toml` e acrescente uma seção correspondente
   em `CHANGELOG.md`. Os metadados e nomes dos pacotes são derivados dessa versão.
2. Execute os testes Rust, Clippy e os testes de ciclo de vida em `packaging/tests`.
3. Faça commit e publique `main` com `git push origin main`.
4. Aguarde a CI, incluindo os dois pacotes, ficar verde.
5. Crie e envie a tag anotada da versão:

```bash
git tag -a v1.0.0 -m "Aero 16 Control Center Linux 1.0.0"
git push origin v1.0.0
```

O workflow Release valida a versão, executa as verificações, gera o DEB e o RPM,
e publica ambos com `SHA256SUMS`. O Release fica em draft até os arquivos estarem
completos. Nenhum GitHub CLI é necessário; o workflow usa o token automático do
Actions e a API do GitHub.

Releases já publicadas não são substituídas pelo workflow. Para uma correção,
publique uma nova versão. Tags de pré-lançamento não são publicadas pelo fluxo
estável nem oferecidas pelo atualizador.

Os pacotes são montados nativamente sobre Ubuntu 24.04 e Fedora 44 em x86_64.
A CI testa instalação/reinstalação/remoção em contêineres, além de testar os hooks
com comandos systemd isolados. A validação do EC exige o notebook real e não
roda automaticamente no Actions.
