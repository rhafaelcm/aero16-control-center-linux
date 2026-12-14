# Validação de firmware e sensores — AERO 16 KE5

Data: 13 de dezembro de 2026. Equipamento: GIGABYTE AERO 16 KE5,
P86VE, BIOS FB12. Aplicação instalada: 1.1.0. Kernel observado:
7.0.0-48-generic. Bateria original, conforme informação do proprietário.

Este relatório complementa a investigação estática da DSDT e de 24 SSDTs.
Os resultados se aplicam ao equipamento e BIOS acima; não constituem uma
validação de outros modelos AERO ou de outras versões de firmware.

## Resultado principal

Há interfaces utilizáveis para ampliar bastante o monitoramento. O Linux já
fornece temperaturas dos núcleos, SSD e Wi-Fi, informações de bateria e brilho
da tela. Leituras selecionadas dos métodos AML usados pelo WMI concordaram
com os campos correspondentes do EC.

O sensor de luz apresentou resposta compatível com o teste de cobrir e
descobrir a região superior da tela, mas a escala não foi calibrada. O ajuste
de iluminação do teclado aceitou e devolveu o valor enviado, sem mudança
visual confirmada. A iluminação estava acesa mesmo com KBLL em zero.
Portanto, esse método ainda não é um controle de brilho validado.

Política de carga, alimentação USB em suspensão, Win Lock e potência NVIDIA
continuam exigindo investigação antes de disponibilizar botões de ajuste.
Não foram executadas escritas nesses recursos.

## Método, evidências e limites

A análise combinou código AML desassemblado, sysfs, UPower, consultas
selecionadas do driver NVIDIA, descritores HID já disponíveis no sysfs e o
depurador AML nativo do kernel, usando `acpidbg -b`. Não foi instalado um
driver WMI alternativo nem usado o projeto `gigabyte-laptop-wmi`.

Os acessos a EC para diagnóstico abriram o arquivo com `O_RDONLY` e leram
somente offsets selecionados. As consultas ACPI foram escolhidas após
inspeção do ramo correspondente no AML. Não houve varredura de IDs ou de
valores de comandos. As amostras de fontes diferentes não são simultâneas,
nem constituem uma captura atômica do EC.

As duas únicas sequências de escrita intencional desta investigação foram
no ramo `WMBD 0xF6`, limitado pelo AML a atribuir KBLL e devolver KBLL:

1. Ler o valor original, zero; enviar um; aguardar aproximadamente oito
   segundos com leituras; restaurar zero e verificar.
2. Repetir zero → um por aproximadamente quinze segundos → zero, a pedido
   do proprietário, que acompanhou visualmente essa repetição.

Os scripts possuem restauração em `finally` e tratamento de SIGINT/SIGTERM;
isso não garante restauração em queda de energia ou SIGKILL. Nos dois testes
concluídos, a restauração foi confirmada. Os bytes de controle das ventoinhas
acompanhados em 0x06, 0x08, 0x0A, 0x0C e 0x0D permaneceram iguais antes e
depois de cada teste. Não houve teste de estresse, suspensão ou reinicialização.

Não executamos consultas identificadas como capazes de escrever em outros
registradores ou acionar SMI, incluindo WMBC 0x61, 0x63 e 0x68, nem a
consulta 0x03, que envia notificação. Não foram usados comandos HID de saída
ou de feature. Não se alteraram política de carga, rádios, limites de potência
ou perfis de ventilação.

### Índice das evidências locais

Os arquivos brutos ficam em `diagnostics/local/firmware-runtime/`, ignorado
pelo Git. Os caminhos abaixo são relativos a essa pasta.

