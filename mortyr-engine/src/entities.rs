//! Leitura de modelos e busca do voxel de um ponto.

use mortyr_formats::{HalArchive, HalDir, Level, ObbKind, ObbModel};
use std::io::{Read, Seek};

/// Tiques do jogo por segundo (40 ms cada; laco principal em 0x44e1xx).
pub const TICKS_PER_SECOND: f32 = 25.0;

/// Le um modelo de qualquer tipo; `None` se a tag for desconhecida.
pub fn load_model<R: Read + Seek>(hal: &mut HalArchive<R>, file: &str) -> Result<Option<ObbModel>, String> {
    let e = hal.find_in(HalDir::Obkts, file).cloned().ok_or_else(|| format!("{file} nao existe no pacote"))?;
    let data = hal.read(&e).map_err(|e| e.to_string())?;
    match ObbKind::of(&data) {
        None => return Ok(None),
        Some(ObbKind::Mors) => ObbModel::parse(&data),
        Some(_) => mortyr_formats::morf::parse_special(&data),
    }
    .map(Some).map_err(|e| format!("{file}: {e}"))
}

/// Primeiro voxel de primeiro nivel que contem o ponto, na ordem do arquivo (0x44ba40).
pub fn voxel_at(level: &Level, p: [i32; 3]) -> Option<usize> {
    level
        .vox
        .voxels
        .iter()
        .position(|v| v.is_top_level() && (0..3).all(|k| (p[k] - v.center[k]).abs() <= v.half[k]))
}
