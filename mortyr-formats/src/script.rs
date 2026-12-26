//! Regras de jogo do `ZINF.STD`: atores com o roteiro completo (`operacja` e
//! seus comandos) e armas (`narzedzie`). Leitura como no exe (0x480cc0).
//!
//! [`crate::zinf`] le o mesmo arquivo so para nomear animacoes no visualizador.

use std::collections::BTreeMap;

/// Codigo de cada comando (indice na tabela de funcoes do exe).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Code {
    Obraz = 0,
    Animation = 1,
    Stoper = 4,
    Move = 5,
    Turn = 6,
    TurnTo = 7,
    Hero = 8,
    WallContact = 10,
    Smoke = 16,
    SmokeBurst = 17,
    Burn = 23,
    BurnMore = 24,
    Lamp = 26,
    HeroAnimation = 27,
    Sound = 29,
    IfAlive = 32,
    AimTurn = 34,
    Quake = 36,
    Pickup = 38,
    Brain = 39,
    Blast = 40,
    FadingLamp = 41,
    Landscape = 42,
    BarrelAnimation = 43,
    IconAnimation = 45,
    Respawn = 46,
    Light = 47,
    Puff = 48,
    Drop = 49,
    Alarm = 50,
    DirectionalAnimation = 51,
    EnemyContact = 52,
    DirectionalShot = 53,
    Attached = 54,
    NoPickup = 55,
    PickupSensor = 56,
    /// Comando sem efeito nas regras do port.
    Other = 255,
}

const COMMANDS: &[(&str, Code)] = &[
    ("obraz", Code::Obraz),
    ("animacja_naprzod", Code::Animation),
    ("stoper", Code::Stoper),
    ("ruch_obiektu", Code::Move),
    ("obrot_obiektu", Code::Turn),
    ("obrot_docelowy", Code::TurnTo),
    ("ruch_bohatera", Code::Hero),
    ("mur_kolizja", Code::WallContact),
    ("emisja_dymu", Code::Smoke),
    ("eksplozja_dymowa", Code::SmokeBurst),
    ("spalanie", Code::Burn),
    ("dopalanie", Code::BurnMore),
    ("zarowka", Code::Lamp),
    ("animacja_bohatera", Code::HeroAnimation),
    ("odglos", Code::Sound),
    ("jesli_zyje", Code::IfAlive),
    ("obrot_do_strzalu", Code::AimTurn),
    ("trzesienie_ziemi", Code::Quake),
    ("zawartosc_skrzynki", Code::Pickup),
    ("sternik", Code::Brain),
    ("wybuch_benzyny", Code::Blast),
    ("zarowka_gasnaca", Code::FadingLamp),
    ("krajobraz", Code::Landscape),
    ("animacja_beczki", Code::BarrelAnimation),
    ("animacja_ikony", Code::IconAnimation),
    ("regeneracja_przedmiotu", Code::Respawn),
    ("swiatlo", Code::Light),
    ("dymek", Code::Puff),
    ("emisja_zapasow", Code::Drop),
    ("alarmuj_okolice", Code::Alarm),
    ("animacja_kierunkowa", Code::DirectionalAnimation),
    ("kolizja_z_wrogiem", Code::EnemyContact),
    ("strzal_kierunkowy", Code::DirectionalShot),
    ("pozycja_wzgledna", Code::Attached),
    ("zabron_podnoszenia", Code::NoPickup),
    ("czujnik_podniesienia", Code::PickupSensor),
    ("animacja_wstecz", Code::Other),
    ("animacja_nw", Code::Other),
    ("kolizje_obiektu", Code::Other),
    ("ekran_informacyjny", Code::Other),
    ("ruch_pocisku", Code::Other),
    ("oswietlenie", Code::Other),
    ("lot_obiektu", Code::Other),
    ("dymienie", Code::Other),
    ("eksplozja_odlamkowa", Code::Other),
    ("ruch_odlamku", Code::Other),
    ("obk_kolizja", Code::Other),
    ("ob_eksplozja_odlamkowa", Code::Other),
    ("animacja_szkielka", Code::Other),
    ("ruch_kamienia", Code::Other),
    ("sterownik", Code::Other),
    ("wybor_drugiej_fazy", Code::Other),
    ("regeneracja", Code::Other),
    ("obsluga_strzalu", Code::Other),
    ("obsluga_ran", Code::Other),
    ("eksplozja_iskier", Code::Other),
    ("animacja_owad", Code::Other),
    ("osmalenie_scian", Code::Other),
];

