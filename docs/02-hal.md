# 02 — Pacote HAL (`MAIN.HAL` / `ADD.HAL`)

Legenda: **[CONFIRMADO]** = lido nos bytes ou no código do `Mortyr.exe` (REA/Ghidra);
**[DERIVADO]** = conclusão direta de dados confirmados; **[SUPOSIÇÃO]** = hipótese a verificar.

Binário analisado: `Mortyr.exe` v1.10.

Código: `mortyr-formats/src/hal.rs` (leitor), `mortyr-tools` (CLI).

---

## 1. Layout do arquivo — [CONFIRMADO]

```
Header (32 bytes):
  0x00  char[4]  "APUK"
  0x04  u32      n = número de entradas (2170)
  0x08  24 bytes zero
Diretório (n × 32 bytes), little-endian:
  +0x00 u32      tamanho
  +0x04 u32      offset absoluto
  +0x08 u32      diretório virtual (o antigo "tipo"; ver seção 3)
  +0x0C u32      sempre 0
  +0x10 char[16] nome ASCII terminado em NUL (8.3)
Dados: a partir de 32 + 32·n = 69 472
```

Validado pelos testes `mortyr-formats/tests/main_hal.rs` sobre o `MAIN.HAL` v1.10
(435 858 837 bytes):
- 2170 entradas; dados contíguos (0 lacunas, 0 sobreposições) do byte 69 472 até o fim do arquivo;
- nomes únicos (sem distinguir maiúsculas); campo +0x0C sempre 0; padding do header zerado;
- o diretório está na mesma ordem dos dados (offsets estritamente crescentes);
- os 1421 BMP são lidos sem erro.

**[CONFIRMADO]** O exe lê o header de 32 bytes, pega `n` no offset 4, aloca `n·32` bytes e lê o
diretório inteiro para a memória (função `0x44b070`). Ele não confere o magic `APUK`.

## 2. `ADD.HAL` × `MAIN.HAL` — [CONFIRMADO]: **substitui, não sobrepõe**

Na função `0x44b070`, chamada no fim da montagem de caminhos `0x499c40`, a ordem é:

1. `add.hal` no diretório 0 (`<jogo>\DATA`);
2. `add.hal` no diretório 8 (pasta do CD);
3. `main.hal` no diretório 0;
4. `main.hal` no diretório 8;
5. se nenhum abrir, retorna 0 sem erro (o jogo segue só com arquivos soltos).

O exe para no **primeiro** pacote que abre. Ele guarda **um único** diretório e um único
contador global (`0x560980` = n, `0x560984` = ponteiro do diretório). Portanto, se existir um
`ADD.HAL`, o `MAIN.HAL` **não é aberto**, e o `ADD.HAL` precisa conter o jogo inteiro.

- **[CONFIRMADO]** O mesmo arquivo é aberto duas vezes (dois handles, `0x4c2008` e
  `0x4c200c`), cada um com uma flag de "em uso" (`0x560988`, `0x56098c`). Com isso, no máximo
  dois recursos do pacote ficam abertos ao mesmo tempo. Um terceiro dispara o erro
  "Data file lost or damaged / limit…". Se os dois handles forem iguais ou o segundo falhar, o
  exe também aborta com "Unable to open main data file…".
- **[SUPOSIÇÃO]** O nome `ADD.HAL` sugere um pacote de expansão ou patch completo. Nenhum
  `ADD.HAL` foi encontrado.

**Consequência para o port:** basta aceitar um pacote só, com a mesma prioridade
(`ADD.HAL` antes de `MAIN.HAL`). Não é preciso mesclar diretórios.

## 3. O campo "tipo" é o diretório virtual — [CONFIRMADO]

A função `0x499c40` monta uma tabela de 9 caminhos de 256 bytes em `0x789b90`, a partir da
pasta do jogo. A troca de diretório (`0x499d70`) faz `SetCurrentDirectory(tabela[i])`. O campo
+0x08 da entrada é exatamente esse índice `i`:

| valor | caminho montado pelo exe | conteúdo no MAIN.HAL (contagem real) |
|---:|---|---|
| 0 | `<jogo>\DATA` | 5 STD (BLIKI, GENERIC, IC, ICE, KEYS), 2 DAT, 1 TAB, 2 DEM |
| 1 | `<jogo>\DATA\GFX` | 1347 BMP, 8 PAL, 8 PAP, 1 RAW, 2 STD (TXTAB, TXMAT) |
| 2 | `<jogo>\DATA\GFX\MENU` | 74 BMP, 1 STD (TEXT) |
| 3 | `<jogo>\DATA\MAPS` | 135 ANT, 41 LAM, 41 LEM, 41 WAY |
| 4 | `<jogo>\DATA\OBKTS` | 163 OBB, 5 STD (ZINF, ZINFB, ZINFC, ZINFF, ZINFM) |
| 5 | `<jogo>\DATA\IKONY` | (nenhum no pacote) |
| 6 | `<jogo>\DATA\GFX\BUFOR` | (nenhum no pacote) |
| 7 | `<jogo>\DATA\SOUND` | 292 WAV, 1 STD (GLOS) |
| 8 | pasta do CD | inicialmente `<jogo>\DATA`; trocado pelo conteúdo de `cdrom.std` |

Os STD "espalhados por vários tipos" se explicam assim: cada STD fica no
diretório do subsistema que o usa (texturas em GFX, texto de menu em MENU, falas em SOUND,
atores em OBKTS).

