<p align="center"><img src="assets/aero-control.svg" width="96" alt="Aero 16 Control Center"></p>

# Aero 16 Control Center Linux

[![Release workflow](https://github.com/rhafaelcm/aero16-control-center-linux/actions/workflows/release.yml/badge.svg)](https://github.com/rhafaelcm/aero16-control-center-linux/actions/workflows/release.yml)
[![Release](https://img.shields.io/github/v/release/rhafaelcm/aero16-control-center-linux)](https://github.com/rhafaelcm/aero16-control-center-linux/releases)
[![Licença MIT](https://img.shields.io/badge/licen%C3%A7a-MIT-green.svg)](LICENSE)

Aplicação nativa em **Rust** para monitorar e controlar a ventilação do Gigabyte Aero 16 no Linux. Inclui interface gráfica, serviço systemd, linha de comando e pacotes instaláveis DEB e RPM.

**Este projeto é baseado em [mjguynn/a15kb](https://github.com/mjguynn/a15kb).** A licença MIT e os créditos do projeto original foram preservados. A adaptação para Aero 16, a interface Rust, o empacotamento e as atualizações integradas são mantidos por [rhafaelcm](https://github.com/rhafaelcm).

## Recursos

- Perfis **Quiet**, **Normal**, **Gaming** e **Manual**.
- Um único ajuste manual de intensidade para as duas ventoinhas.
- Leitura separada dos RPMs, com temperaturas de CPU e GPU.
- Aba **Sensores** com temperaturas do pacote e núcleos da CPU, SSD NVMe e Wi-Fi, fontes, limites e alertas disponíveis.
- Aba **Bateria** com carga, tensão, corrente, capacidade e energia informadas pelo sistema.
- Consulta do brilho atual da tela e do estado dos rádios Wi-Fi e Bluetooth.
- Interface responsiva, sem executar a janela como administrador.
- Serviço habilitado automaticamente na instalação, com proteção térmica no modo manual.
- Versão instalada e botão de atualização sempre visíveis na tela principal.
- Consulta de atualizações a cada abertura da interface, com aviso de versão pendente e instalação somente por Atualizar agora.
- Verificação e instalação pelo terminal com `aero16ctl check-updates` e `aero16ctl update`.
- Instalação, atualização e remoção gerenciadas pelo sistema de pacotes.

## Compatibilidade

| Componente | Versão validada / alvo |
| --- | --- |
| Notebook | **GIGABYTE AERO 16 KE5** |
| Identificação | **P86VE** |
| BIOS | **FB12** |
| Arquitetura | **x86_64 / amd64** |
| DEB | Ubuntu/Kubuntu **24.04+**, Debian **13+** |
| RPM | Fedora **44+** |
| Interface | Wayland e X11 |
| Sistema | systemd, D-Bus e módulo de kernel `ec_sys` |

O hardware foi testado em um Aero 16 KE5 com Kubuntu. As verificações de pacotes em outras distribuições não equivalem à validação física em todos os notebooks. Outros modelos ou versões de BIOS são recusados antes do acesso ao EC. O suporte ao Aero 15 não faz parte deste projeto.

O acesso ao EC depende de `ec_sys`, debugfs e das permissões de segurança do kernel. A aplicação não altera o BIOS, não desativa Secure Boot e não instala um driver externo. O controle de hardware é experimental; o software é distribuído sem garantia, conforme a [licença](LICENSE).

## Instalação

Baixe o pacote da sua distribuição em **[Releases](https://github.com/rhafaelcm/aero16-control-center-linux/releases)**. Não é necessário instalar Rust para usar os pacotes.

### Ubuntu, Kubuntu e Debian

```bash
sudo apt install ./aero16-control-center-linux_1.2.2_amd64.deb
```

### Fedora

```bash
sudo dnf install ./aero16-control-center-linux-1.2.2-1.x86_64.rpm
```

O pacote instala a aplicação no menu como **Aero 16 Control Center**, seu ícone e o serviço **`aero16-control-center-linux.service`**. Na primeira instalação o serviço é habilitado no boot e iniciado. A interface não abre automaticamente durante a instalação.

A política de controle autoriza `root` e administradores: grupo `sudo` no DEB e grupo `wheel` no Fedora. Não é necessário executar a interface inteira com `sudo`.

Se você usa a instalação manual antiga deste desenvolvimento, siga a [migração](docs/MIGRATION.md) para evitar dois serviços ou atalhos concorrentes.

## Uso

Abra **Aero 16 Control Center** pelo menu de aplicativos ou execute:

```bash
aero16-control-center-linux
```

Escolha o perfil e clique em **Aplicar perfil**. No Manual, a intensidade vai de 0 a 100 e é aplicada às duas ventoinhas juntas. O valor 0 representa a menor intensidade permitida, não um comando de desligamento. Os RPMs podem diferir mesmo com comandos iguais.

Quiet, Normal e Gaming selecionam flags do firmware: a aplicação não cria curvas próprias para esses perfis. Quiet pode reduzir ou interromper as ventoinhas conforme o firmware. Sua curva completa e seu impacto no desempenho ainda não foram caracterizados.

As abas **Sensores** e **Bateria** consultam as interfaces de leitura do Linux, sem executar métodos ACPI ou escrever no EC. As leituras adicionais continuam funcionando quando o serviço de ventilação está desconectado. Sensores ausentes aparecem como indisponíveis; a tela indica quando uma coleta fica atrasada. O estado de rádio habilitado não significa conexão a uma rede ou dispositivo.

Capacidades da bateria são valores informados pelo firmware. Quando necessário, a energia é calculada a partir da carga elétrica e da tensão nominal. Ciclos, temperatura e desgaste ainda não foram validados neste BIOS. O controle de iluminação do teclado, o limite de carga e outras escritas de firmware aguardam validação descrita no [relatório da investigação](docs/FIRMWARE-VALIDATION-AERO-16-KE5.md).

Fechar a janela mantém o perfil aplicado. Parar o serviço restaura o estado capturado quando ele iniciou. Durante o modo Manual, o daemon verifica as temperaturas e tenta devolver o controle ao perfil Gaming se CPU/GPU atingir 90 °C ou houver uma falha de leitura relevante. Essa verificação não substitui a proteção do firmware.

### Terminal e serviço

```bash
aero16ctl status
aero16ctl status --json
aero16ctl quiet
aero16ctl normal
aero16ctl gaming
aero16ctl manual 50

systemctl status aero16-control-center-linux.service
sudo systemctl restart aero16-control-center-linux.service
journalctl -u aero16-control-center-linux.service -b
```

As configurações são estados do EC em execução; não há garantia de persistência após desligamento ou reinicialização. O serviço não reaplica automaticamente o último modo manual no boot.

## Atualizações

A barra fixa no topo mostra **Versão instalada**, **Verificar atualizações** e, quando há versão nova disponível, **Atualizar agora**. Consultar apenas informa o resultado. Download, autenticação e instalação só começam quando o usuário clica em **Atualizar agora**. A área **Sobre** exibe detalhes e notas da versão.

Cada abertura da interface faz uma consulta, sem intervalo normal entre consultas bem-sucedidas. Trocar de aba, abrir Sobre ou restaurar a janela não provoca outra consulta; o botão **Verificar atualizações** permite consultar novamente. Pausas por falhas ou limitações do servidor são respeitadas, inclusive entre reaberturas. Não há verificador de atualizações no login nem quando a interface está fechada.

Também é possível usar o terminal, sem abrir a interface ou conectar ao serviço de ventilação:

```bash
# Consulta e imprime JSON; não instala:
aero16ctl check-updates
# Consulta e solicita instalação da versão mais recente:
aero16ctl update
# Autenticação inteiramente pelo terminal:
sudo aero16ctl update
```

Executar `update` é a solicitação explícita de instalação. Sem privilégios, o Linux solicita autenticação; com `sudo`, o mesmo auxiliar é executado diretamente. Se a versão atual já for a mais recente, o comando encerra com sucesso sem instalar. Cancelamentos e falhas retornam erro, sem nova tentativa automática.

O aplicativo consulta o manifesto estático em **[update.json](https://github.com/rhafaelcm/aero16-control-center-linux/releases/latest/download/update.json)**. A interface e o auxiliar administrativo não usam a API REST do GitHub nem precisam de token. Esse endereço usa o formato de [download da última release documentado pelo GitHub](https://docs.github.com/en/repositories/releasing-projects-on-github/linking-to-releases); o conteúdo JSON é um formato versionado deste projeto.

O auxiliar baixa novamente o manifesto, fixado à tag solicitada, sem confiar em URLs ou hashes enviados pela interface. Ele busca o pacote exclusivamente nos Releases deste projeto, confere nomes, tamanhos, SHA-256 e `SHA256SUMS`, valida identidade, arquitetura e versão, e chama `apt` ou `dnf`. Após a autenticação, o processo não exige comandos no terminal. Uma falha de consulta não interrompe o controle das ventoinhas. Uma consulta antiga em cache não inicia a instalação, e atualizações concorrentes são bloqueadas.

Versões até 1.2.0 ainda usam a API anterior. Se o GitHub estiver bloqueando suas consultas, a primeira instalação de uma versão com esse fluxo precisa ser feita pelo pacote baixado no navegador; a correção passa a valer após essa atualização. Não é necessário um arquivo `.zsync` para este fluxo.

A instalação de atualizações pela interface ou CLI exige uma primeira instalação por DEB/RPM. A instalação manual legada chamada **Aero Control** não contém esses componentes. Faça a [migração inicial](docs/MIGRATION.md) para usar esse fluxo. Após uma atualização, o aplicativo reabre automaticamente para carregar a nova interface; se isso falhar, a janela oferece **Reabrir aplicativo**.

Desde a 1.2.2, o pacote remove o autostart antigo. O argumento `--background-update` não existe mais; entradas pessoais antigas com esse argumento encerram com erro, sem abrir a interface ou consultar a rede. O serviço de ventilação continua independente e pode iniciar no boot.

Origem oficial: **https://github.com/rhafaelcm/aero16-control-center-linux/releases**.

## Remoção

```bash
# Ubuntu/Kubuntu/Debian
sudo apt remove aero16-control-center-linux
# Para remover também o cache administrativo:
sudo apt purge aero16-control-center-linux

# Fedora
sudo dnf remove aero16-control-center-linux
```

A remoção para e desabilita o serviço, remove a unidade, os executáveis, a política D-Bus e o atalho pertencentes ao pacote. Arquivos pessoais e outros aplicativos não são removidos. Em atualizações, as escolhas administrativas de habilitação do serviço são preservadas.

## Compilação e desenvolvimento

Requer Rust **1.96**, compilador C/C++, CMake, `pkg-config` e cabeçalhos de D-Bus. No Ubuntu:

```bash
sudo apt install build-essential cmake pkg-config libdbus-1-dev libxkbcommon-dev dpkg-dev python3
cargo build --release --locked --features gui --bins --jobs 2
cargo test --locked --features gui --lib --bins
cargo clippy --locked --features gui --lib --bins -- -D warnings
```

Para gerar pacotes, instale também `rpm`/`rpmbuild` quando necessário:

```bash
./scripts/build-packages.sh deb
./scripts/build-packages.sh rpm
```

Os artefatos ficam em `dist/`. Para redistribuição, use os pacotes do Actions, compilados sobre as bases documentadas; um DEB compilado localmente pode exigir bibliotecas mais novas que as do Ubuntu 24.04.

- [Detalhes do hardware e dos testes](docs/AERO-16-KE5.md)
- [Migração da instalação manual](docs/MIGRATION.md)
- [Processo de publicação](docs/RELEASING.md)
- [Histórico de versões](CHANGELOG.md)

## Créditos e licença

- **[mjguynn/a15kb](https://github.com/mjguynn/a15kb)**: implementação original e arquitetura de serviço/cliente.
- **[tangalbert919/p37-ec-aero-15](https://github.com/tangalbert919/p37-ec-aero-15)**: análise de registradores referenciada pelo projeto original.
- **Rhafael da Costa Martins / rhafaelcm**: adaptação para Aero 16, interface e distribuição deste projeto.

Licença **MIT**. Veja [LICENSE](LICENSE) para os avisos de copyright e as condições completas.
