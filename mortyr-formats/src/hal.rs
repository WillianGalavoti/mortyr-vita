//! Pacote `.HAL` (magic `APUK`), usado por `MAIN.HAL` e `ADD.HAL`.
//!
//! Layout (little-endian), ver `docs/02-hal.md`:
//!
//! ```text
//! Header, 32 bytes:   "APUK", u32 n_entradas, 24 bytes zero
//! Diretorio, n x 32:  u32 tamanho, u32 offset absoluto, u32 dir, u32 zero, char[16] nome
//! Dados:              contiguos a partir de 32 + 32*n
//! ```
//!
//! O campo `dir` (antes chamado "tipo") e o indice de diretorio virtual que o
//! Mortyr.exe usa para procurar o arquivo: ver [`HalDir`].
//!
//! O leitor guarda so o diretorio (n x 32 bytes) na memoria; o conteudo de cada
//! arquivo e lido sob demanda.

use std::fmt;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

pub const MAGIC: &[u8; 4] = b"APUK";
pub const HEADER_SIZE: u64 = 32;
pub const ENTRY_SIZE: u64 = 32;
/// Tamanho do campo de nome no diretorio (inclui o NUL).
pub const NAME_FIELD: usize = 16;

/// Diretorio virtual de um recurso (campo +0x08 da entrada).
///
/// Confirmado no Mortyr.exe v1.10: a funcao que monta os caminhos (0x499c40)
/// preenche uma tabela de 9 caminhos de 256 bytes em 0x789b90, e o campo da
/// entrada e o indice nessa tabela.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum HalDir {
    /// 0: `\DATA`
    Data,
    /// 1: `\DATA\GFX`
    Gfx,
    /// 2: `\DATA\GFX\MENU`
    GfxMenu,
    /// 3: `\DATA\MAPS`
    Maps,
    /// 4: `\DATA\OBKTS` (objetos/modelos)
    Obkts,
    /// 5: `\DATA\IKONY` (icones)
    Ikony,
    /// 6: `\DATA\GFX\BUFOR`
    GfxBufor,
    /// 7: `\DATA\SOUND`
    Sound,
    /// 8: pasta de dados do CD (caminho lido de `cdrom.std`)
    Cdrom,
    /// Valor fora da tabela do executavel.
    Other(u32),
}

impl HalDir {
    pub fn from_u32(v: u32) -> Self {
        match v {
            0 => HalDir::Data,
            1 => HalDir::Gfx,
            2 => HalDir::GfxMenu,
            3 => HalDir::Maps,
            4 => HalDir::Obkts,
            5 => HalDir::Ikony,
            6 => HalDir::GfxBufor,
            7 => HalDir::Sound,
            8 => HalDir::Cdrom,
            n => HalDir::Other(n),
        }
    }

    pub fn as_u32(self) -> u32 {
        match self {
            HalDir::Data => 0,
            HalDir::Gfx => 1,
            HalDir::GfxMenu => 2,
            HalDir::Maps => 3,
            HalDir::Obkts => 4,
            HalDir::Ikony => 5,
            HalDir::GfxBufor => 6,
            HalDir::Sound => 7,
            HalDir::Cdrom => 8,
            HalDir::Other(n) => n,
        }
    }

    /// Caminho relativo a pasta do jogo, como o executavel monta.
    pub fn path(self) -> Option<&'static str> {
        Some(match self {
            HalDir::Data => "DATA",
            HalDir::Gfx => "DATA/GFX",
            HalDir::GfxMenu => "DATA/GFX/MENU",
            HalDir::Maps => "DATA/MAPS",
            HalDir::Obkts => "DATA/OBKTS",
            HalDir::Ikony => "DATA/IKONY",
            HalDir::GfxBufor => "DATA/GFX/BUFOR",
            HalDir::Sound => "DATA/SOUND",
            HalDir::Cdrom => "CDROM",
            HalDir::Other(_) => return None,
        })
    }
}