**[CONFIRMADO] `cdrom.std`** (`0x499af0`): lido em `<jogo>\DATA` com no máximo 64 bytes. O
conteúdo inteiro, sem tratamento, vira o caminho do diretório 8. Se o caminho não existir, o
exe pede o CD em loop (`0x407bb0`) e, se o usuário desistir, mostra "Data File Error".

## 4. Busca de um recurso — [CONFIRMADO] (`0x44b260`, `abrir(dir, nome)`)

1. Troca para o diretório `dir` e tenta abrir **um arquivo solto** com esse nome.
   **Se ele existir, tem prioridade sobre o pacote.** Esse é o mecanismo natural de mod/patch.
2. Se falhar, percorre o diretório do pacote em ordem e pega a **primeira** entrada com
   campo `dir` igual e nome igual. A comparação ignora maiúsculas só em ASCII a–z e olha até
   o NUL ou no máximo 15 caracteres.
3. Posiciona o handle livre no `offset` da entrada e o devolve; o chamador lê a partir dali.
   O exe **não** limita a leitura ao `tamanho`; o leitor do formato é quem sabe quanto ler.

**[DERIVADO]** O mesmo nome pode existir em dois diretórios virtuais sem conflito. No MAIN.HAL
v1.10 isso não acontece (os nomes são únicos).

No port: `HalArchive::find_in(HalDir, nome)` reproduz o passo 2 (`names_match_engine`). O
passo 1 (arquivo solto) fica para o sistema de arquivos virtual do `mortyr-engine`.

## 5. Texturas e paletas

- **[CONFIRMADO]** Cada BMP 8 bpp traz **paleta própria**, e as paletas variam de textura para
  textura (dezenas de paletas diferentes entre os OBRA). Alguns BMP têm `biClrUsed` < 256 (por
  exemplo 11 cores) e um offset de pixels diferente de 1078. O leitor usa os campos do
  cabeçalho e não assume 1078.
- **[CONFIRMADO]** Os 8 `.PAL` têm 768 bytes RGB com 8 bits por canal (valor máximo 252, não a
  escala VGA 0–63). Há só dois conteúdos distintos: `!CG*.PAL` (4 cópias idênticas) e
  `!EG*.PAL` (4 cópias idênticas).
- **[SUPOSIÇÃO]** `!CG`/`!EG` são as paletas globais do renderizador de 8 bits (talvez
  "color"/"???"), usadas junto com os `.PAP`. Os sufixos 10/11/12 podem ser variantes de modo
  de vídeo. O caminho D3D (16 bits) provavelmente usa a paleta de cada BMP. Ainda não
  verificado no código.
- **[CONFIRMADO]** Tamanhos: `OBRAnnnn` = 256×256 (660), `OBRBnnnn` = 128×128 (660). Exceções
  fora do padrão de 4 dígitos: `OBRB00.BMP` tem 256×256, e a série `ZBR*` mistura 128 e 256
  (por exemplo `ZBRA101` = 128×128).
- **[CONFIRMADO]** Conversão conferida visualmente: as telas de menu saem na orientação certa
  (BMP bottom-up tratado). Na textura `OBRA0326`, o texto "NICHT RAUCHEN" aparece **espelhado na
  horizontal** já nos dados. **[SUPOSIÇÃO]** O motor aplica as texturas com U invertido, ou essa
  face é vista por trás. Verificar quando o leitor de mapas existir.

### Observações visuais (2026-12-18)

1. **[SUPOSIÇÃO, forte]** As texturas `OBRAnnnn` de 256×256 parecem ser **atlas 2×2 de quatro
   texturas de 128×128**. A `OBRA0326` mostra pedra (superior esquerdo), tijolo com placa
   (superior direito), tijolo com "NICHT RAUCHEN" (inferior esquerdo) e madeira (inferior
   direito). A seleção do quadrante por face será verificada no leitor de mapas
   (`03-mapas.md`).
2. **[SUPOSIÇÃO, forte]** A placa "MILITÄRZONE EINTRITT VERBOTEN", no mesmo arquivo, também está
   espelhada. Como há dois quadrantes com texto invertido, o **espelhamento horizontal
   provavelmente é geral** (todas as texturas são gravadas com U invertido), e não um caso
   isolado.

## 6. Ferramentas (`mortyr-tools`)

```
mortyr-tools check                      # relatório de layout
mortyr-tools list [FILTRO...] [--dir N] # índice, nome, bytes, dir, offset
mortyr-tools extract NOME... | --all    # -> extraido\<dir virtual>\NOME
mortyr-tools png NOME... | --all [--pal !CG.PAL]   # -> extraido\png\<dir>\NOME.BMP.png
```
Padrões: `--hal` = `$MORTYR_MAIN_HAL` ou `MAIN.HAL` na pasta atual; `--out` = `extraido\`.
A ferramenta recusa qualquer saída dentro de uma pasta `CD-original` ou na pasta do pacote.
Extração completa conferida: 2170 arquivos (435 789 365 bytes = tamanho do pacote − 69 472 do
cabeçalho e diretório); 1421 PNG sem falhas.

## 7. Pendências

1. Ler os chamadores de `0x44b260` para mapear qual subsistema pede qual `dir` (confirmar o
   uso de IKONY e GFX\BUFOR, que estão vazios no pacote, e o caso do `.lam` regenerado, que
   provavelmente é gravado como arquivo solto em `DATA\MAPS`).
2. Achar a função que libera as flags `0x560988`/`0x56098c` (fechar recurso) para documentar
   o limite de dois recursos abertos.
3. Descobrir onde `!CG.PAL`/`!EG.PAL` e os `.PAP` são carregados, e qual paleta o caminho D3D usa.
4. Confirmar o espelhamento horizontal das texturas no renderizador.
