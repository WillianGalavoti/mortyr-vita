//! O nivel 1 roda sem jogador ativo: ninguem cai para fora do mapa.

mod common;

use mortyr_engine::game::{GameInput, ObjectState};
use mortyr_engine::Camera;

#[test]
fn level_1_runs_for_20_seconds() {
    let Some(mut d) = common::open() else { return };
    let (level, mut g) = d.game(1, 1);
    let st = level.poz.player_start().unwrap();
    let look = Camera::from_player_start(st.pos, st.angle);
    assert_eq!(g.energy(), 100);
    for _ in 0..500 {
        g.step(GameInput::default(), &look);
    }
    // O ator 91 sao avioes de cenario, que ficam fora do mapa.
    let active: Vec<_> =
        g.objects.iter().filter(|o| o.state == ObjectState::Active && o.ai.is_some() && o.actor != 91).collect();
    assert_eq!(active.len(), 8);
    for o in active {
        assert!(g.world.contains([o.pos[0], o.pos[1], o.pos[2] - 32]), "ator {} fora do mapa em {:?}", o.actor, o.pos);
    }
    assert_eq!(g.energy(), 100);
}

/// Papel, porta trancada, chave largada pelo oficial, porta aberta e saida.
#[test]
fn level_1_can_be_finished() {
    let Some(mut d) = common::open() else { return };
    let (_, g) = d.game(1, 1);
    let mut w = common::Walker::new(g, false);
    assert!(w.run(60, 30000), "parou: {:#?}", w.log);
    assert_eq!(w.exit, Some(30));
    for step in ["papel 93", "aviso GoldenKey", "picked up: Golden key"] {
        assert!(w.log.iter().any(|l| l == step), "faltou {step:?}: {:#?}", w.log);
    }
}

/// O jogo novo comeca no 41 ("First Steps"), que leva ao 1 ("The Outer Citadel"):
/// o video do original mostra essa ordem (docs/09).
#[test]
fn a_new_game_starts_at_first_steps() {
    let Some(mut d) = common::open() else { return };
    assert_eq!(d.ic.first_level(), 41);
    let (level, g) = d.game(41, 1);
    assert_eq!(level.stage.title, "First Steps");
    let next: Vec<i32> = g.zones.iter().filter(|z| z.kind == 1).map(|z| z.param).collect();
    assert_eq!(next, [1]);
}

/// Tiro acende o clarao da boca (`blysk_startowy`), que apaga em 16 tiques.
#[test]
fn a_shot_flashes_and_the_flash_fades() {
    let Some(mut d) = common::open() else { return };
    let (level, mut g) = d.game(1, 1);
    let st = level.poz.player_start().unwrap();
    let look = Camera::from_player_start(st.pos, st.angle);
    let colors = d.ic.lamp_colors();
    let script = g.script.clone();
    g.arsenal.fill(&script);
    for _ in 0..60 {
        g.step(GameInput { select: Some(2), ..Default::default() }, &look);
    }
    assert_eq!(g.arsenal.current(), 2, "pistola");
    let mut first = None;
    for _ in 0..40 {
        g.step(GameInput { fire: true, ..Default::default() }, &look);
        if let Some(l) = g.lights(&look, &colors).into_iter().find(|l| l.intensity >= 0.99) {
            first = Some(l);
            break;
        }
    }
    let l = first.expect("nenhum clarao depois de atirar");
    // Pistola: tipo 4, forca 100. O IC.STD troca o azul do exe por laranja (16 149 242 em BGR).
    assert_eq!(l.color.map(|c| (c * 255.0).round() as u8), [242, 149, 16]);
    for _ in 0..40 {
        g.step(GameInput::default(), &look);
    }
    assert!(g.lights(&look, &colors).is_empty(), "clarao nao apagou: {:?}", g.lights(&look, &colors));
}