| ID | Arquivo | Conteúdo |
|---|---|---|
| E01 | `baseline-linux.json` | Bateria, backlight, hwmon, zonas térmicas, rfkill e runtime PM |
| E02 | `upower.json` | Propriedades selecionadas da bateria, sem número de série |
| E03 | `root-inventory.json` | Disponibilidade do depurador e primeira captura EC selecionada |
| E04 | `acpi-read-results-prefixed.jsonl` | 29 consultas AML com argumentos hexadecimais explícitos |
| E05 | `visual-observation-1.jsonl` | 180 amostras de KBLL e dos bytes de luz |
| E06 | `keyboard-minimum-test.jsonl` | Primeiro teste de escrita e restauração |
| E07 | `keyboard-repeat-test.jsonl` | Repetição, leitura de retorno e restauração |
| E08 | `user-observations.json` | Bateria original, observações visuais e teste de cobertura |
| E09 | `nvidia-readonly.csv` | Telemetria NVIDIA sem alteração de parâmetros |
| E10 | `nvidia-powerd-existing.log` | Mensagens já existentes do serviço NVIDIA |
| E11 | `hid-descriptors-readonly.json` | Descritores HID, hashes e estrutura dos relatórios |
| E12 | `final-ec-snapshot.json` | Captura final: KBLL zero e demais campos selecionados |

Os primeiros ensaios do depurador sem prefixo `0x` retornaram zeros e não
servem para validar os getters pretendidos. Foram mantidos como histórico
em `acpi-read-results.jsonl` e `acpi-first-keyboard-read.txt`, mas excluídos
das conclusões. E04 usa argumentos explícitos, por exemplo `0xE1`, e obteve
42 para a temperatura da CPU, coerente com o EC e o serviço existente.

A DSDT de referência está em `diagnostics/local/dsdt.dsl`; seu binário tem
SHA-256 `15fc723daea1aec690546650bd22e03f7d853450782dc2772ff937570b0e6fbe`.
Os SSDTs e o relatório estático estão em
`diagnostics/local/firmware-readonly/`.

## Transporte ACPI/WMI

O firmware expõe os GUIDs `ABBC0F6F-8EA1-11D1-00A0-C90629100000`
(BC/WMBC) e `ABBC0F75-8EA1-11D1-00A0-C90629100000` (BD/WMBD).
Eles foram encontrados sem driver vinculado. O módulo `gigabyte-wmi`
disponível anuncia outro GUID, destinado a outra interface.

As chamadas desta investigação avaliaram diretamente
`\_SB.PC00.AMW0.WMBC` e, somente para KBLL, `WMBD`, através do depurador
AML. Isso confirma a execução dos ramos subjacentes, mas não valida um
futuro driver de transporte WMI. O depurador é ferramenta de diagnóstico;
não deve virar dependência de execução da aplicação instalada.

| Getter WMBC | Retorno observado | Interpretação permitida |
|---|---|---|
| 0x64 / 0x65 | 0 / 97 | Campos brutos de política e limite de carga |
| 0xF6 | 0 antes/depois; 1 durante o teste | Campo KBLL; efeito físico não confirmado |
| 0xC1 / 0xC2 | 1 / 1 | Flags Bluetooth/Wi-Fi coerentes com rádios desbloqueados |
| 0x7A / 0x7B | 0 / 0 | Flags USB S3/S4; comportamento das portas não testado |
| 0x81 | 0 | Campo FESC; não comprova Fn Lock |
| 0x6E / 0x6D | 0 / 170 | Bytes CYC1/CYC2; contagem de ciclos não validada |
| 0xE1 / 0xE2 / 0xE3 | 42 / 38 / 0 | CPU e GPU coerentes; terceiro canal sem leitura útil validada |
| 0xE4 / 0xE5 | 0x3D08 / 0x0B08 | Requerem troca de bytes para 2109 / 2059 RPM |
| 0xE7 | 0 | Campo DBAC da política NVIDIA; não é potência em watts |
| 0xF7 | 0 | Retorna apenas LUXM, que permaneceu zero, e perde a variação observada |

## Bateria: telemetria confirmada e controle pendente

Fontes: E01–E04 e E12. Leituras de capacidade e tensão do EC concordam
com as interfaces Linux, considerando unidades e momentos de coleta.

