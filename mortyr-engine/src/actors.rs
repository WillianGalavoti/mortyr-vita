//! Desenho dos objetos vivos do [`Game`] e da arma na mao.

use crate::camera::Camera;
use crate::entities::{load_model, voxel_at};
use crate::game::{Game, ObjectState};
use crate::model::{LampLight, ModelInstance, ModelRenderer};
use crate::render::DynLight;
use mortyr_formats::script::{Code, Script};
use mortyr_formats::{HalArchive, Level};
use std::collections::{BTreeSet, HashMap};
use std::io::{Read, Seek};

/// Inclinacao da arma no meio da troca, em 1/1024 de volta (0x441480: 8 por tique).
const SWAP_TILT: f32 = 120.0;

/// Modelos ja enviados para a GPU, pelo numero da animacao.
#[derive(Default)]
pub struct ActorModels {
    loaded: HashMap<i32, Option<usize>>,
}

/// O que muda no desenho de um quadro para o outro.
#[derive(Clone, Copy)]
pub struct Frame<'a> {
    /// Fracao do tique atual.
    pub t: f32,
    pub visible: Option<&'a [bool]>,
    /// Multiplicador da luz; `None` = sem luz.
    pub light: Option<f32>,
    pub lamp_colors: &'a [[u8; 3]],
    /// Claroes, projeteis e lanterna: acendem tambem os modelos (0x439250).
    pub lights: &'a [DynLight],
    /// Mostra tambem os inimigos ainda escondidos.
    pub hidden: bool,
}

impl ActorModels {
    /// Le de uma vez tudo que o nivel pode mostrar: atores presentes, itens que
    /// eles largam, armas e projeteis. Nada e lido do disco durante o jogo.
    pub fn load<R: Read + Seek>(hal: &mut HalArchive<R>, game: &Game, gpu: &mut ModelRenderer) -> Result<Self, String> {
        gpu.clear();
        let script = &game.script;
        let mut actors: BTreeSet<i32> = game.objects.iter().map(|o| o.actor).collect();
        actors.extend(script.actors.values().filter(|a| a.class == 4).map(|a| a.number));
        let mut anims = BTreeSet::new();
        for a in actors.iter().filter_map(|n| script.actors.get(n)).filter(|a| a.number != 0) {
            anims.extend(a.ops.iter().flatten().filter_map(|c| c.anim()).map(|b| b.anim));
        }
        for w in &script.weapons {
            if w.damage > 0 {
                anims.insert(w.anim);
                anims.extend(flying_model(w.image));
            }
        }
        let mut out = ActorModels::default();
        for n in anims {
            let model = match script.files.get(&n) {
                Some(file) => load_model(hal, file)?.map(|m| gpu.add(&m)),
                None => None,
            };
            out.loaded.insert(n, model);
        }
        Ok(out)
    }

    fn model(&self, anim: i32) -> Option<usize> {
        self.loaded.get(&anim).copied().flatten()
    }