impl fmt::Display for HalDir {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.path() {
            Some(p) => write!(f, "{}:{}", self.as_u32(), p),
            None => write!(f, "{}:?", self.as_u32()),
        }
    }
}

/// Uma entrada do diretorio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HalEntry {
    /// Indice na tabela do diretorio.
    pub index: usize,
    pub name: String,
    pub size: u32,
    pub offset: u32,
    pub dir: HalDir,
    /// Campo +0x0C. Sempre 0 no MAIN.HAL v1.10; guardado para validacao.
    pub reserved: u32,
}

impl HalEntry {
    /// Extensao em maiusculas, sem o ponto ("" se nao houver).
    pub fn extension(&self) -> &str {
        self.name.rsplit_once('.').map(|(_, e)| e).unwrap_or("")
    }

    pub fn end(&self) -> u64 {
        self.offset as u64 + self.size as u64
    }
}

#[derive(Debug)]
pub enum HalError {
    Io(io::Error),
    BadMagic([u8; 4]),
    BadName { index: usize },
    NotFound(String),
}

impl fmt::Display for HalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HalError::Io(e) => write!(f, "erro de E/S: {e}"),
            HalError::BadMagic(m) => write!(f, "magic invalido {:02X?} (esperado \"APUK\")", m),
            HalError::BadName { index } => write!(f, "nome invalido na entrada {index}"),
            HalError::NotFound(n) => write!(f, "arquivo nao encontrado no pacote: {n}"),
        }
    }
}

impl std::error::Error for HalError {}

impl From<io::Error> for HalError {
    fn from(e: io::Error) -> Self {
        HalError::Io(e)
    }
}

/// Resultado de [`HalArchive::validate`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HalLayoutReport {
    pub data_start: u64,
    pub file_len: u64,
    /// Entradas cujo offset nao e o fim da anterior (em ordem de offset).
    pub gaps: Vec<(usize, u64, u64)>,
    /// Entradas que se sobrepoem a anterior.
    pub overlaps: Vec<usize>,
    /// Fim do ultimo arquivo.
    pub data_end: u64,
    /// Nomes repetidos (comparacao sem distinguir maiusculas).
    pub duplicate_names: Vec<String>,
    /// Entradas com o campo +0x0C diferente de zero.
    pub nonzero_reserved: Vec<usize>,
    /// Bytes do header apos n_entradas diferentes de zero.
    pub header_padding_nonzero: bool,
}

impl HalLayoutReport {
    /// Dados contiguos, sem lacunas nem sobreposicao, terminando no fim do arquivo.
    pub fn is_contiguous(&self) -> bool {
        self.gaps.is_empty() && self.overlaps.is_empty() && self.data_end == self.file_len
    }
}

/// Pacote HAL aberto. So o diretorio fica na memoria.
pub struct HalArchive<R> {
    reader: R,
    entries: Vec<HalEntry>,
    file_len: u64,
    header_padding_nonzero: bool,
}

impl HalArchive<BufReader<File>> {
    /// Abre um arquivo `.HAL` em modo somente leitura.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, HalError> {
        let f = File::open(path)?;
        Self::from_reader(BufReader::new(f))
    }
}

impl<R: Read + Seek> HalArchive<R> {
    pub fn from_reader(mut reader: R) -> Result<Self, HalError> {
        let file_len = reader.seek(SeekFrom::End(0))?;
        reader.seek(SeekFrom::Start(0))?;

        let mut header = [0u8; HEADER_SIZE as usize];
        reader.read_exact(&mut header)?;
        let magic: [u8; 4] = header[0..4].try_into().unwrap();
        if &magic != MAGIC {
            return Err(HalError::BadMagic(magic));
        }
        let count = u32_le(&header[4..8]) as usize;
        let header_padding_nonzero = header[8..].iter().any(|&b| b != 0);

        // O diretorio inteiro de uma vez: 2170 * 32 = ~68 KB.
        let dir_len = count
            .checked_mul(ENTRY_SIZE as usize)
            .filter(|&l| HEADER_SIZE + l as u64 <= file_len)
            .ok_or_else(|| {
                HalError::Io(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("diretorio com {count} entradas nao cabe no arquivo"),
                ))
            })?;
        let mut dir = vec![0u8; dir_len];
        reader.read_exact(&mut dir)?;