| Informação | Resultado | Qualidade / uso proposto |
|---|---|---|
| Presença / estado | Presente, conectada à tomada, cheia, 100% | Disponível pelo Linux/UPower |
| Carga de projeto / plena / atual | 6514 / 6514 / 6514 mAh | Valores informados pelo firmware |
| Tensão nominal | 15,2 V | Usada na estimativa de energia nominal |
| Tensão atual | Cerca de 16,90–16,96 V | Varia conforme a amostra |
| Corrente | 0–152 mA nas amostras | Sem ensaio de descarga; sinal/convenção ainda merece validação |
| Energia plena e de projeto | 99,0128 Wh no UPower | Coerente com 6,514 Ah × 15,2 V |
| Ciclos | sysfs 0; UPower -1; EC bytes 0x00 / 0xAA | Tratar como desconhecido |
| Temperatura | BTEM 3064–3072; UPower 0 °C | Unidade de BTEM ainda inferida; UPower zero sem leitura útil confirmada |
| Política / limite | BCPS 0; BCPC 97 | Leitura confirmada, significado e efeito não validados |

Igualdade entre capacidade plena e capacidade de projeto não comprova uma
bateria sem desgaste. O proprietário confirmou que ela é original; não há
evidência independente de saúde de 100%. A interface pode apresentar as
capacidades e uma razão explicitamente identificada como informada pelo
firmware, sem afirmar ausência de desgaste.

Não interpretar `00 AA` como um inteiro de 43520 ciclos: os campos são
separados e o UPower informa indisponibilidade. O significado de 0xAA não
foi estabelecido. BTEM é compatível com a convenção de décimos de kelvin
(aproximadamente 33,25–34,05 °C), mas essa conversão ainda precisa de
corroboração; não deve aparecer como sensor validado por enquanto.

O campo BCPC 97 não prova um limite ativo de 97%. A bateria estava em 100%
e o significado de BCPS permanece desconhecido. Não existem atributos
padrão de threshold de carga no sysfs observado. Antes de testar ajustes,
é necessário mapear os valores pelo software oficial/documentação e
acompanhar um ciclo de carga controlado, incluindo restauração e
persistência. Nenhuma política de carga foi escrita neste ensaio.

## Iluminação do teclado: método responde, luz não acompanha

Fontes: E04–E08 e E11–E12. A ficha oficial especifica iluminação branca.
O proprietário informou que Fn+Espaço uma vez não produziu mudança visível.
Durante a captura inicial, KBLL permaneceu zero.

No teste de escrita 0 → 1 → 0, a atribuição foi confirmada tanto pelo getter
quanto por leitura direta do byte D7 do EC. A primeira observação visual
ficou inconclusiva porque o proprietário pediu repetição. Na repetição de
quinze segundos, ele confirmou que não houve mudança visível. Depois,
confirmou que a iluminação estava acesa. Assim, KBLL zero não significa
fisicamente desligado neste equipamento/estado.

Foi identificado `GIGABYTE USB-HID Keyboard`, VID:PID `1044:7a3a`, com
quatro interfaces HID ligadas a `hid-generic`. Os descritores efetivamente
lidos têm 75, 34, 253 e 31 bytes. Há páginas de uso de fabricante FF00/FF01
com relatórios de saída de 64 bytes; na FF01 também existe feature de 8
bytes. Outro descritor anuncia feature ID 0x5A de 16 bytes na página FF89.
Isso identifica caminhos candidatos, sem revelar o protocolo de iluminação.

O tamanho anunciado pelo arquivo sysfs não foi usado como tamanho do
descritor: foram contados os bytes efetivamente lidos. Nenhum relatório HID
foi enviado ou solicitado ao dispositivo. Os LEDs padrão da página 0x08
não comprovam controle da iluminação das teclas.

Hipóteses ainda abertas: escala de KBLL diferente de 0/1, campo legado sem
efeito neste modelo, condição adicional ou controle por outro controlador.
Não escolher uma delas como conclusão nem experimentar valores arbitrários.
O próximo ensaio deve partir de um comando conhecido: análise do utilitário
oficial ou captura consentida de uma mudança de brilho nele. O descritor
sozinho não autoriza deduzir um pacote de escrita.

## Luz ambiente: resposta qualitativa observada

Fontes: E03–E05 e E08. O dispositivo `\ALSD` tem `_STA = 0`, portanto
não fica disponível pela interface ACPI padrão. Apesar disso, o método
auditado `_ALI` retorna `LUXL + 256 × LUXH`, sem escrita explícita nesse ramo.
O getter WMBC 0xF7 retorna apenas LUXM e não serve para essa leitura completa.