/// Constantes em maiusculas aceitas pelo leitor de numeros do exe (0x497640).
const CONSTANTS: &[(&str, i32)] = &[
    ("TRUE", 1),
    ("FALSE", 0),
    ("POCISK_A", 0),
    ("POCISK_B", 1),
    ("POCISK_C", 2),
    ("POCISK_D", 3),
    ("POCISK_E", 4),
    ("POCISK_F", 5),
    ("POCISK_G", 6),
    ("POCISK_H", 7),
    ("KARTA_A", 8),
    ("KARTA_B", 9),
    ("KARTA_C", 10),
    ("OSLONA", 0x10),
    ("APTECZKA", 0x11),
    ("PLECAK_LOT", 0x12),
    ("NOKTOWIZOR", 0x13),
    ("LATARKA", 0x14),
    ("BUTLA_TLENU", 0x15),
    ("NIEWIDZIALNOSC", 0x16),
    ("KWAS_SKAF", 0x17),
    ("WZMACNIACZ_BRONI", 0x18),
    ("SUPER_OSLONA", 0x19),
    ("TLUMIK", 0x1A),
    ("PODCZERWIEN", 0x1B),
    ("BRON_A", 0x28),
    ("BRON_B", 0x29),
    ("BRON_C", 0x2A),
    ("BRON_D", 0x2B),
    ("BRON_E", 0x2C),
    ("BRON_F", 0x2D),
    ("BRON_G", 0x2E),
    ("BRON_H", 0x2F),
    ("BRON_I", 0x30),
    ("BRON_J", 0x31),
    ("BRON_K", 0x32),
    ("BRON_L", 0x33),
    ("FLAGA_A", 0x50),
    ("FLAGA_B", 0x51),
];

/// Parametros do `sternik` (a IA), com os padroes do exe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Brain {
    /// 1 segue o caminho, 2 encara o jogador, 3 patrulha sem alerta; +8 voa ou nada.
    pub mode: i32,
    pub speed: i32,
    pub turn: i32,
    /// Quadro, janela e operacao ao ver o jogador.
    pub sees: [i32; 3],
    /// Idem, com o jogador a distancia de corpo a corpo.
    pub melee: [i32; 3],
    /// Idem, com o jogador na mira.
    pub shoot: [i32; 3],
    /// Operacoes: ferido A, ferido B, morto.
    pub hurt: [i32; 3],
    pub timeout: [i32; 2],
    /// Arma, x, y, z da boca e tique do disparo.
    pub weapon: [i32; 5],
    /// Tique, operacao e repeticoes do novo tiro.
    pub again: [i32; 3],
    /// Tique, chance %, operacao, chance %, operacao.
    pub random: [i32; 5],
    /// Ligado, tique, operacao com municao, operacao sem municao.
    pub change: [i32; 4],
    /// Tique e operacao se o jogador esta visivel.
    pub in_sight: [i32; 2],
}

impl Default for Brain {
    fn default() -> Self {
        Brain {
            mode: 0,
            speed: 0,
            turn: 0,
            sees: [0, 0, -1],
            melee: [0, 0, -1],
            shoot: [0, 0, -1],
            hurt: [-1; 3],
            timeout: [0, -1],
            weapon: [-1, 0, 0, -40, 0],
            again: [0, -1, 0],
            random: [-1, 0, -1, 0, -1],
            change: [0, -1, -1, -1],
            in_sight: [0, -1],
        }
    }
}

/// Explosao com tiques marcados (`wybuch_benzyny`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Blast {
    /// Tique, altura e tipo de cada explosao visual.
    pub bursts: [[i32; 3]; 4],
    /// Raio e dano por tique a partir do segundo.
    pub area: [i32; 2],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub code: Code,
    /// Numeros na ordem do arquivo (o registro do exe tem +4 + 2i para o i-esimo).
    pub args: Vec<i32>,
    pub brain: Option<Box<Brain>>,
    pub blast: Option<Blast>,
}

