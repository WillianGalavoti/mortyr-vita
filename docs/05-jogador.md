# 05: Jogador

Estado: movimento, colisão, energia, itens, morte e passagem de nível prontos. Código em `mortyr-engine/src/player.rs` (física) e `mortyr-engine/src/game/` (regras); modo jogador no `mortyr-pc` (F6). Endereços do `Mortyr.exe`.

Unidades: 1 = unidade do mapa; tique = 40 ms (25/s); velocidade em **quartos de unidade por tique**; ângulos de 1024 por volta; z cresce para baixo. Tudo em inteiros, com divisão truncada para zero.

## 1. Ordem de um tique [CONFIRMADO]

1. posição += velocidade/4, por eixo (0x461090);
2. teclas → nova velocidade (0x452520);
3. a colisão corrige a velocidade, que vale no tique seguinte (0x456ad0);
4. sondas de piso (0x4570d0, 0x457250) e profundidade na água (0x49c690).

## 2. Corpo e olho [CONFIRMADO]

- Caixa do ator 0 no ZINF: meia-largura 14×14×32, centro 32 acima dos pés (64 de altura).
- **Agachar**: contador 0x788f30 de 0 a 8 (8 tiques para descer, 8 para subir). Escala de altura e largura: `(c<9 ? 16−c : c)·2/32`, ou seja, metade quando agachado. Teto sobre a cabeça mantém agachado.
- **Olho**: 52 acima dos pés, vezes a escala. Ao correr segue a tabela 0x4c2388 (52 → 44 → 51, 16 tiques).

## 3. Movimento [CONFIRMADO]

`M = max_speed_boh` = 8 no IC.STD.

| situação | máximo (unid./tique) | unid./s |
|---|---|---|
| correndo em pé (padrão do jogo) | 8 | 200 |
| andando em pé, ou correndo agachado | 6 | 150 |
| andando agachado | 4 | 100 |
| na água (profundidade > 0x15) | ×30/40 | |

- Frente e lado são independentes: na diagonal o jogador é mais rápido.
- **Aceleração no chão** = `boh_krok_tarcie` do material sob os pés (`TXMAT.STD`: neve 3, vidro/metal/mármore 6, molhado 5, padrão 8; 2 sem material). O mesmo valor freia ao soltar a tecla.
- **Pulo e queda**: um índice (0x754e98; −1 = no chão) percorre a tabela 0x4c2318 de velocidades verticais:
  `−7 −7 −7 −7 −6 −5 −4 −3 −2 −1 0 1 2 4 6 8 10 12 14 16 18 20 22 24 24 24 24`. Altura do pulo: **49 unidades**. Queda sem pulo começa no índice 12; bater no teto leva ao 11; o limite é 23 (menos na água).
- No ar há controle (±4 por tique) só até o índice 7; depois, só um freio leve.
- **Dano de queda**: `6·(tiques em velocidade máxima − 5)`, se passar de 5. Sai direto da energia, sem passar pela armadura.
- No chão a velocidade para baixo é 8, 2 (subindo) ou 32 (descendo), conforme a soma de 16 amostras do declive.

### 3.1 Água

Voxel com `campo 14 & 3` ≠ 0: 1 água, 2 ácido, 3 lava. Profundidade de 0 a 32 (32 = corpo inteiro). A partir de 0x14 o jogador nada: a inclinação da vista entra no movimento, a aceleração é 2 e o pulo faz subir; encostado numa borda, perto da superfície, salta para fora. [CONFIRMADO]

## 4. Colisão com o mapa [CONFIRMADO]

1. Voxels com a caixa a menos de 20 do jogador; depois faces cuja caixa (03-mapas §3, 0x22 a 0x2D) toca a do jogador.
2. A caixa vai para o espaço da face (`angle_a`, `angle_b`). Centro atrás do plano (< −2): ignora.
3. Contra paredes, a base da caixa sobe 20: é o **degrau máximo de 20 unidades**. Contra rampas, a caixa fica mais estreita.
4. A distância é a menor entre os 8 cantos sobre a face e as 12 arestas que cruzam os lados (0x49eab0).
5. A velocidade na normal não pode passar de `distância − 1` para dentro; se já está enterrado mais de 5, é empurrado a 6 por tique (0x459120).
6. `0x28 ≤ angle_b < 0x200` marca piso; `0x200 ≤ angle_b < 0x3d1` marca teto. Dois empurrões opostos no mesmo eixo o zeram.

Códigos especiais sólidos (0x4c1840): 1001–1010, 1012–1020, 1025 e 1036–1039. Os códigos 1008 e 1016–1018 são esteiras rolantes (0x457f20).

A sonda 16 unidades à frente mantém o jogador "no chão" ao descer degraus de até 20.

## 5. Escolhas do port

- A câmera é interpolada entre dois tiques; a física roda a 25/s como no jogo.
- **Rede de segurança (não existe no jogo):** se o movimento tiraria o centro do corpo de todos os voxels, só a parte do movimento que sai é cancelada; na queda, o limite do mapa vale como piso. (Zerar tudo, como era antes, prendia o jogador no nível 7, além do muro da ferrovia, onde o céu acaba sem piso.) Sem a rede, uma cunha aguda do nível 29 deixava sair do mapa (1 vez em 42 níveis × 6000 tiques). Não se sabe se o original também deixa.
- `--jogador` começa neste modo. `--roteiro frente:25,frente+pulo:1,parado:20` simula teclas (`frente tras esquerda direita pulo agacha anda parado giro=GRAUS`) e mostra o estado a cada passo.
- Teste `tests/player.rs`: 20.000 tiques de caminhada aleatória em cada um dos 42 níveis, sem sair do mapa. Ele não detecta atravessar uma parede interna entre dois voxels.