        let mut entries = Vec::with_capacity(count);
        for (index, raw) in dir.chunks_exact(ENTRY_SIZE as usize).enumerate() {
            let name_raw = &raw[16..32];
            let nul = name_raw.iter().position(|&b| b == 0).unwrap_or(NAME_FIELD);
            let name_bytes = &name_raw[..nul];
            if name_bytes.is_empty() || !name_bytes.iter().all(|b| b.is_ascii_graphic()) {
                return Err(HalError::BadName { index });
            }
            entries.push(HalEntry {
                index,
                name: String::from_utf8_lossy(name_bytes).into_owned(),
                size: u32_le(&raw[0..4]),
                offset: u32_le(&raw[4..8]),
                dir: HalDir::from_u32(u32_le(&raw[8..12])),
                reserved: u32_le(&raw[12..16]),
            });
        }

        Ok(HalArchive { reader, entries, file_len, header_padding_nonzero })
    }

    pub fn entries(&self) -> &[HalEntry] {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn file_len(&self) -> u64 {
        self.file_len
    }

    /// Inicio da area de dados (fim do diretorio).
    pub fn data_start(&self) -> u64 {
        HEADER_SIZE + ENTRY_SIZE * self.entries.len() as u64
    }

    /// Procura pelo nome, sem distinguir maiusculas, em qualquer diretorio.
    pub fn find(&self, name: &str) -> Option<&HalEntry> {
        self.entries.iter().find(|e| e.name.eq_ignore_ascii_case(name))
    }

    /// Procura como o Mortyr.exe faz (0x44b260): mesmo diretorio virtual e
    /// nome igual sem distinguir maiusculas, comparando no maximo 15 caracteres.
    pub fn find_in(&self, dir: HalDir, name: &str) -> Option<&HalEntry> {
        self.entries
            .iter()
            .find(|e| e.dir == dir && names_match_engine(&e.name, name))
    }

    /// Le o arquivo inteiro para a memoria.
    pub fn read(&mut self, entry: &HalEntry) -> Result<Vec<u8>, HalError> {
        let mut buf = vec![0u8; entry.size as usize];
        self.read_at(entry, 0, &mut buf)?;
        Ok(buf)
    }

    /// Le `buf.len()` bytes a partir de `pos` dentro do arquivo.
    pub fn read_at(&mut self, entry: &HalEntry, pos: u64, buf: &mut [u8]) -> Result<(), HalError> {
        if pos + buf.len() as u64 > entry.size as u64 {
            return Err(HalError::Io(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                format!("leitura alem do fim de {}", entry.name),
            )));
        }
        self.reader.seek(SeekFrom::Start(entry.offset as u64 + pos))?;
        self.reader.read_exact(buf)?;
        Ok(())
    }

    /// Leitor em streaming do conteudo, sem carregar o arquivo inteiro.
    pub fn open_entry(&mut self, entry: &HalEntry) -> Result<io::Take<&mut R>, HalError> {
        self.reader.seek(SeekFrom::Start(entry.offset as u64))?;
        Ok((&mut self.reader).take(entry.size as u64))
    }

    /// Confere o layout: contiguidade, fim do arquivo, nomes unicos.
    pub fn validate(&self) -> HalLayoutReport {
        let mut by_offset: Vec<&HalEntry> = self.entries.iter().collect();
        by_offset.sort_by_key(|e| (e.offset, e.index));

        let data_start = self.data_start();
        let mut cursor = data_start;
        let mut gaps = Vec::new();
        let mut overlaps = Vec::new();
        for e in &by_offset {
            let off = e.offset as u64;
            if off > cursor {
                gaps.push((e.index, cursor, off));
            } else if off < cursor {
                overlaps.push(e.index);
            }
            cursor = cursor.max(e.end());
        }

        let mut names: Vec<String> = self.entries.iter().map(|e| e.name.to_ascii_uppercase()).collect();
        names.sort();
        let mut duplicate_names: Vec<String> =
            names.windows(2).filter(|w| w[0] == w[1]).map(|w| w[0].clone()).collect();
        duplicate_names.dedup();

        HalLayoutReport {
            data_start,
            file_len: self.file_len,
            gaps,
            overlaps,
            data_end: cursor,
            duplicate_names,
            nonzero_reserved: self.entries.iter().filter(|e| e.reserved != 0).map(|e| e.index).collect(),
            header_padding_nonzero: self.header_padding_nonzero,
        }
    }
}