impl Command {
    pub fn arg(&self, i: usize) -> i32 {
        self.args.get(i).copied().unwrap_or(0)
    }
}

/// Bloco de animacao de uma operacao.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AnimBlock {
    pub anim: i32,
    /// Em meios quadros.
    pub start: i32,
    pub count: i32,
    /// Centro e metade da caixa de colisao.
    pub add: [i32; 3],
    pub half: [i32; 3],
    pub mask: i32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ActorDef {
    pub number: i32,
    pub name: String,
    pub energy: i32,
    pub aggression: i32,
    pub vulnerable: i32,
    pub shield: i32,
    /// 1 jogador, 2 inimigo, 4 item, 8 efeito, 16 decoracao.
    pub class: i32,
    /// Primeira arma citada no roteiro; -1 = nenhuma.
    pub weapon: i32,
    /// Velocidade final de queda, flutua, queda fatal, atrito ao ser empurrado.
    pub active: [i32; 4],
    pub panic: i32,
    pub seek_health: i32,
    pub seek_ammo: i32,
    pub keep_distance: i32,
    pub ammo: i32,
    pub attack_again: i32,
    pub no_reduction: bool,
    /// Chance (%) de parar ao ser ferido.
    pub hurt_chance: i32,
    pub sharp_eyes: bool,
    /// Distancia de corpo a corpo.
    pub melee: i32,
    pub auto_alarm: bool,
    /// 0 mudo, 1 so tiros, 2 tudo.
    pub sounds: i32,
    pub accuracy: f32,
    /// Roteiro por operacao, na ordem em que o exe executa (do ultimo comando
    /// do arquivo para o primeiro: 0x487700 insere sempre no comeco).
    pub ops: Vec<Vec<Command>>,
}

impl ActorDef {
    fn new(number: i32) -> ActorDef {
        ActorDef {
            number,
            weapon: -1,
            active: [70, 1, 0, 4],
            keep_distance: 1,
            ammo: 200,
            hurt_chance: 20,
            melee: 96,
            auto_alarm: true,
            sounds: 2,
            accuracy: 1.0,
            ..Default::default()
        }
    }

    pub fn anim(&self, op: i32) -> Option<AnimBlock> {
        self.ops.get(op as usize)?.iter().find_map(Command::anim)
    }

    /// Conteudo do item: (tipo, quantidade, municao).
    pub fn contents(&self) -> Option<(i32, i32, i32)> {
        self.ops.first()?.iter().find(|c| c.code == Code::Pickup).map(|c| (c.arg(0), c.arg(1), c.arg(4)))
    }
}

impl Command {
    pub fn anim(&self) -> Option<AnimBlock> {
        use Code::*;
        match self.code {
            Animation | HeroAnimation | DirectionalAnimation | BarrelAnimation | IconAnimation | Landscape => {
                let a = |i| self.arg(i);
                Some(AnimBlock {
                    anim: a(0),
                    start: a(1),
                    count: a(2),
                    add: [a(3), a(4), a(5)],
                    half: [a(6), a(7), a(8)],
                    mask: a(10),
                })
            }
            _ => None,
        }
    }
}

/// Um disparo da rajada (`dane_strzalu`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shot {
    /// Tiques depois do gatilho.
    pub delay: i32,
    /// Direita, frente e altura da boca.
    pub pos: [i32; 3],
    /// Desvio vertical, em 1/4096.
    pub rise: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WeaponDef {
    pub number: i32,
    pub name: String,
    /// Tipo do item (0x28.. armas, 0.. municao, 8..10 chaves...).
    pub item: i32,
    pub icon: i32,
    pub initial: i32,
    pub max: i32,
    /// Indice da ferramenta que e a municao; -1 = nao gasta.
    pub ammo: i32,
    pub anim: i32,
    pub damage: i32,
    pub sound: i32,
    pub wall_sound: i32,
    pub body_sound: i32,
    pub stars: i32,
    pub image: i32,
    pub speed: i32,
    /// Tiques entre disparos.
    pub cooldown: i32,
    /// Clarao do tiro: cor e forca.
    pub flash: Option<[i32; 2]>,
    /// Luz do projetil em voo (`swiatlo_w_locie`): cor e forca.
    pub glow: Option<[i32; 2]>,
    pub end_flash: Option<[i32; 2]>,
    /// Raio da explosao; -1 = nao explode.
    pub blast: i32,
    /// Bits do comportamento do projetil (1 cai, 2 quica, 8 gira).
    pub motion: i32,
    pub shots: Vec<Shot>,
    /// Inicio de parado e duracao de andar; inicio e duracao das duas pausas;
    /// inicio do tiro; tiques ate a pausa.
    pub frames: [i32; 8],
    /// Efeitos ao bater em parede, corpo e decoracao.
    pub impact: [i32; 3],
    /// Recarrega a cada N tiros (0 = nunca).
    pub reload: i32,
    pub smoke: i32,
    pub recoil: i32,
    pub napalm: bool,
    pub wall_mark: i32,
    /// `kolizja_mur`: coluna do som de parede no TXMAT; -1 = mudo.
    pub wall_kind: i32,
    /// Dispersao nas maos do inimigo e do jogador.
    pub enemy_spread: f32,
    pub player_spread: f32,
}

