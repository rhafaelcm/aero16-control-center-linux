# Publicação

Repositório: https://github.com/rhafaelcm/aero16-control-center-linux

1. Atualize a versão do pacote em `Cargo.toml` e `Cargo.lock` e acrescente uma seção
   correspondente em `CHANGELOG.md`. Os metadados e nomes dos pacotes são derivados
   dessa versão.
2. Execute os testes Rust, Clippy e os testes de ciclo de vida e publicação em
   `packaging/tests`. Se houver um pull request, aguarde sua CI ficar verde.
3. Faça commit e publique `main` com `git push origin main`.
4. Crie e envie a tag anotada correspondente à versão de `Cargo.toml`:

```bash
version=$(sed -n 's/^version = "\([^"]*\)"/\1/p' Cargo.toml | head -n 1)
git tag -a "v$version" -m "$version"
git push origin "v$version"
```

Pushes de commits em branches não iniciam workflows. Pull requests executam a CI;
um novo commit no mesmo PR cancela a execução anterior caso ainda esteja rodando.
O envio de uma tag de versão inicia uma única execução do workflow Release,
que reúne testes, empacotamento e publicação. Os workflows reutilizáveis de
qualidade e pacotes são jobs dessa execução, sem gatilhos independentes.

O workflow Release valida a versão, executa as verificações, gera o DEB e o RPM,
e publica ambos com `SHA256SUMS`. O Release fica em draft até os arquivos estarem
completos. Nenhum GitHub CLI é necessário; o workflow usa o token automático do
Actions e a API do GitHub.

O título de cada Release é somente a versão do pacote, por exemplo `1.2.0`;
a tag correspondente mantém o prefixo `v`, por exemplo `v1.2.0`.

Releases já publicadas não são substituídas pelo workflow. Para uma correção,
publique uma nova versão. Tags de pré-lançamento não são publicadas pelo fluxo
estável nem oferecidas pelo atualizador.

Os pacotes são montados nativamente sobre Ubuntu 24.04 e Fedora 44 em x86_64.
A CI testa instalação/reinstalação/remoção em contêineres, além de testar os hooks
com comandos systemd isolados. A validação do EC exige o notebook real e não
roda automaticamente no Actions.
