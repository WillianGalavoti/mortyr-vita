//! Leitores dos formatos de dados do Mortyr (1999).
//!
//! Este crate nao contem nenhum dado do jogo: ele so le arquivos que o
//! jogador fornece (por exemplo o `MAIN.HAL` do proprio CD).

pub mod avi;
pub mod cinepak;
pub mod indeo3;
pub mod indeo5;
pub mod indeo_tables;
pub mod yuv;
pub mod ant;
pub mod bmp;
pub mod geom;
pub mod glos;
pub mod hal;
pub mod ic;
pub mod lam;
pub mod lem;
pub mod level;
pub mod mapa;
pub mod morf;
pub mod obb;
pub mod pal;
pub mod poz;
pub mod script;
pub mod std_text;
pub mod video;
pub mod voxa;
pub mod way;
pub mod zinf;

pub use bmp::{Bmp8, BmpError};
pub use glos::SoundTable;
pub use hal::{HalArchive, HalDir, HalEntry, HalError};
pub use ic::IcFile;
pub use level::{Level, LevelError, LevelIndex};
pub use obb::{ObbKind, ObbModel, ObbTexture};
pub use pal::Palette;
pub use script::Script;
pub use std_text::{TxMat, TxTab};
pub use way::WayFile;
pub use zinf::Zinf;