#[derive(Debug, Clone, Default)]
pub struct Script {
    pub actors: BTreeMap<i32, ActorDef>,
    pub weapons: Vec<WeaponDef>,
    /// Numero da animacao -> arquivo OBB.
    pub files: BTreeMap<i32, String>,
}

fn number(s: &str) -> Option<i32> {
    s.parse().ok().or_else(|| CONSTANTS.iter().find(|c| c.0 == s).map(|c| c.1))
}

/// Linha quebrada em `chave numeros...`.
fn groups<'a>(w: &[&'a str]) -> Vec<(&'a str, Vec<i32>)> {
    let mut out: Vec<(&str, Vec<i32>)> = Vec::new();
    for s in w {
        match (number(s), out.last_mut()) {
            (Some(v), Some(g)) => g.1.push(v),
            _ => out.push((s, Vec::new())),
        }
    }
    out
}

fn fill<const N: usize>(dst: &mut [i32; N], src: &[i32]) {
    for (d, s) in dst.iter_mut().zip(src) {
        *d = *s;
    }
}

impl Script {
    pub fn parse(data: &[u8]) -> Script {
        let text: String = data.iter().map(|&b| if b < 128 { b as char } else { '?' }).collect();
        let mut out = Script::default();
        let mut actor: Option<i32> = None;
        let mut op = 0usize;
        let mut weapon: Option<WeaponDef> = None;
        for line in text.lines() {
            let code = line.split("//").next().unwrap_or("");
            let w: Vec<&str> =
                code.split(|c: char| c.is_whitespace() || "=,;()]".contains(c)).filter(|s| !s.is_empty()).collect();
            let Some(&first) = w.first() else { continue };
            match first {
                "rem" => continue,
                "eof" | "end" => break,
                "plik_anim" if w.len() >= 3 => {
                    if let Some(n) = number(w[2]) {
                        out.files.entry(n).or_insert_with(|| w[1].to_ascii_uppercase());
                    }
                    continue;
                }
                "aktor" if w.len() >= 7 => {
                    let n: Vec<i32> = w[1..7].iter().map(|s| number(s).unwrap_or(0)).collect();
                    let mut a = ActorDef::new(n[0]);
                    (a.energy, a.aggression, a.vulnerable, a.shield, a.class) = (n[1], n[2], n[3], n[4], n[5]);
                    a.name = w.get(7).unwrap_or(&"").to_string();
                    out.actors.insert(a.number, a);
                    actor = Some(n[0]);
                    continue;
                }
                "narzedzie" => {
                    out.weapons.extend(weapon.take());
                    weapon = Some(WeaponDef::new(w.get(1).and_then(|s| number(s)).unwrap_or(0)));
                    actor = None;
                    continue;
                }
                "nazwa" => {
                    if let Some(x) = &mut weapon {
                        x.name = w[1..].join(" ");
                    }
                    continue;
                }
                _ => {}
            }
            if let Some(x) = &mut weapon {
                for (k, v) in groups(&w) {
                    x.set(k, &v);
                }
                continue;
            }
            let Some(a) = actor.and_then(|n| out.actors.get_mut(&n)) else { continue };
            for (k, v) in groups(&w) {
                if k == "operacja" {
                    op = v.first().copied().unwrap_or(0).max(0) as usize;
                    if a.ops.len() <= op {
                        a.ops.resize_with(op + 1, Vec::new);
                    }
                } else if a.ops.is_empty() {
                    a.set(k, &v);
                } else {
                    a.command(op, k, &v);
                }
            }
        }
        out.weapons.extend(weapon);
        out.weapons.sort_by_key(|w| w.number);
        out
    }

