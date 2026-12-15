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
e publica ambos com `SHA256SUMS` e `update.json`. O Release fica em draft até os arquivos estarem
completos. Nenhum GitHub CLI é necessário; o workflow usa o token automático do
Actions e a API do GitHub.

O título de cada Release é somente a versão do pacote, por exemplo `1.2.0`;
a tag correspondente mantém o prefixo `v`, por exemplo `v1.2.0`.

## Manifesto de atualização

Desde a versão 1.2.1, a aplicação baixa metadados por
`https://github.com/rhafaelcm/aero16-control-center-linux/releases/latest/download/update.json`.
É o formato de URL de download da última release documentado pelo GitHub;
o schema JSON é definido por este projeto. O aplicativo instalado não consulta
a API REST; somente o workflow usa a API para publicar os arquivos.

O manifesto contém `schema_version: 1`, `version`, `notes` e `assets`.
Cada asset tem `name`, `url`, `size` em bytes e `sha256` hexadecimal.
Os três assets descritos são o DEB, o RPM e `SHA256SUMS`; `update.json`
é o quarto arquivo publicado. URLs apontam para a tag imutável da versão,
sem depender de `latest` durante os downloads de instalação.

O auxiliar administrativo reconsulta `releases/download/vVERSAO/update.json`
para a versão solicitada e valida todos os metadados antes de baixar e instalar.
Não usa o manifesto do cache do usuário nem aceita URLs fornecidas pelo cliente.
O checksum do próprio `update.json` não é incluído nele; a origem do manifesto
é o endereço HTTPS oficial, e os hashes conferem a integridade dos arquivos
associados. Isso não é uma assinatura digital independente do GitHub.

Desde a versão 1.2.2, há uma consulta por abertura da interface e por solicitação
manual, sem intervalo normal de 15 minutos. Encontrar atualização apenas avisa;
a instalação exige Atualizar agora ou `aero16ctl update`. Não há autostart de
atualizações. Tanto a interface quanto o terminal respeitam a pausa persistida após erros.
Respostas HTTP 403, 429 e 503 podem informar `Retry-After` em segundos e
`X-RateLimit-Reset`; na ausência desses valores, aplica-se uma pausa de
60 segundos. Outros erros também recebem uma pausa local de 60 segundos.

Clientes até 1.2.0 precisam conseguir concluir uma atualização pela API antiga
ou receber a primeira atualização por pacote baixado no navegador. Publicar
o manifesto não altera os executáveis que já estão instalados.

Releases já publicadas não são substituídas pelo workflow. Para uma correção,
publique uma nova versão. Tags de pré-lançamento não são publicadas pelo fluxo
estável nem oferecidas pelo atualizador.

Os pacotes são montados nativamente sobre Ubuntu 24.04 e Fedora 44 em x86_64.
A CI testa instalação/reinstalação/remoção e upgrade de uma configuração antiga
de autostart em contêineres DEB e RPM, além de testar os hooks
com comandos systemd isolados. A validação do EC exige o notebook real e não
roda automaticamente no Actions.