/// Gravar = guardar os comandos; carregar = refazer os tiques. So vale se o
/// jogo for deterministico.
#[test]
fn a_saved_game_replays_to_the_same_state() {
    use mortyr_engine::game::{SaveGame, TickRecord};
    let Some(mut d) = common::open() else { return };
    let (level, mut g) = d.game(1, 2);
    let st = level.poz.player_start().unwrap();
    let mut look = Camera::from_player_start(st.pos, st.angle);
    let script = g.script.clone();
    g.arsenal.fill(&script);
    let carry = g.loadout();
    let mut ticks = Vec::new();
    for t in 0..900 {
        let mut input = GameInput::default();
        input.walk.forward = t % 200 < 150;
        input.walk.left = t % 70 < 20;
        input.fire = t % 90 > 70;
        input.select = (t == 30).then_some(3);
        look.yaw += if t % 300 < 100 { 0.02 } else { -0.01 };
        look.pos = g.player.eye(0.0);
        ticks.push(TickRecord { input, look });
        g.step(input, &look);
    }
    let save = SaveGame { name: "teste".into(), level: 1, difficulty: 2, carry: Some(carry), ticks };
    let save = SaveGame::from_bytes(&save.to_bytes()).unwrap();

    let (_, mut h) = d.game_with(save.level, save.difficulty, save.carry.as_ref());
    for t in &save.ticks {
        h.step(t.input, &t.look);
    }
    assert_eq!(h.tick, g.tick);
    assert_eq!(h.player.eye(0.0), g.player.eye(0.0));
    assert_eq!(h.loadout(), g.loadout());
    let state = |g: &mortyr_engine::Game| g.objects.iter().map(|o| (o.pos, o.energy)).collect::<Vec<_>>();
    assert_eq!(state(&h), state(&g));
    eprintln!("replay: {} tiques, {} bytes, kills {}", g.tick, save.to_bytes().len(), g.kills);
    assert!(g.kills > 0 || g.player.eye(0.0) != Camera::from_player_start(st.pos, st.angle).pos, "nada aconteceu");
}

/// Reforco de arma: dano x4 e luz azul de forca 2; silenciador: som a meio volume (0x454650, 0x462cc0).
#[test]
fn weapon_boost_and_silencer_change_the_shot() {
    use mortyr_engine::game::{Cue, GameEvent, Power};
    let Some(mut d) = common::open() else { return };
    let colors = d.ic.lamp_colors();
    let mut fire = |power: Option<Power>| {
        let (level, mut g) = d.game(1, 1);
        let st = level.poz.player_start().unwrap();
        let look = Camera::from_player_start(st.pos, st.angle);
        let script = g.script.clone();
        g.arsenal.fill(&script);
        g.step(GameInput { select: Some(2), ..Default::default() }, &look);
        for _ in 0..60 {
            g.step(GameInput::default(), &look);
        }
        g.step(GameInput { toggle: power, ..Default::default() }, &look);
        if let Some(p) = power {
            assert!(g.arsenal.power(p) > 0, "{p:?} nao ligou");
        }
        g.events.clear();
        for _ in 0..40 {
            g.step(GameInput { fire: true, ..Default::default() }, &look);
            if let Some(s) = g.shots.iter().find(|s| s.owner == 0) {
                let gun = &script.weapons[2];
                let quiet = g.events.iter().any(|e| matches!(e, GameEvent::Sound { cue: Cue::Quiet(n), .. } if *n == gun.sound));
                let blue = g.lights(&look, &colors).iter().any(|l| l.color == [0.0, 0.0, 1.0] && l.intensity == 2.0);
                return (s.damage / gun.damage, quiet, blue);
            }
        }
        panic!("nao atirou");
    };
    assert_eq!(fire(None), (1, false, false));
    assert_eq!(fire(Some(Power::WeaponBoost)), (4, false, true));
    assert_eq!(fire(Some(Power::Silencer)), (1, true, false));
}

/// Correndo de lado ao longo de uma parede, a mira do original nao treme: o olho
/// e a boca da arma tem de ser do mesmo tique. Com o olho do tique anterior (o que
/// a tela interpola) ela saltava 13 pixels a 1080p, 25 vezes por segundo.
#[test]
fn the_moving_aim_does_not_shake_when_strafing() {
    let Some(mut d) = common::open() else { return };
    let (level, mut g) = d.game(1, 1);
    let st = level.poz.player_start().unwrap();
    let mut look = Camera::from_player_start(st.pos, st.angle);
    let script = g.script.clone();
    g.arsenal.fill(&script);
    let opt = mortyr_engine::RenderOptions::default();
    let (mut same, mut mixed) = (Vec::new(), Vec::new());
    for t in 0..80 {
        let mut i = GameInput::default();
        (i.walk.left, i.walk.right) = (t % 40 < 20, t % 40 >= 20);
        look.pos = g.player.eye(1.0);
        g.step(i, &look);
        for (f, out) in [(1.0, &mut same), (0.0, &mut mixed)] {
            look.pos = g.player.eye(f);
            let p = g.aim(&look).0;
            out.push(mortyr_engine::render::project(&look, (2, 2), &opt, p).unwrap()[0] * 540.0);
        }
    }
    let swing = |v: &[f32]| v.iter().fold(f32::MIN, |a, b| a.max(*b)) - v.iter().fold(f32::MAX, |a, b| a.min(*b));
    assert!(swing(&same) < 2.0, "{}", swing(&same));
    assert!(swing(&mixed) > 10.0, "{}", swing(&mixed));
}