Nas 180 amostras, a leitura ficou inicialmente em 78–79, caiu até 55 na
sessão em que o proprietário cobriu a região superior da tela e voltou a
78–79. LUXM e LUXH permaneceram zero. A execução de `_ALI` também retornou
79, coerente com os bytes do EC.

O comportamento é consistente com um sensor que responde à iluminação.
O manual oficial identifica uma área de sensor de luz no desenho do notebook;
um próximo ensaio deve usar essa localização, em vez de pressupor que o
sensor fica junto da webcam.
Não houve marcador sincronizado de cada gesto, instrumento de referência,
teste de linearidade ou determinação exata da posição do sensor. A queda
parcial também pode envolver cobertura incompleta ou luz indireta. Portanto,
há validação qualitativa, sem calibração absoluta. Uma futura apresentação
pode usar “leitura de luz ambiente — experimental”; a unidade lux deve ser
identificada como a unidade prevista pela interface, ainda sem calibração
independente. Brilho automático exige ensaio próprio, filtragem, histerese e
opção de desligar, respeitando o controle de brilho já existente do desktop.

## Temperaturas e ventoinhas

Fontes: E01, E03–E04 e E12, com código de DSDT/SSDT8 para os fallbacks.
Valores abaixo são amostras em baixa carga, não máximos de teste de estresse.

| Fonte | Amostra | Destino recomendado |
|---|---|---|
| `coretemp`, pacote | 39 °C; outra interface do pacote 40 °C | Temperatura principal da CPU com fonte explícita |
| `coretemp`, núcleos | 14 canais de núcleos, 36–39 °C | Detalhes por núcleo |
| EC/WMBC CPU e `TCPU_PCI` | 42 °C | Sensor do fabricante, separado do pacote |
| NVIDIA / EC GPU | 39 / 38 °C | GPU; fontes e instantes diferentes |
| EC TGP2 | 0 | Sem leitura útil validada; não mostrar como GPU a 0 °C |
| SSD NVMe, Composite | 27,85 °C | Temperatura de armazenamento |
| `iwlwifi` | 43 °C | Temperatura do adaptador Wi-Fi |
| ACPI `DGPU` | 26,85 °C | Excluir da temperatura principal: coincide com fallback |
| `acpitz` | 27,8 °C | Não promover a temperatura real sem validar o caminho |
| `INT3400 Thermal` | 20 °C | Origem física não estabelecida |
| Ventoinhas 1 e 2 | Cerca de 2100 / 2060 RPM | Manter leituras individuais e controle conjunto |

O `coretemp` forneceu um canal de pacote e quatorze de núcleos; os rótulos
não são consecutivos (Core 0, 4, 8, 12, 16, 20 e 24–31). Não usar o maior
índice como contagem de núcleos. Os limites críticos expostos eram 100 °C,
com alarmes críticos zero nas amostras.

O SSD expôs limite superior de 83,85 °C e crítico de 88,85 °C, com alarme
zero. O atributo mínimo de -20,15 °C é um limite, não uma medição atual ou
uma mínima histórica. Não foram coletados contadores SMART de desgaste.

Em `DGPU._TMP`, a DSDT devolve 0x0BB8 quando o caminho H_EC não está
disponível. Isso corresponde exatamente a 26,85 °C na conversão ACPI.
Na zona TZ00 de SSDT8, há retornos constantes de 0x0BB8 e 0x0BC2; este
último corresponde aos 27,85 °C nominais que o kernel expôs arredondados
como 27,8 °C. Sem observar a seleção do ramo, classificar `acpitz` como
suspeito de fallback, não como sensor independente validado.

Há uma diferença de ordem de bytes que precisa ser preservada: a leitura
física de RPM no EC é big endian, enquanto o inteiro Field devolvido pelo
AML exige troca de bytes. Em E04, 0x3D08 → 0x083D → 2109 RPM e
0x0B08 → 0x080B → 2059 RPM. Não aplicar essa troca genericamente aos
campos de bateria, que concordaram com little endian.

## NVIDIA e Dynamic Boost

Fontes: E09–E10, leituras Name de NPCF em E04 e SSDT16. A RTX 3060 Laptop
GPU, driver 595.112.07, estava em P8, utilização 0%, temperatura 39 °C,
6144 MiB totais e 26 MiB usados. Frequências: 210 MHz de gráficos e
405 MHz de memória. O consumo amostrado foi aproximadamente 10,25 W.

