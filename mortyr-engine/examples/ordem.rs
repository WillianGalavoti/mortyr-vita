//! Lista os niveis: titulo, clima, saidas e linha do IC.STD com o nivel inicial.
use mortyr_formats::{level::load_script, HalArchive, HalDir, LevelIndex};
fn main() {
    let path = std::env::var("MORTYR_MAIN_HAL").unwrap_or_else(|_| "MAIN.HAL".into());
    let mut hal = HalArchive::open(&path).unwrap();
    let e = hal.find_in(HalDir::Data, "IC.STD").cloned().unwrap();
    let t = hal.read(&e).unwrap();
    for l in String::from_utf8_lossy(&t).lines().filter(|l| ["level", "stage", "etap", "start", "first"].iter().any(|k| l.to_lowercase().contains(k))) { println!("IC: {l}"); }
    let index = LevelIndex::load(&mut hal).unwrap();
    for (n, s) in &index.stages {
        let _ = load_script(&mut hal, s);
        println!("{n:2} {} clima {} '{}'", s.map_file, s.weather, s.title);
    }
}
