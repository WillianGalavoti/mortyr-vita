//! Os inimigos dos 42 niveis, na dificuldade mais alta, atras do jogador.

mod common;

use mortyr_engine::game::{Game, GameInput, Power};
use mortyr_engine::{Camera, Player};

#[test]
fn enemies_stay_in_the_map_and_keep_moving() {
    let Some(mut d) = common::open() else { return };
    let (mut enemies, mut shots, mut stuck) = (0, 0, Vec::new());
    for n in 1..=42 {
        let (_, mut g) = d.game(n, 3);
        let r = common::patrol(&mut g, 200);
        assert!(r.pathless.is_empty(), "nivel {n}, sem caminho: {:#?}", r.pathless);
        assert!(r.outside.is_empty(), "nivel {n}, fora do mapa: {:#?}", r.outside);
        enemies += r.enemies;
        shots += r.shots;
        stuck.extend(r.stuck.into_iter().map(|s| format!("nivel {n}: {s}")));
    }
    println!("{enemies} inimigos, {shots} tiros, parados: {stuck:#?}");
    assert!(enemies > 900 && shots > 10_000);
    // Dois esperam atras de um portao (nivel 2), tres caem num patio (nivel 34) e
    // dois se cruzam num corredor (nivel 11).
    assert!(stuck.len() <= 6, "{stuck:#?}");
}

/// Nivel 1, dificuldade normal, com um soldado a 260 unidades.
fn face_a_soldier(d: &mut common::Data) -> (Game, usize) {
    let (_, mut g) = d.game(1, 1);
    g.player = Player::new([-1344, 1660, 64]);
    let soldier = (1..g.objects.len()).find(|i| g.objects[*i].pos == [-1344, 1920, 64]).unwrap();
    (g, soldier)
}

#[test]
fn an_alerted_soldier_hits_the_player() {
    let Some(mut d) = common::open() else { return };
    let (mut g, _) = face_a_soldier(&mut d);
    for m in g.minds.iter_mut() {
        m.alert = true;
    }
    for _ in 0..300 {
        g.step(GameInput::default(), &common::look(0.0));
    }
    assert!(g.energy() < 100);
}

#[test]
fn shots_kill_and_the_dead_stay_dead() {
    let Some(mut d) = common::open() else { return };
    let (mut g, soldier) = face_a_soldier(&mut d);
    let script = g.script.clone();
    g.arsenal.fill(&script);
    for t in 0..150 {
        let (a, b) = (g.player.eye(1.0), g.objects[soldier].body.unwrap().center);
        let v: [f32; 3] = std::array::from_fn(|k| b[k] as f32 - a[k]);
        let look = Camera { pos: a, yaw: v[0].atan2(v[1]), pitch: (-v[2]).atan2(v[0].hypot(v[1])) };
        let fire = g.objects[soldier].energy > 0;
        g.step(GameInput { fire, select: (t == 0).then_some(4), ..Default::default() }, &look);
    }
    assert_eq!((g.objects[soldier].energy.max(0), g.kills), (0, 1));
    let (pos, shots) = (g.objects[soldier].pos, g.minds[g.objects[soldier].ai.unwrap()].ammo);
    for _ in 0..200 {
        g.step(GameInput::default(), &common::look(0.0));
    }
    assert_eq!((g.objects[soldier].pos, g.minds[g.objects[soldier].ai.unwrap()].ammo), (pos, shots));
}

/// Com o `ausweis` o soldado alertado nao reconhece o jogador; a lanterna
/// desligada devolve o que sobrou.
#[test]
fn pocket_items_last_32_ticks_a_unit() {
    let Some(mut d) = common::open() else { return };
    let (mut g, _) = face_a_soldier(&mut d);
    let script = g.script.clone();
    g.arsenal.fill(&script);
    let look = common::look(0.0);
    for p in [Power::Disguise, Power::Flashlight] {
        g.step(GameInput { toggle: Some(p), ..Default::default() }, &look);
    }
    let torch = script.tool_of(Power::Flashlight as i32).unwrap();
    assert_eq!((g.arsenal.has(torch), g.arsenal.power(Power::Flashlight)), (0, 200 * 32));
    for _ in 0..64 {
        g.step(GameInput::default(), &look);
    }
    g.step(GameInput { toggle: Some(Power::Flashlight), ..Default::default() }, &look);
    assert_eq!((g.arsenal.has(torch), g.arsenal.power(Power::Flashlight)), (197, 0));
    for m in g.minds.iter_mut() {
        m.alert = true;
    }
    for _ in 0..300 {
        g.step(GameInput::default(), &look);
    }
    assert_eq!(g.energy(), 100);
    assert!(g.arsenal.power(Power::Disguise) > 0);
}