O driver informou limite padrão de 90 W, máximo de 105 W e limite atual
indisponível. Esses valores são propriedades reportadas pelo driver; não
provam que o usuário possa selecionar qualquer potência dessa faixa.

Os Names de NPCF retornaram ACBT=0, DCBT=0, DBAC=0, DBDC=1,
AMAT=120, AMIT=65416, ATPP=360 e DTPP=0. Os valores coincidem com
inicializadores presentes no SSDT. Não atribuir watts a eles: unidade,
sinal, validade e negociação com o driver não foram estabelecidos.

O serviço `nvidia-powerd` estava ativo, mas os logs já continham mensagens
de desativação do controlador DC pelo SBIOS e `NvPcfApi is not initialized`.
Logo, serviço ativo não comprova Dynamic Boost funcional. As mensagens
antecedem os ensaios desta investigação e não demonstram causalidade por
essas leituras. Não houve chamada de ajuste NPCF/DSM nem escrita de limite.

Consultar NVIDIA pode despertar a GPU ou impedir economia de energia.
Ela já estava ativa na captura inicial, mas a futura telemetria deve
considerar esse efeito: consultar sob demanda, limitar a frequência e
mostrar “em repouso”/“indisponível” quando apropriado.

## Outros recursos

| Recurso | O que foi validado | O que permanece pendente |
|---|---|---|
| Brilho da tela | `intel_backlight`: 236 de 400; valor real também 236 | Escrita e efeito visual não testados neste ensaio; 59% é razão do valor bruto, não luminância |
| Wi-Fi e Bluetooth | Getters em 1, rfkill sem bloqueio de software/hardware | Sem alternar rádios; preferir interface padrão rfkill em futura integração |
| USB em S3/S4 | Flags consultáveis, ambas zero | Portas afetadas, modos de suspensão, efeito e persistência |
| Win Lock | WINK zero lido diretamente | Setter envolve também escrita DBG8 em SystemIO; não foi executado |
| Possível Fn Lock | Nenhuma comprovação | O nome FESC não basta; o manual associa Fn+Esc a ventilação máxima |

Não foi demonstrado suporte utilizável a RGB, MUX, undervolt ou overclock.
O manual do Control Center cobre uma família de máquinas; seus controles
não estabelecem, por si só, protocolo ou suporte físico neste modelo.

## Estado final observado

KBLL foi restaurado a zero nas duas sequências e permaneceu zero na captura
final E12. A iluminação continuava acesa conforme relato do proprietário.
BCPS/BCPC permaneceram 0/97; não houve escrita nesses campos.
Os campos acompanhados de ventilação permaneceram iguais antes/depois dos
testes, e a consulta do serviço continuou indicando Gaming, cerca de
42 °C/38 °C e 2099/2059 RPM na verificação posterior.

O serviço `aero16-control-center-linux.service` permaneceu ativo e habilitado;
`a15kb.service` continuou não encontrado/inativo. Esta investigação não
modificou código executável, pacote instalado, serviço ou configuração de
inicialização. Nenhuma nova versão foi compilada, instalada ou publicada.

## Plano de ação proposto

### 1. Ampliar a telemetria pelas interfaces Linux existentes

Primeira entrega: painel de bateria e detalhes térmicos. Usar UPower/sysfs
para bateria; hwmon para pacote, núcleos, NVMe e Wi-Fi; preservar as duas
rotações individuais e um único controle das ventoinhas. Mostrar capacidade,
estado de carga, conexão à tomada, tensão e energia com unidades corretas.
Não apresentar ciclos ou temperatura da bateria como validados neste BIOS.

Critérios de aceite: fontes identificáveis; campos ausentes apresentados
como indisponíveis; alarmes separados de limites e de temperaturas; ausência
de duplicação enganosa das zonas de fallback. Identificar sensores por
dispositivo, driver e canal, sem fixar `hwmonN` ou `thermal_zoneN`.

### 2. Definir um modelo de leitura com qualidade e procedência