    pub fn instances(&self, game: &Game, level: &Level, f: &Frame) -> Vec<ModelInstance> {
        let script: &Script = &game.script;
        let mut out = Vec::new();
        for o in game.objects.iter().skip(1) {
            let shown = match o.state {
                ObjectState::Empty => false,
                ObjectState::Active => true,
                ObjectState::Hidden => f.hidden,
            };
            let Some(ops) = script.actors.get(&o.actor).and_then(|d| d.ops.get(o.op as usize)).filter(|_| shown) else {
                continue;
            };
            let pos: [f32; 3] =
                std::array::from_fn(|k| o.last_pos[k] as f32 + (o.pos[k] - o.last_pos[k]) as f32 * f.t);
            for c in ops {
                let Some(b) = c.anim() else { continue };
                let Some(model) = self.model(b.anim) else { continue };
                // O jogo consulta a luz no centro da caixa: posicao + add.
                let p: [i32; 3] = std::array::from_fn(|k| o.pos[k] + b.add[k]);
                let far = c.code == Code::Landscape;
                let voxel = voxel_at(level, p).or_else(|| voxel_at(level, [o.pos[0], o.pos[1], o.pos[2] - 1]));
                let seen = voxel.map_or(true, |v| f.visible.map_or(true, |s| s.get(v).copied().unwrap_or(true)));
                if !far && !seen {
                    continue;
                }
                let (color, lamps) = if far { ([1.0; 3], Vec::new()) } else { light_at(level, voxel, p, f) };
                let tick = if b.count > 1 { o.anim as f32 + f.t } else { 0.0 };
                out.push(ModelInstance {
                    model,
                    skin: o.skin,
                    frame: (b.start as f32 + tick.min((b.count - 1).max(0) as f32)) / 2.0,
                    pos,
                    angle: o.angle as f32,
                    tilt: 0.0,
                    scale: o.size,
                    color,
                    lamps,
                });
            }
        }
        for s in &game.shots {
            let image = script.weapons[s.weapon].image;
            let Some(model) = flying_model(image).and_then(|n| self.model(n)) else { continue };
            let pos: [f32; 3] = std::array::from_fn(|k| s.last_pos[k] + (s.pos[k] - s.last_pos[k]) * f.t);
            let p = pos.map(|c| c as i32);
            let (color, lamps) = light_at(level, voxel_at(level, p), p, f);
            let horiz = s.dir[0].hypot(s.dir[1]);
            out.push(ModelInstance {
                model,
                skin: 0,
                frame: 0.0,
                pos,
                angle: turn(s.dir[0].atan2(s.dir[1])),
                tilt: turn((-s.dir[2]).atan2(horiz)),
                scale: 1.0,
                color,
                lamps,
            });
        }
        out
    }

    /// Arma na mao: o modelo tem a origem no olho e gira com a camera.
    pub fn hand(&self, game: &Game, level: &Level, camera: &Camera, f: &Frame) -> Option<ModelInstance> {
        if game.dead > 0 {
            return None;
        }
        let pose = game.arsenal.pose(&game.script)?;
        let [x, y, z] = game.player.pos;
        let p = [x, y, z - 32];
        let (color, lamps) = light_at(level, voxel_at(level, p), p, f);
        Some(ModelInstance {
            model: self.model(pose.anim)?,
            skin: 0,
            frame: pose.tick as f32 / 2.0,
            pos: camera.pos,
            angle: turn(camera.yaw),
            tilt: turn(camera.pitch) - pose.lowered * SWAP_TILT,
            scale: 1.0,
            color,
            lamps,
        })
    }
}

/// Radianos -> 1/1024 de volta.
fn turn(a: f32) -> f32 {
    a / std::f32::consts::TAU * 1024.0
}

/// `obraz` 2000+n: o projetil usa a animacao n.
fn flying_model(image: i32) -> Option<i32> {
    (image >= 2000).then_some(image - 2000)
}

/// Luz do LEM e lampadas do voxel em `p`.
fn light_at(level: &Level, voxel: Option<usize>, p: [i32; 3], f: &Frame) -> ([f32; 3], Vec<LampLight>) {
    let Some(k) = f.light else { return ([1.0; 3], Vec::new()) };
    let Some(v) = voxel else { return ([0.5 * k; 3], Vec::new()) };
    let x = &level.vox.voxels[v];
    let c = level.lem.as_ref().and_then(|l| l.color_at(v, x.center, x.half, p)).unwrap_or([0; 3]);
    let lamps = level.vox.lamps(v);
    // As mais fortes primeiro: o modelo aceita 32.
    let near = |l: &&DynLight| l.intensity > 0.0 && (0..3).map(|a| (l.pos[a] - p[a] as f32).powi(2)).sum::<f32>() < 128_000.0;
    let moving = f.lights.iter().filter(near).map(|l| LampLight { pos: l.pos, color: l.color.map(|c| c * l.intensity) });
    let lamps = lamps.iter().map(|l| LampLight {
        pos: l.pos.map(|c| c as f32),
        color: f.lamp_colors.get(l.color).copied().unwrap_or([255; 3]).map(|c| c as f32 / 255.0 * k),
    });
    (c.map(|c| c as f32 / 255.0 * k), moving.chain(lamps).collect())
}
