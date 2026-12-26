//! Ronda pelos niveis procurando inimigos travados, sem caminho ou fora do mapa.

#[path = "../tests/common/mod.rs"]
mod common;

fn main() {
    let mut d = common::open().expect("MAIN.HAL");
    let mut levels: Vec<i32> = std::env::args().skip(1).filter_map(|a| a.parse().ok()).collect();
    if levels.is_empty() {
        levels = (1..=42).collect();
    }
    for n in levels {
        let (_, mut g) = d.game(n, 3);
        let r = common::patrol(&mut g, 200);
        println!(
            "nivel {n}: {} inimigos, {} tiros, {} sem caminho, {} travados, {} fora",
            r.enemies,
            r.shots,
            r.pathless.len(),
            r.stuck.len(),
            r.outside.len()
        );
        for (what, list) in [("sem caminho", &r.pathless), ("travado", &r.stuck), ("fora", &r.outside)] {
            for l in list {
                println!("   {what}: {l}");
            }
        }
    }
}