Cada medição deve carregar identificador estável, nome, unidade, valor
opcional, origem, horário da coleta, validade e situação experimental.
Zero numérico e dado indisponível precisam ser distintos. Leituras antigas
devem expirar; permissões insuficientes e falhas de coleta não devem virar
zero. Registrar limites em campos próprios, sem tratá-los como medições.

Preferir fontes padronizadas sem privilégio. Leituras EC necessárias devem
ser centralizadas no serviço existente, com intervalos limitados e
serialização junto ao acesso já existente das ventoinhas. A interface não
deve abrir o EC nem executar o depurador. Nenhuma nova escrita precisa ser
introduzida para entregar esse painel.

Validar conversões e cenários significativos: GPU dormindo, sensor ausente,
enumeração hwmon alterada, leitura vencida, reconexão D-Bus, endian de RPM
e ausência de ciclos. Não criar um método D-Bus genérico de executar ACPI.

### 3. Acrescentar luz ambiente como experimental

Começar com visualização da leitura e histórico curto, sem brilho automático.
Repetir três sequências com marcação de tempo: descoberto, coberto e
descoberto; opcionalmente comparar com instrumento externo. Validar posição,
ruído, escala e retorno ao estado inicial. Só depois avaliar uma integração
opcional de brilho automático que conviva com as políticas do desktop.

### 4. Resolver o protocolo de iluminação do teclado

Analisar o caminho do utilitário oficial ou uma captura consentida de comandos
ao alternar níveis conhecidos, identificando se usa ACPI ou USB HID para
`1044:7a3a`. O protocolo precisa ser ligado a VID/PID e versão adequada,
com comandos de consulta, níveis aceitos e restauração definidos.

Critério para incluir controle: efeito físico confirmado pelo proprietário
em mais de um nível, leitura do estado coerente e restauração verificada.
O resultado atual de KBLL não satisfaz esse critério. Não adotar comandos
de outro teclado apenas por usarem a mesma marca.

### 5. Validar política de carga antes de oferecer ajuste

Mapear BCPS/BCPC por documentação ou mudança conhecida no utilitário
oficial. Registrar valores anteriores e posteriores e distinguir modo de
limiar. Depois, ensaiar um limite documentado com bateria em condição
adequada, acompanhar interrupção/retomada da carga e restaurar o modo
original. Verificar persistência após reiniciar e após desconectar a tomada.
Sem isso, disponibilizar somente telemetria de bateria.

### 6. Tratar recursos restantes em entregas independentes

Integração de brilho da tela e estado de rádios pode aproveitar as interfaces
Linux existentes. Win Lock e USB em suspensão exigem protocolos e ensaios
específicos. Política NVIDIA fica para diagnóstico separado do driver e
Dynamic Boost, sem expor watts derivados dos campos brutos de NPCF.

Antes de liberar qualquer novo ajuste de firmware: associar suporte ao
hardware validado, restringir valores permitidos, implementar restauração
quando aplicável e verificar o efeito físico. Os controles ainda não
validados não devem aparecer como funcionais no front-end.

## Referências externas

- [Depurador AML nativo do kernel Linux](https://cdn.kernel.org/doc/html/latest/firmware-guide/acpi/aml-debugger.html): interface de diagnóstico e modo batch.
- [Linux power supply class, kernel 7.0](https://docs.kernel.org/7.0/power/power_supply_class.html): semântica e unidades das propriedades de bateria.
- [Especificações oficiais da família AERO 16 Intel 12th Gen](https://www.gigabyte.com/br/Laptop/AERO-16--Intel-12th-Gen/sp): inclui KE5 e iluminação branca.
- [Guia oficial do Control Center, versão 1.2](https://download.gigabyte.com/FileList/Manual/VE_ControlCenter_QSG_Manual_v1.2.pdf): contexto dos recursos de bateria, teclado e bloqueios, sem comprovar o protocolo deste equipamento.
- [Manual oficial AERO 16 VE](https://download.gigabyte.com/FileList/Manual/AERO16VE_manual_v2_all.pdf): área do sensor de luz e atalhos Fn+Espaço e Fn+Esc.

As referências explicam interfaces e recursos anunciados; as medições e os
resultados de teste deste relatório vêm das evidências locais acima.