    pub fn weapon(&self, n: i32) -> Option<&WeaponDef> {
        self.weapons.iter().find(|w| w.number == n)
    }

    /// Ferramenta que guarda o tipo de item dado (procura do exe, 0x45f9a0).
    pub fn tool_of(&self, item: i32) -> Option<usize> {
        self.weapons.iter().position(|w| w.item == item)
    }
}

impl ActorDef {
    fn set(&mut self, key: &str, v: &[i32]) {
        let Some(&x) = v.first() else { return };
        match key {
            "param_akt" => fill(&mut self.active, v),
            "panika" => self.panic = x,
            "szukaj_apteczek" => self.seek_health = x,
            "szukaj_amunicji" => self.seek_ammo = x,
            "trzymaj_dystans" => self.keep_distance = x,
            "ilosc_amunicji" => self.ammo = x,
            "losowosc_zranienia" => self.hurt_chance = x,
            "ponowny_atak" => self.attack_again = x,
            "zabron_redukcji" => self.no_reduction = x != 0,
            "dobry_wzrok" => self.sharp_eyes = x != 0,
            "kontakt_bezposredni" => self.melee = x,
            "automatyczny_alarm" => self.auto_alarm = x != 0,
            "standardowe_odglosy" => self.sounds = x,
            "celnosc" => self.accuracy = x as f32 * 0.01,
            _ => {}
        }
    }

    fn command(&mut self, op: usize, key: &str, v: &[i32]) {
        let list = &mut self.ops[op];
        // `rodzaj`, `moc` etc. nao sao comandos; `odglos` dentro de um
        // `alarmuj_okolice` e um campo dele.
        let field = key == "odglos" && !v.is_empty();
        if let Some(&(_, code)) = COMMANDS.iter().find(|c| c.0 == key).filter(|_| !field) {
            list.insert(
                0,
                Command {
                    code,
                    args: v.to_vec(),
                    brain: (code == Code::Brain).then(Default::default),
                    blast: (code == Code::Blast).then(|| Blast { bursts: [[-1, 0, 0]; 4], area: [0; 2] }),
                },
            );
            return;
        }
        let Some(c) = list.first_mut() else { return };
        if let Some(b) = &mut c.brain {
            let one = |d: &mut i32| *d = v.first().copied().unwrap_or(0);
            match key {
                "tryb_pracy" => one(&mut b.mode),
                "szybkosc" => one(&mut b.speed),
                "obrot" => one(&mut b.turn),
                "gracz_widoczny" => fill(&mut b.sees, v),
                "w_zasiegu_strzalu_a" => fill(&mut b.melee, v),
                "w_zasiegu_strzalu_b" => fill(&mut b.shoot, v),
                "utrata_energi" => fill(&mut b.hurt, v),
                "timeout" => fill(&mut b.timeout, v),
                "przedmiot" => {
                    fill(&mut b.weapon, v);
                    if b.weapon[0] >= 0 {
                        self.weapon = b.weapon[0];
                    }
                }
                "dogodna_pozycja" => fill(&mut b.again, v),
                "losowosc" => fill(&mut b.random, v),
                "przemiana" => fill(&mut b.change, v),
                "w_zasiegu_widocznosci" => fill(&mut b.in_sight, v),
                _ => {}
            }
        } else if let Some(b) = &mut c.blast {
            match key {
                "wybuch_a" => fill(&mut b.bursts[0], v),
                "wybuch_b" => fill(&mut b.bursts[1], v),
                "wybuch_c" => fill(&mut b.bursts[2], v),
                "wybuch_d" => fill(&mut b.bursts[3], v),
                "pole_razenia" => fill(&mut b.area, v),
                _ => {}
            }
        } else {
            c.args.extend(v);
        }
    }
}

