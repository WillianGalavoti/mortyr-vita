# 11. Desempenho no PC (base para o Vita)

Medido em 2026-12-24, versão 1.0, 1920x1080, com objetos, painel, arma, luz, reflexos e recorte por PVS. Sem vsync.
PC: Ryzen 5 3600, Radeon RX 6600M, Windows 11.

```text
mortyr-pc --tamanho 1920x1080 --jogador --nivel N --benchmark 300
```

O `--benchmark` acha os 5 lugares com mais triângulos visíveis do nível, mede cada um em 8 direções e depois mede 200 tiques do jogo.

| nível | pior quadro | fps | triângulos no pior lugar | tique típico | pior tique |
|---|---|---|---|---|---|
| 36 | 0,94 ms | 1066 | 20 342 | 0,02 ms | 1,62 ms |
| 30 | 0,90 ms | 1106 | 20 319 | 0,05 ms | 2,69 ms |
| 22 | 0,76 ms | 1323 | 16 531 | 0,02 ms | 0,08 ms |
| 10 | 0,69 ms | 1450 | 16 624 | 0,04 ms | 0,67 ms |
| 13 | 0,63 ms | 1593 | 13 204 | 0,05 ms | 0,44 ms |
| 7 | 0,62 ms | 1617 | 23 129 | 0,03 ms | 1,29 ms |
| 39 | 0,59 ms | 1685 | 24 821 | 0,04 ms | 1,26 ms |
| 11 | 0,61 ms | 1650 | 22 122 | 0,19 ms | 0,67 ms |

Os outros níveis de campanha ficam abaixo de 0,65 ms. O multijogador 40 deu um pico isolado de 1,46 ms.

O que isso diz para o Vita:
- **Triângulos:** até 25 mil visíveis pelo PVS (sem contar os modelos), mais o dobro da cena onde há piso espelhado.
- **Lógica:** um tique cabe em 0,2 ms no PC. Os picos de até 2,7 ms são de um tique isolado; a causa não foi separada.
- **Memória e placa não foram medidas.** O PC é rápido demais para prever o Vita: o que vale daqui são as contagens.
- Se faltar desempenho lá: `reflexos = nao` primeiro (evita desenhar a cena duas vezes).
