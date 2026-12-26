//! Montagem de um nivel completo a partir do pacote HAL.

use crate::hal::{HalArchive, HalDir, HalError};
use crate::lam::LamFile;
use crate::lem::LemFile;
use crate::mapa::MapaFile;
use crate::poz::PozFile;
use crate::std_text::{parse_stages, AtlasDecl, Stage, TxMat, TxTab};
use crate::voxa::VoxaFile;
use crate::way::WayFile;
use std::collections::BTreeMap;
use std::fmt;
use std::io::{Read, Seek};

#[derive(Debug)]
pub enum LevelError {
    Hal(HalError),
    MissingFile(String),
    Format { file: String, err: String },
    NoStage(i32),
    NoTextureBlock(i32),
}

impl fmt::Display for LevelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LevelError::Hal(e) => write!(f, "{e}"),
            LevelError::MissingFile(n) => write!(f, "arquivo ausente no pacote: {n}"),
            LevelError::Format { file, err } => write!(f, "{file}: {err}"),
            LevelError::NoStage(n) => write!(f, "etapa {n} nao existe no ICE.STD"),
            LevelError::NoTextureBlock(n) => write!(f, "blok {n} nao existe no TXTAB.STD"),
        }
    }
}

impl std::error::Error for LevelError {}

impl From<HalError> for LevelError {
    fn from(e: HalError) -> Self {
        LevelError::Hal(e)
    }
}

/// Tabelas globais (ICE.STD e TXTAB.STD) lidas uma vez.
pub struct LevelIndex {
    pub stages: BTreeMap<i32, Stage>,
    pub txtab: TxTab,
    /// Materiais (TXMAT.STD).
    pub txmat: TxMat,
}

impl LevelIndex {
    pub fn load<R: Read + Seek>(hal: &mut HalArchive<R>) -> Result<Self, LevelError> {
        let ice = read(hal, HalDir::Data, "ICE.STD")?;
        let tx = read(hal, HalDir::Gfx, "TXTAB.STD")?;
        let mat = read(hal, HalDir::Gfx, "TXMAT.STD")?;
        Ok(LevelIndex { stages: parse_stages(&ice), txtab: TxTab::parse(&tx), txmat: TxMat::parse(&mat) })
    }
}

pub struct Level {
    pub stage: Stage,
    pub map: MapaFile,
    pub vox: VoxaFile,
    pub poz: PozFile,
    /// Ausente no nivel 22 (o exe geraria o arquivo).
    pub lam: Option<LamFile>,
    /// Luz dos objetos; ausente no nivel 22.
    pub lem: Option<LemFile>,
    pub atlases: Vec<AtlasDecl>,
    /// Caminhos da IA; ausente em alguns niveis (o exe geraria o arquivo).
    pub way: Option<WayFile>,
}

impl Level {
    pub fn load<R: Read + Seek>(hal: &mut HalArchive<R>, index: &LevelIndex, stage: i32) -> Result<Self, LevelError> {
        let st = index.stages.get(&stage).ok_or(LevelError::NoStage(stage))?.clone();
        let map_data = read(hal, HalDir::Maps, &st.map_file)?;
        let map = MapaFile::parse(&map_data).map_err(|e| fmt_err(&st.map_file, e))?;
        let vox_data = read(hal, HalDir::Maps, &st.vox_file)?;
        let vox = VoxaFile::parse(&vox_data).map_err(|e| fmt_err(&st.vox_file, e))?;
        let poz_data = read(hal, HalDir::Maps, &st.poz_file)?;
        let poz = PozFile::parse(&poz_data).map_err(|e| fmt_err(&st.poz_file, e))?;
        // O exe troca a extensao do arquivo de mapa por ".lam".
        let lam_name = match st.map_file.rsplit_once('.') {
            Some((stem, _)) => format!("{stem}.lam"),
            None => format!("{}.lam", st.map_file),
        };
        let lam = match hal.find_in(HalDir::Maps, &lam_name).cloned() {
            Some(e) => {
                let d = hal.read(&e)?;
                Some(LamFile::parse(&d, vox.voxels.len()).map_err(|e| fmt_err(&lam_name, e))?)
            }
            None => None,
        };
        let lem_name = format!("{}.lem", lam_name.trim_end_matches(".lam"));
        let lem = match hal.find_in(HalDir::Maps, &lem_name).cloned() {
            Some(e) => {
                let d = hal.read(&e)?;
                Some(LemFile::parse(&d, vox.voxels.len()).map_err(|e| fmt_err(&lem_name, e))?)
            }
            None => None,
        };
        let atlases = index
            .txtab
            .block(st.texture_block)
            .ok_or(LevelError::NoTextureBlock(st.texture_block))?
            .to_vec();
        let way_name = format!("mapa{stage:03}.way");
        let way = match hal.find_in(HalDir::Maps, &way_name).cloned() {
            Some(e) => Some(WayFile::parse(&hal.read(&e)?).map_err(|e| fmt_err(&way_name, e))?),
            None => None,
        };
        Ok(Level { stage: st, map, vox, poz, lam, lem, atlases, way })
    }

    /// Posicao no mundo do vertice `k` da face `i` (centro do voxel + local).
    pub fn world_faces(&self) -> Vec<(usize, [i32; 3])> {
        let mut out = vec![(usize::MAX, [0; 3]); self.map.faces.len()];
        for (vi, v) in self.vox.voxels.iter().enumerate() {
            for f in v.faces() {
                if f < out.len() {
                    out[f] = (vi, v.center);
                }
            }
        }
        out
    }
}

fn read<R: Read + Seek>(hal: &mut HalArchive<R>, dir: HalDir, name: &str) -> Result<Vec<u8>, LevelError> {
    let e = hal.find_in(dir, name).cloned().ok_or_else(|| LevelError::MissingFile(name.to_string()))?;
    Ok(hal.read(&e)?)
}

/// Roteiro dos atores e armas da etapa (`info_data` ou ZINF.STD).
pub fn load_script<R: Read + Seek>(hal: &mut HalArchive<R>, stage: &Stage) -> Result<crate::Script, LevelError> {
    let name = stage.info_file.as_deref().unwrap_or("ZINF.STD");
    Ok(crate::Script::parse(&read(hal, HalDir::Obkts, name)?))
}

fn fmt_err(file: &str, e: impl fmt::Display) -> LevelError {
    LevelError::Format { file: file.to_string(), err: e.to_string() }
}