impl WeaponDef {
    fn new(number: i32) -> WeaponDef {
        WeaponDef {
            number,
            name: String::new(),
            item: -1,
            icon: 0,
            initial: 0,
            max: 0,
            ammo: -1,
            anim: -1,
            damage: 0,
            sound: -1,
            wall_sound: -1,
            body_sound: -1,
            stars: -1,
            image: 0,
            speed: 32,
            cooldown: 20,
            flash: None,
            glow: None,
            end_flash: None,
            blast: -1,
            motion: 0,
            shots: Vec::new(),
            frames: [0, 0x15, 0x15, 0x4B, 0x15, 0x4B, 0x60, 0x104],
            impact: [-1; 3],
            reload: 0,
            smoke: 0,
            recoil: 0,
            napalm: false,
            wall_mark: 0,
            wall_kind: -1,
            enemy_spread: 1.0,
            player_spread: 0.0,
        }
    }

    fn set(&mut self, key: &str, v: &[i32]) {
        let Some(&x) = v.first() else { return };
        let pair = || Some([x, v.get(1).copied().unwrap_or(0)]);
        match key {
            "typ_przedmiotu" => self.item = x,
            "ikona" => self.icon = x,
            "bohater_ma" => self.initial = x,
            "bohater_ma_max" => self.max = x,
            "ammo_przedm" => self.ammo = x,
            "animacja" => self.anim = x,
            "sila_razenia" => self.damage = x,
            "odglos" => self.sound = x,
            "hitwall" => self.wall_sound = x,
            "hitobkt" => self.body_sound = x,
            "stars" => self.stars = x,
            "obraz" => self.image = x,
            "predkosc" => self.speed = x,
            "strzelnosc" => self.cooldown = x,
            "blysk_startowy" => self.flash = pair(),
            "swiatlo_w_locie" => self.glow = pair(),
            "blysk_koncowy" => self.end_flash = pair(),
            "pole_razenia_pocisku" => self.blast = x,
            "model_pocisku" => self.motion = x,
            "dane_strzalu" if v.len() >= 6 => {
                self.shots.push(Shot { delay: v[1], pos: [v[2], v[3], v[4]], rise: v[5] });
            }
            "dane_broni" => fill(&mut self.frames, v),
            "obsluga_kolizji" => fill(&mut self.impact, v),
            "przeladowanie" => self.reload = x,
            "dymienie" => self.smoke = x,
            "odrzut" => self.recoil = x,
            "napalm" => self.napalm = x != 0,
            "kolizja_mur" => self.wall_kind = x,
            "slad_na_scianie" => self.wall_mark = x,
            "celnosc_broni_wrogow" => self.enemy_spread = x as f32 * 0.01,
            "celnosc_broni_gracza" => self.player_spread = x as f32 * 0.01,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_brain_weapon_and_order() {
        let s = Script::parse(
            b" aktor 1 20 1 1 1 2 soldado\n panika 15\n operacja 0\n animacja_naprzod\n anim_nr 4 start 2 liczba_obr 8\n\
              add_x 0 add_y 0 add_z -32\n szer_x 14 szer_y 14 szer_z 32\n aktywnosc 1 maska 5\n sternik\n szybkosc 6\n\
              przedmiot 3 -6 16 -52 2\n emisja_zapasow\n czas 10\n los_energia 0\n\
              narzedzie 3\n typ_przedmiotu BRON_C\n sila_razenia 20\n dane_strzalu 0 0 12 20 -50 0 0\n nazwa  Mauser Rifle\n",
        );
        let a = &s.actors[&1];
        assert_eq!((a.panic, a.class, a.weapon), (15, 2, 3));
        // O exe executa do ultimo para o primeiro.
        assert_eq!(a.ops[0].iter().map(|c| c.code).collect::<Vec<_>>(), [Code::Drop, Code::Brain, Code::Animation]);
        let an = a.anim(0).unwrap();
        assert_eq!((an.anim, an.start, an.count, an.add[2], an.half, an.mask), (4, 2, 8, -32, [14, 14, 32], 5));
        assert_eq!(a.ops[0][1].brain.as_ref().unwrap().weapon, [3, -6, 16, -52, 2]);
        let w = s.weapon(3).unwrap();
        assert_eq!((w.item, w.damage, w.name.as_str()), (0x2A, 20, "Mauser Rifle"));
        assert_eq!(w.shots, [Shot { delay: 0, pos: [12, 20, -50], rise: 0 }]);
    }
}
