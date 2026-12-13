# Hardware: Aero 16 KE5 / P86VE / BIOS FB12

A versão 1.0.0 reconhece apenas esta identificação DMI. Não representa uma
promessa de compatibilidade com todos os Aero 16. O acesso usa o módulo nativo
`ec_sys`; não há driver WMI externo neste pacote.

## Evidência dos registradores

Os campos foram conferidos na DSDT FB12, região
`\_SB.PC00.LPCB.ECDV.ECF2` (EmbeddedControl, base 0, tamanho 256).
SHA-256 da DSDT analisada:
`15fc723daea1aec690546650bd22e03f7d853450782dc2772ff937570b0e6fbe`.

| Função | Campo | Endereço / bit |
| --- | --- | --- |
| Subtipo fixo | ADJF | 0x06 / 4 |
| Quiet | CRAF | 0x08 / 6 |
| Override de ventilação | TFAN | 0x0A / 0 |
| Gaming | FANB | 0x0C / 4 |
| Modo personalizado | GFAN | 0x0D / 0 |
| Curva por etapas | TENF | 0x0D / 7 |
| Temperaturas CPU/GPU | TCPU/TGP1 | 0x60 / 0x61 |
| Comandos correspondentes a RPM1/RPM2 | FAN2/FAN1 | 0xB1 / 0xB0 |
| Leituras de RPM | RPM1/RPM2 | 0xFC–0xFD / 0xFE–0xFF |

O firmware expõe os campos por métodos WMI, mas o programa atual usa EC direto.
O modo fixo necessita de ADJF e GFAN, com TENF desativado. As escritas preservam
os bits vizinhos. Há snapshot e restauração dos flags e comandos ao encerrar o
daemon. A atribuição física das ventoinhas à CPU/GPU não foi estabelecida.

A inversão dos canais foi demonstrada por testes assimétricos: comando bruto
B0=180/B1=115 produziu médias RPM1/RPM2 de 3695,8/4947,2; a inversão produziu
4997,6/3646,8. A API mantém a ordem dos canais de leitura. A interface usa apenas
o comando conjunto e não permite ajustes independentes.

## Escala e proteções

A interface converte a intensidade de 0–100 pela fórmula interna
`0.30 + 0.70 * intensidade / 100`. O daemon valida os limites e arredonda para
cima na escala inteira de 0–229. A conversão inversa considera essa quantização.
Não se trata de calibração dos RPMs máximos.

No Manual, o daemon monitora uma vez por segundo e tenta retornar ao Gaming em
90 °C ou diante de leituras relevantes inválidas. Snapshot e limpeza são medidas
de software; SIGKILL, falhas de kernel e perda de energia não executam limpeza
em userspace. Não substituem a proteção térmica do próprio firmware.

## Testes físicos registrados

- Comandos lógicos 180/115: médias 5014,6/3651,6 RPM; inversão: 3690,8/4938,0 RPM.
- Interface com comando anterior 70/50: aproximadamente 4637/3660 RPM; retorno
  ao firmware confirmado.
- Carga limitada: 2 e 4 processos a cerca de 60% de duty por processo, 30 s por
  etapa, com comandos de 80% do EC. Máximas EC CPU 49 °C, coretemp 50 °C, GPU
  46 °C, sem falhas ou parada de fan. Não é um estresse completo de CPU/GPU.
- Quiet mantido por cinco segundos em repouso. As fans desaceleraram, incluindo
  leitura zero; o EC também reportou valores transitórios exatos de 7000 RPM,
  que não foram confirmados como velocidades físicas reais.
- Intensidade atual 0: comandos brutos 69/69, cerca de 2484/2469 RPM após 5 s.
- Intensidade atual 50: comandos brutos 149/149, cerca de 4400/4364 RPM após 5 s.
- Máximas durante Quiet/Manual: CPU 51 °C, GPU 47 °C. Gaming restaurado ao final.

Não foram caracterizados carga máxima prolongada, suspensão/retomada, outras
versões de firmware ou o impacto de desempenho completo do Quiet.

## Diagnóstico

Com o serviço parado, um diagnóstico de leitura pode ser executado com:

```bash
sudo /usr/libexec/aero16-control-center-linux/daemon --diagnose
```

Com o serviço ativo, prefira `aero16ctl status`. Testes de EC com escrita são
opcionais e exigem o hardware exato. Dumps locais ficam ignorados em
`diagnostics/local/`; não publique dumps completos de firmware ou identificadores
pessoais. Consulte também a documentação original do
[mjguynn/a15kb](https://github.com/mjguynn/a15kb) e a análise de registradores que
ela referencia.
