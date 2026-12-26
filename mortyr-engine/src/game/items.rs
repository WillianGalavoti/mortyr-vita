//! Itens temporarios do bolso (0x491200, 0x491760, 0x490e40): cada unidade
//! guardada vale 32 tiques de efeito.

use super::{Arsenal, Cue, Game, GameInput};
use mortyr_formats::script::Script;

/// Primeiro `typ_przedmiotu` temporario (PLECAK_LOT) e quantos sao.
const FIRST: i32 = 0x12;
const COUNT: usize = 10;
const UNIT: i32 = 32;

/// Item temporario, pelo numero do `typ_przedmiotu`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Power {
    Jetpack = 0x12,
    NightVision = 0x13,
    Flashlight = 0x14,
    Oxygen = 0x15,
    /// `ausweis`: os inimigos nao reconhecem o jogador.
    Disguise = 0x16,
    AcidSuit = 0x17,
    WeaponBoost = 0x18,
    OmniProtection = 0x19,
    Silencer = 0x1A,
    Infrared = 0x1B,
}

impl Power {
    const ALL: [Power; COUNT] = [
        Power::Jetpack,
        Power::NightVision,
        Power::Flashlight,
        Power::Oxygen,
        Power::Disguise,
        Power::AcidSuit,
        Power::WeaponBoost,
        Power::OmniProtection,
        Power::Silencer,
        Power::Infrared,
    ];

    fn slot(self) -> usize {
        (self as i32 - FIRST) as usize
    }

    /// So estes quatro podem ser desligados para guardar o resto (0x491760).
    fn can_stop(self) -> bool {
        matches!(self, Power::Jetpack | Power::NightVision | Power::Flashlight | Power::Infrared)
    }
}

/// Tiques restantes de cada efeito e o item escolhido no bolso.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Pocket {
    left: [i32; COUNT],
    selected: Option<usize>,
    /// Ultimo efeito ligado, que o painel mostra.
    shown: Option<Power>,
}

impl Pocket {
    pub(super) fn to_words(&self) -> Vec<i32> {
        let mut w = self.left.to_vec();
        w.push(self.selected.map_or(-1, |t| t as i32));
        w.push(self.shown.map_or(-1, |p| p as i32));
        w
    }

    pub(super) fn from_words(w: &mut impl Iterator<Item = i32>) -> Option<Pocket> {
        let mut left = [0; COUNT];
        for l in &mut left {
            *l = w.next()?;
        }
        let selected = w.next()?;
        let shown = w.next()?;
        Some(Pocket {
            left,
            selected: (selected >= 0).then_some(selected as usize),
            shown: Power::ALL.into_iter().find(|p| *p as i32 == shown),
        })
    }
}

impl Power {
    /// Pelo numero do `typ_przedmiotu`.
    pub fn from_item(n: i32) -> Option<Power> {
        Power::ALL.into_iter().find(|p| *p as i32 == n)
    }
}

fn power_of(script: &Script, tool: usize) -> Option<Power> {
    let item = script.weapons.get(tool)?.item;
    Power::ALL.into_iter().find(|p| *p as i32 == item)
}

impl Arsenal {
    pub fn power(&self, p: Power) -> i32 {
        self.pocket.left[p.slot()]
    }

    pub(super) fn cancel(&mut self, p: Power) {
        self.pocket.left[p.slot()] = 0;
    }

    /// Item escolhido (ferramenta e quantidade).
    pub fn item(&self) -> Option<(usize, i32)> {
        self.pocket.selected.map(|t| (t, self.has(t)))
    }

    /// Efeito em uso: ferramenta e unidades que faltam.
    pub fn active(&self, script: &Script) -> Option<(usize, i32)> {
        let p = self.pocket.shown.filter(|p| self.power(*p) > 0)?;
        Some((script.tool_of(p as i32)?, self.power(p) / UNIT))
    }

    /// Item recem-recolhido: fica escolhido; `now` o usa na hora (0x45f9a0).
    pub(super) fn picked(&mut self, script: &Script, tool: usize, now: bool) {
        if power_of(script, tool).is_some() {
            self.pocket.selected = Some(tool);
            if now {
                self.use_tool(script, tool);
            }
        }
    }

    fn next_item(&mut self, script: &Script, step: i32) {
        let n = script.weapons.len() as i32;
        let from = self.pocket.selected.map_or(0, |t| t as i32);
        self.pocket.selected = (1..=n)
            .map(|k| (from + k * step).rem_euclid(n) as usize)
            .find(|t| self.has(*t) > 0 && power_of(script, *t).is_some());
    }

    fn use_tool(&mut self, script: &Script, tool: usize) -> bool {
        let Some(p) = power_of(script, tool) else { return false };
        let n = std::mem::take(&mut self.owned[tool]);
        if n <= 0 {
            return false;
        }
        self.pocket.left[p.slot()] += n * UNIT;
        self.pocket.shown = Some(p);
        self.next_item(script, 1);
        true
    }

    /// Liga, ou desliga guardando o que sobrou.
    fn toggle(&mut self, script: &Script, p: Power) -> bool {
        let Some(tool) = script.tool_of(p as i32) else { return false };
        if self.power(p) <= 0 {
            return self.use_tool(script, tool);
        }
        if !p.can_stop() {
            return false;
        }
        let left = std::mem::take(&mut self.pocket.left[p.slot()]) / UNIT;
        self.owned[tool] = (self.owned[tool] + left).min(script.weapons[tool].max);
        self.next_item(script, 1);
        true
    }
}

impl Game {
    pub(super) fn items_step(&mut self, input: GameInput) {
        let script = self.script.clone();
        let a = &mut self.arsenal;
        for t in a.pocket.left.iter_mut() {
            *t = (*t - 1).max(0);
        }
        if a.item().is_none_or(|(_, n)| n <= 0) {
            a.next_item(&script, 1);
        }
        let mut click = false;
        if input.item_step != 0 {
            let before = a.pocket.selected;
            a.next_item(&script, input.item_step.signum());
            click = before != a.pocket.selected;
        }
        if input.use_item {
            if let Some((tool, _)) = a.item() {
                click |= a.use_tool(&script, tool);
            }
        }
        if let Some(p) = input.toggle {
            click |= a.toggle(&script, p);
        }
        if click {
            self.sound(Cue::Event("podnies_inne"), None);
        }
    }
}