/// Comparacao de nomes do Mortyr.exe: ASCII sem distinguir maiusculas, ate o
/// NUL ou 15 caracteres.
pub fn names_match_engine(a: &str, b: &str) -> bool {
    let a = a.as_bytes();
    let b = b.as_bytes();
    for i in 0..15 {
        let ca = a.get(i).copied().unwrap_or(0).to_ascii_uppercase();
        let cb = b.get(i).copied().unwrap_or(0).to_ascii_uppercase();
        if ca != cb {
            return false;
        }
        if ca == 0 {
            return true;
        }
    }
    true
}

fn u32_le(b: &[u8]) -> u32 {
    u32::from_le_bytes(b[..4].try_into().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// Pacote sintetico com dois arquivos, para testar sem os dados do jogo.
    fn synthetic() -> Vec<u8> {
        let files: [(&str, u32, &[u8]); 2] = [("A.TXT", 0, b"hello"), ("b.wav", 7, b"xyz")];
        let mut out = Vec::new();
        out.extend_from_slice(b"APUK");
        out.extend_from_slice(&(files.len() as u32).to_le_bytes());
        out.extend_from_slice(&[0u8; 24]);
        let mut off = 32 + 32 * files.len() as u32;
        for (name, dir, data) in &files {
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&off.to_le_bytes());
            out.extend_from_slice(&dir.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            let mut n = [0u8; 16];
            n[..name.len()].copy_from_slice(name.as_bytes());
            out.extend_from_slice(&n);
            off += data.len() as u32;
        }
        for (_, _, data) in &files {
            out.extend_from_slice(data);
        }
        out
    }

    #[test]
    fn reads_synthetic_archive() {
        let mut hal = HalArchive::from_reader(Cursor::new(synthetic())).unwrap();
        assert_eq!(hal.len(), 2);
        let rep = hal.validate();
        assert!(rep.is_contiguous(), "{rep:?}");
        assert!(rep.duplicate_names.is_empty());

        let e = hal.find("a.txt").unwrap().clone();
        assert_eq!(e.dir, HalDir::Data);
        assert_eq!(hal.read(&e).unwrap(), b"hello");

        let w = hal.find_in(HalDir::Sound, "B.WAV").unwrap().clone();
        let mut s = String::new();
        hal.open_entry(&w).unwrap().read_to_string(&mut s).unwrap();
        assert_eq!(s, "xyz");
        assert!(hal.find_in(HalDir::Data, "B.WAV").is_none());
    }

    #[test]
    fn rejects_bad_magic() {
        let mut d = synthetic();
        d[0] = b'X';
        assert!(matches!(HalArchive::from_reader(Cursor::new(d)), Err(HalError::BadMagic(_))));
    }

    #[test]
    fn engine_name_compare() {
        assert!(names_match_engine("ZMAP01.ANT", "zmap01.ant"));
        assert!(!names_match_engine("ZMAP01.ANT", "zmap01.an"));
        // So 15 caracteres contam.
        assert!(names_match_engine("ABCDEFGHIJKLMNOP", "abcdefghijklmnoX"));
    }
}