## 6. Energia, armadura e morte

- **Dano comum (0x491130)** [CONFIRMADO]: com armadura *A* e dano *d*: se `A < d/2`, a armadura zera e a energia perde `d − 2A`; senão a armadura perde `d/2` e a energia `d/4`. A proteção total corta *d* pela metade antes disso.
- **Dano direto na energia** [CONFIRMADO em 0x452520]: queda, ácido, lava e falta de ar.
  - Ácido: 15; lava: 30. No 5º tique depois de entrar (profundidade > 4) e a cada 32 tiques.
  - Água com a cabeça coberta (profundidade > 0x1C): 2, 4, 8 e 16 nos tiques 600, 660, 690 e 720; depois 20 a cada 32 tiques.
- **Morte**: a câmera desce, inclina até 0x78 e, depois de uma espera, atirar recomeça o nível com o que o jogador tinha ao entrar. [CONFIRMADO na queda; a mensagem "press fire to restart" é **escolha**]
- **Tela vermelha**: o original pisca a paleta ao sofrer dano; a intensidade (dano × 32, some 8 por tique) é aproximada. [DERIVADO; força do vermelho é **escolha**]

## 7. Itens

Recolhidos pelo toque (0x45f9a0). Os tipos são os `typ_przedmiotu` do ZINF. [CONFIRMADO]

| tipo | item | efeito |
|---|---|---|
| 8, 9, 10 | chaves dourada, prateada, azul | gastas na fechadura da mesma cor; não passam de nível |
| 0–7, 0x28–0x32 | munição e armas | 06-armas.md |
| 0x10, 0x11 | armadura, vida | somam até 100; com o máximo, o item fica no chão |
| 0x12–0x1B | temporários | vão para o bolso |

**Temporários (0x491200, 0x491760)** [CONFIRMADO]: cada unidade vale **32 tiques** (1,28 s). O item recolhido fica escolhido. Usar gasta tudo o que há no bolso. Mochila, visão noturna, lanterna e infravermelho podem ser desligados, e o que sobrou volta ao bolso. Todos acabam na troca de nível.

| item | efeito | tecla no port |
|---|---|---|
| mochila voadora | com a tecla `booster`, sobe a até 5 por tique e acelera 1 por tique no ar | J liga, V voa |
| visão noturna | só o canal verde da luz | N |
| infravermelho | só o canal vermelho | I |
| lanterna | luz onde o raio bate (10 §5) | L |
| tubo de oxigênio | para o contador de afogamento | Enter |
| *ausweis* (disfarce) | os inimigos não veem o jogador, exceto os de `dobry_wzrok`; um alarme a menos de 512 o anula | Enter |
| traje antiácido | anula o ácido (não a lava); obrigatório no nível 28 | Enter |
| silenciador | tiro sem alerta e a meio volume (06 §5.1) | Enter |
| reforço de arma, proteção total | `bohater_ma_max` 0: não podem ser recolhidos com o ZINF do CD | |

Enter usa o item escolhido; `[` e `]` trocam, como no KEYS.STD.

**Inimigos que largam itens** (`emisja_zapasow`): chance de vida e de armadura, mais um objeto fixo, que pode ser uma chave. No nível 1 a chave dourada vem de um oficial. [CONFIRMADO]

## 8. Gatilhos, zonas e fim de nível

As regras estão em 03-mapas §5.2. No port: fim de nível (1), fim de jogo (18), segredo (2), pássaros (4, 6), dano (10, 11) e fala (16). Um `warunek` do ICE.STD pode travar a saída até que um ator morra ou uma chave seja achada. [CONFIRMADO em 0x457ad0] Os papéis (estado 82) abrem `noteNNN.bmp` em tela cheia.

A ordem da campanha está nas zonas: 41 → 1 → 30 → 10 → 33 → 11 → 34 → 12 → 13 → 14 → 17 → 35 → 7 → 8 → 32 → 6 → 9 → 24 → 15 → 2 → 28 → 5 → 31 → 18 → 3 → 19 → 4 → 16 → 29 → 23 (fim). Os níveis 36 a 39 formam um ciclo à parte; 20, 21, 25 a 27, 40 e 42 são de multijogador. [CONFIRMADO]

## 9. Colisão com corpos

O jogador e os inimigos são caixas; um não entra no outro, e barris e caixotes são empurrados com o atrito do ZINF. Em cima de um corpo conta como chão. [CONFIRMADO em 0x456000 e 0x4569c0]

## 10. Painel

`Hud` usa o PANEL.BMP: energia, arma com munição e armadura, nas posições de 0x446260. Valores baixos (20/10/20) ficam vermelhos e energia e armadura piscam. [CONFIRMADO] As chaves e os itens no canto são **escolha** (o original mostra só o item escolhido e o efeito em uso). Mensagens na fonte do jogo por 75 tiques. [**escolha** do tempo]

## 11. Escolhas do port nos itens

- **Lanterna**: luz pontual onde o raio bate, como no original (10 §5).
- **Óculos**: o jogo só corta os canais de cor; o port põe também um mínimo de luz, para servirem no escuro.
- Sons de ambiente da etapa (`glos N` ocupa os números 116 + N): não foi achado quem os toca; soam um a cada 12 s ao longe.
