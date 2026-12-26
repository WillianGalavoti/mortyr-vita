//! Nivel aberto: regras, desenho, som e troca de nivel.

use crate::audio::Audio;
use crate::config::Config;
use crate::menu::keyed;
use crate::Res;
use mortyr_engine::actors::{ActorModels, Frame};
use mortyr_engine::entities::TICKS_PER_SECOND;
use mortyr_engine::game::{Loadout, Power, Rules, SaveGame, TickRecord};
use mortyr_engine::player::DEFAULT_MAX_SPEED;
use mortyr_engine::hud::ui_scale;
use mortyr_engine::sprite::{rect, Blend};
use mortyr_engine::game::Banner;
use mortyr_engine::render::{project, Sight};
use mortyr_engine::{
    weather, Camera, CollisionWorld, Crosshair, Effects, Fog, FogVolume, Game, GameEvent, GameFont, GameInput, GlFlavor, Hud,
    LevelScene, MessageLog, ModelRenderer, Pass, Player, RenderOptions, Renderer, SpriteRenderer, Weather, Zoom, MAX_VOLUMES,
};
use mortyr_formats::glos::SoundTable;
use mortyr_formats::level::load_script;
use mortyr_formats::{HalArchive, HalDir, IcFile, Level, LevelIndex};
use std::collections::VecDeque;
use std::fs::File;
use std::io::BufReader;
use std::rc::Rc;
use std::time::Instant;

/// Duracao de um tique do jogo, em segundos.
const TICK: f32 = 1.0 / TICKS_PER_SECOND;
/// Tiques de um aviso central (0x468160).
const BANNER_TIME: i32 = 100;
/// Posicoes da media que amacia a mira (0x446a10). O exe guarda uma por tique.
const AIM_FRAMES: usize = 8;

pub type Hal = HalArchive<BufReader<File>>;

pub struct Viewer {
    pub hal: Hal,
    pub index: LevelIndex,
    pub ic: IcFile,
    pub level_no: i32,
    pub level: Level,
    pub camera: Camera,
    pub start: Camera,
    pub scene_info: String,
    /// Cena sem os vertices (ja na GPU): caixas dos voxels e PVS.
    pub scene: LevelScene,
    pub game: Game,
    pub difficulty: usize,
    /// Modo jogador (F6); `false` = voo livre, com as regras paradas.
    pub playing: bool,
    pub show_objects: bool,
    pub show_hidden: bool,
    /// O que o jogador trazia ao entrar no nivel, para recomecar.
    entry: Option<Loadout>,
    /// Comandos de cada tique desde a entrada no nivel (o jogo gravado).
    journal: Vec<TickRecord>,
    /// Refazendo um jogo gravado: sem som.
    replaying: bool,
    /// O jogo acabou (zona de fim de jogo): o laco toca o video final.
    pub ended: bool,
    lamp_colors: Vec<[u8; 3]>,
    models: ModelRenderer,
    actors: ActorModels,
    sprites: SpriteRenderer,
    hud: Hud,
    font: GameFont,
    effects: Effects,
    pub audio: Audio,
    messages: MessageLog,
    /// Avisos centrais: desenho e tiques restantes, na ordem de [`Banner::ALL`].
    banners: [(Option<usize>, i32); 4],
    zoom: Zoom,
    /// Tipo da mira, 0..3.
    crosshair: u8,
    /// A mira segue o ponto de impacto (exe, "aim on"); senao fica no centro.
    moving_aim: bool,
    show_fog: bool,
    show_weather: bool,
    lookspring: bool,
    /// Lookspring em curso e a inclinacao que ele deixou no ultimo tique.
    centering: bool,
    last_pitch: f32,
    /// Ultimas posicoes da mira, em meias alturas de tela a partir do centro.
    aim: VecDeque<[f32; 2]>,
    /// Media no tique anterior e no atual.
    aim_mean: [[f32; 2]; 2],
    /// Papel aberto na tela: o jogo espera.
    pub note: Option<usize>,
    shake: i32,
    /// Tempo acumulado desde o ultimo tique, em segundos.
    tick_rest: f32,
    pub verbose: bool,
}

/// Uma linha do roteiro de teste.
struct Step {
    input: GameInput,
    /// Giro e inclinacao, em graus, antes do passo.
    turn: [f32; 2],
    ticks: u32,
    all_weapons: bool,
    /// Mira o inimigo vivo mais proximo a cada tique.
    aim: bool,
    zoom: bool,
    /// Para prints: poe o jogador neste ponto antes do passo.
    place: Option<[i32; 3]>,
    /// Para prints: mostra o aviso central deste numero.
    banner: Option<usize>,
}

/// Le um roteiro como `frente:50,frente+pulo:2,giro=90:1,arma=4:40,tiro:20`:
/// teclas separadas por `+` e quantos tiques ficam apertadas.
fn parse_script(s: &str) -> Res<Vec<Step>> {
    let mut out = Vec::new();
    for step in s.split(',') {
        let (keys, n) = step.split_once(':').ok_or_else(|| format!("passo sem tiques: {step}"))?;
        let mut s = Step { input: GameInput::default(), turn: [0.0; 2], ticks: n.parse()?, all_weapons: false, aim: false, zoom: false, place: None, banner: None };
        for k in keys.split('+') {
            let w = &mut s.input.walk;
            match k {
                "frente" => w.forward = true,
                "tras" => w.back = true,
                "esquerda" => w.left = true,
                "direita" => w.right = true,
                "pulo" => w.jump = true,
                "agacha" => w.crouch = true,
                "anda" => w.walk = true,
                "tiro" => s.input.fire = true,
                "usa" => s.input.use_item = true,
                "lanterna" => s.input.toggle = Some(Power::Flashlight),
                "noturna" => s.input.toggle = Some(Power::NightVision),
                "infra" => s.input.toggle = Some(Power::Infrared),
                "mochila" => s.input.toggle = Some(Power::Jetpack),
                "voa" => w.booster = true,
                "chute" => s.input.kick = true,
                "armas" => s.all_weapons = true,
                "mira" => s.aim = true,
                "zoom" => s.zoom = true,
                "parado" => {}
                _ => match k.split_once('=') {
                    Some(("giro", g)) => s.turn[0] = g.parse()?,
                    Some(("olha", g)) => s.turn[1] = g.parse()?,
                    Some(("arma", g)) => s.input.select = Some(g.parse()?),
                    Some(("lugar", g)) => {
                        let v = g.split('/').map(str::parse).collect::<Result<Vec<i32>, _>>()?;
                        s.place = Some(v.try_into().map_err(|_| "lugar=X/Y/Z")?);
                    }
                    Some(("aviso", g)) => s.banner = Some(g.parse::<usize>()?.min(3)),
                    Some(("roda", g)) => s.input.wheel = g.parse()?,
                    _ => return Err(format!("tecla desconhecida no roteiro: {k}").into()),
                },
            }
        }
        out.push(s);
    }
    Ok(out)
}

fn read(hal: &mut Hal, dir: HalDir, name: &str) -> Res<Vec<u8>> {
    let e = hal.find_in(dir, name).cloned().ok_or_else(|| format!("{name} nao existe no pacote"))?;
    Ok(hal.read(&e)?)
}

/// Le o nivel e monta as regras dele.
fn open_level(
    hal: &mut Hal,
    index: &LevelIndex,
    ic: &IcFile,
    n: i32,
    difficulty: usize,
    carry: Option<&Loadout>,
) -> Res<(Level, Game)> {
    let level = Level::load(hal, index, n)?;
    let speed = ic.values("max_speed_boh").next().and_then(|v| v.first()).map_or(DEFAULT_MAX_SPEED, |v| *v as i32);
    let world = CollisionWorld::build(&level, &index.txtab, &index.txmat, speed);
    let script = Rc::new(load_script(hal, &level.stage)?);
    let game = Game::new(&level, script, world, Rules::new(ic, difficulty), carry);
    Ok((level, game))
}

impl Viewer {
    pub fn new(mut hal: Hal, sdl: &sdl2::Sdl, flavor: GlFlavor, r: &mut Renderer, n: i32, difficulty: usize) -> Res<Viewer> {
        let index = LevelIndex::load(&mut hal)?;
        let ic = IcFile::parse(&read(&mut hal, HalDir::Data, "IC.STD")?);
        let table = SoundTable::parse(&read(&mut hal, HalDir::Sound, "GLOS.STD")?);
        let mut sprites = SpriteRenderer::new(flavor)?;
        let hud = Hud { panel: sprites.load(&mut hal, HalDir::Gfx, "panel.bmp")?.ok_or("panel.bmp nao existe")?, place: Default::default() };
        let glyphs = read(&mut hal, HalDir::Data, "ZFONT.DAT")?;
        let font = GameFont::new(&mut sprites, &glyphs, &read(&mut hal, HalDir::Data, "ZFONT.TAB")?);
        let effects = Effects::new();
        let mut banners = [(None, 0); 4];
        for (slot, b) in banners.iter_mut().zip(Banner::ALL) {
            slot.0 = keyed(&mut sprites, &mut hal, b.file())?;
        }
        let (level, game) = open_level(&mut hal, &index, &ic, n, difficulty, None)?;
        let scene = LevelScene::build(&mut hal, &level, &index.txtab)?;
        let mut v = Viewer {
            audio: Audio::new(sdl, table),
            lamp_colors: ic.lamp_colors().to_vec(),
            hal,
            index,
            ic,
            level_no: n,
            level,
            camera: Camera::from_player_start([0; 3], 0),
            start: Camera::from_player_start([0; 3], 0),
            scene_info: String::new(),
            scene,
            game,
            difficulty,
            playing: false,
            show_objects: true,
            show_hidden: false,
            entry: None,
            journal: Vec::new(),
            replaying: false,
            ended: false,
            models: ModelRenderer::new(flavor)?,
            actors: ActorModels::default(),
            sprites,
            hud,
            font,
            effects,
            messages: MessageLog::default(),
            banners,
            zoom: Zoom::default(),
            crosshair: 2,
            moving_aim: false,
            show_fog: true,
            show_weather: true,
            lookspring: false,
            centering: false,
            last_pitch: 0.0,
            aim: VecDeque::new(),
            aim_mean: [[0.0; 2]; 2],
            note: None,
            shake: 0,
            tick_rest: 0.0,
            verbose: false,
        };
        v.enter(r)?;
        Ok(v)
    }

    /// Troca de nivel; `carry` = o que o jogador leva.
    pub fn load(&mut self, r: &mut Renderer, n: i32, carry: Option<Loadout>) -> Res<()> {
        let (level, game) = open_level(&mut self.hal, &self.index, &self.ic, n, self.difficulty, carry.as_ref())?;
        self.scene = LevelScene::build(&mut self.hal, &level, &self.index.txtab)?;
        (self.level, self.game, self.level_no, self.entry) = (level, game, n, carry);
        self.journal.clear();
        self.enter(r)
    }

    /// Envia o nivel atual para a GPU e poe a camera no inicio.
    fn enter(&mut self, r: &mut Renderer) -> Res<()> {
        let t = Instant::now();
        r.upload(&self.scene);
        let st = self.level.poz.player_start().ok_or("POZ sem inicio do jogador")?;
        self.start = Camera::from_player_start(st.pos, st.angle);
        self.camera = self.start;
        let s = &self.scene.stats;
        self.scene_info = format!(
            "{} faces, {} triangulos, {} texturas ({} atlas){}",
            s.faces,
            s.triangles,
            self.scene.textures.len(),
            s.atlases_loaded,
            if self.level.lam.is_none() { ", sem LAM" } else { "" }
        );
        for b in &mut self.scene.batches {
            b.vertices = Vec::new();
        }
        self.scene.textures.clear();
        self.actors = ActorModels::load(&mut self.hal, &self.game, &mut self.models)?;
        // As folhas entram no fim da lista de texturas; a do aviso sai antes.
        self.close_note();
        self.effects.enter(&mut self.sprites, &mut self.hal, &self.level)?;
        self.audio.silence();
        (self.shake, self.tick_rest) = (0, 0.0);
        self.zoom.reset();
        self.clear_aim();
        self.banners.iter_mut().for_each(|b| b.1 = 0);
        // O nome do nivel entra no registro.
        if !self.level.stage.title.is_empty() {
            let title = self.level.stage.title.clone();
            self.say(title);
        }
        println!("nivel {}: {} em {:.0} ms", self.level_no, self.scene_info, t.elapsed().as_secs_f64() * 1000.0);
        Ok(())
    }

    /// Jogo gravado: o nivel, o que o jogador trouxe e os tiques jogados.
    pub fn save_game(&self) -> SaveGame {
        let secs = self.journal.len() as i32 / TICKS_PER_SECOND as i32;
        SaveGame {
            name: format!("nivel {} - {}:{:02}", self.level_no, secs / 60, secs % 60),
            level: self.level_no,
            difficulty: self.difficulty,
            carry: self.entry.clone(),
            ticks: self.journal.clone(),
        }
    }

    /// Abre o nivel gravado e refaz os tiques (o jogo e deterministico).
    pub fn load_game(&mut self, r: &mut Renderer, s: &SaveGame) -> Res<()> {
        let t = Instant::now();
        self.difficulty = s.difficulty;
        self.load(r, s.level, s.carry.clone())?;
        self.playing = true;
        self.replaying = true;
        let mut result = Ok(());
        for rec in &s.ticks {
            self.camera = rec.look;
            if let Err(e) = self.tick(r, rec.input) {
                result = Err(e);
                break;
            }
            if self.level_no != s.level {
                break;
            }
        }
        self.replaying = false;
        self.close_note();
        self.effects.clear();
        self.messages.clear();
        self.follow(0.0);
        println!("jogo gravado: nivel {}, {} tiques refeitos em {:.0} ms", s.level, s.ticks.len(), t.elapsed().as_secs_f64() * 1000.0);
        result
    }

    pub fn restart(&mut self, r: &mut Renderer) -> Res<()> {
        let carry = self.entry.clone();
        self.load(r, self.level_no, carry)
    }

    /// Liga o modo jogador com os pes sob a camera, ou volta ao voo livre.
    pub fn toggle_player(&mut self) {
        self.playing = !self.playing;
        if self.playing {
            let p = self.camera.pos;
            let feet = p[2] + mortyr_engine::camera::EYE_HEIGHT;
            self.game.player = Player::new([p[0].round() as i32, p[1].round() as i32, feet.round() as i32]);
        }
        self.tick_rest = 0.0;
    }

    pub fn close_note(&mut self) {
        if self.note.take().is_some() {
            self.sprites.pop();
        }
    }

    fn say(&mut self, text: String) {
        if self.verbose {
            println!("mensagem: {text}");
        }
        self.messages.push(text);
    }

    /// Um tique das regras e de tudo que reage a elas.
    fn tick(&mut self, r: &mut Renderer, input: GameInput) -> Res<()> {
        self.center_view(&input);
        self.journal.push(TickRecord { input, look: self.camera });
        self.game.step(input, &self.camera);
        self.effects.tick();
        if !self.replaying {
            self.audio.ambience(&mut self.hal, &self.level, self.game.tick, self.camera.pos);
        }
        self.shake = (self.shake - 2).max(0);
        self.messages.tick();
        self.zoom.tick();
        self.track_aim();
        self.banners.iter_mut().for_each(|b| b.1 = (b.1 - 1).max(0));
        for e in std::mem::take(&mut self.game.events) {
            match e {
                GameEvent::Sound { .. } if self.replaying => {}
                GameEvent::Sound { cue, pos } => self.audio.play(&mut self.hal, &self.level, cue, pos),
                GameEvent::Message(m) => self.say(m),
                GameEvent::Banner(b) => {
                    if self.verbose {
                        println!("aviso: {b:?}");
                    }
                    self.banners[b as usize].1 = BANNER_TIME;
                }
                GameEvent::Note(n) => {
                    let name = format!("note{n:03}.bmp");
                    self.close_note();
                    self.note = self.sprites.load(&mut self.hal, HalDir::GfxMenu, &name)?;
                    if self.note.is_none() {
                        eprintln!("{name} nao existe no pacote");
                    } else if self.verbose {
                        println!("papel: {name}");
                    }
                }
                GameEvent::Effect { effect, pos } => self.effects.spawn(effect, pos),
                GameEvent::Glass { face, code } => {
                    if let Some(span) = self.scene.change_face(&self.level, &self.index.txtab, face, code) {
                        r.erase(span);
                    }
                }
                GameEvent::Shake(n) => self.shake = self.shake.max(n),
                GameEvent::EndLevel(n) => {
                    let carry = self.game.loadout();
                    println!("fim do nivel {}; vai para o {n}", self.level_no);
                    self.load(r, n, Some(carry))?;
                    return Ok(());
                }
                GameEvent::EndGame => {
                    self.say("The end".into());
                    self.ended = true;
                }
                GameEvent::Restart => {
                    println!("recomeca o nivel {}", self.level_no);
                    return self.restart(r);
                }
            }
        }
        Ok(())
    }

    /// Avanca em tiques de 40 ms e poe a camera no olho do jogador. Devolve se
    /// algum tique correu.
    pub fn advance(&mut self, r: &mut Renderer, dt: f32, mut input: GameInput) -> Res<bool> {
        self.tick_rest += dt;
        let ran = self.tick_rest >= TICK;
        while self.tick_rest >= TICK {
            self.tick_rest -= TICK;
            if !self.playing {
                self.game.animate_only();
            } else if self.note.is_none() {
                self.tick(r, input)?;
                (input.select, input.wheel) = (None, 0);
                (input.use_item, input.item_step, input.toggle) = (false, 0, None);
            }
        }
        if self.playing {
            self.follow(self.tick_rest / TICK);
        }
        self.audio.listen(&self.camera);
        Ok(ran)
    }

    fn follow(&mut self, t: f32) {
        self.camera.pos = self.game.player.eye(t);
    }

    /// Opcoes do menu que mudam o desenho e a visao.
    pub fn apply(&mut self, cfg: &Config) {
        self.crosshair = cfg.crosshair;
        self.moving_aim = cfg.moving_aim;
        self.zoom.set_mode(cfg.zoom_mode());
        self.hud.place = cfg.hud;
        self.effects.no_blood = cfg.parent_lock;
        (self.show_fog, self.show_weather, self.lookspring) = (cfg.fog, cfg.weather, cfg.lookspring);
    }

    /// Lookspring (0x453926): andando, a inclinacao perde um quarto por tique
    /// ate o jogador olhar para cima ou para baixo.
    fn center_view(&mut self, input: &GameInput) {
        if !self.lookspring || self.replaying {
            return;
        }
        if self.camera.pitch != self.last_pitch {
            self.centering = false;
        } else if input.walk.forward || input.walk.back {
            self.centering = true;
        }
        if self.centering {
            self.camera.pitch *= 0.75;
        }
        self.last_pitch = self.camera.pitch;
    }

    /// A tecla do zoom foi apertada.
    pub fn press_zoom(&mut self) {
        self.zoom.press();
    }

    /// Aproximacao atual, 1..16: o mouse fica mais lento na mesma proporcao.
    pub fn zoom(&self) -> f32 {
        if self.playing { self.zoom.factor() } else { 1.0 }
    }

    fn clear_aim(&mut self) {
        self.aim.clear();
        self.aim_mean = [[0.0; 2]; 2];
    }

    /// Guarda onde o proximo tiro bateria na tela, uma vez por tique e com o olho
    /// deste tique: com o olho entre dois tiques, a mira tremia 25 vezes por segundo.
    fn track_aim(&mut self) {
        let opt = RenderOptions { zoom: self.zoom(), ..Default::default() };
        let look = Camera { pos: self.game.player.eye(1.0), ..self.camera };
        let (p, _) = self.game.aim(&look);
        // Tela de 2x2: a resposta sai em meias alturas.
        if let Some(at) = project(&look, (2, 2), &opt, p) {
            if self.aim.len() == AIM_FRAMES {
                self.aim.pop_front();
            }
            self.aim.push_back(at);
        }
        let n = self.aim.len().max(1) as f32;
        let mean = [0, 1].map(|k| self.aim.iter().map(|a| a[k]).sum::<f32>() / n);
        self.aim_mean = [self.aim_mean[1], mean];
    }

    /// Vira a camera para o inimigo vivo mais proximo (roteiros).
    fn aim(&mut self) {
        let eye = self.camera.pos;
        let to = |o: &mortyr_engine::game::Object| -> [f32; 3] {
            let c = o.body.map_or(o.pos, |b| b.center);
            std::array::from_fn(|k| c[k] as f32 - eye[k])
        };
        let alive = self.game.objects.iter().filter(|o| o.ai.is_some() && o.energy > 0 && o.body.is_some());
        let near = alive.map(to).min_by(|a, b| {
            let len = |d: &[f32; 3]| d.iter().map(|c| c * c).sum::<f32>();
            len(a).total_cmp(&len(b))
        });
        if let Some(d) = near {
            self.camera.yaw = d[0].atan2(d[1]);
            self.camera.pitch = (-d[2]).atan2(d[0].hypot(d[1]));
        }
    }

    pub fn run_script(&mut self, r: &mut Renderer, script: &str) -> Res<()> {
        (self.verbose, self.audio.trace) = (true, true);
        for mut s in parse_script(script)? {
            self.camera.turn(s.turn[0].to_radians(), s.turn[1].to_radians());
            if s.all_weapons {
                let script = self.game.script.clone();
                self.game.arsenal.fill(&script);
            }
            if s.zoom {
                self.press_zoom();
            }
            if let Some(p) = s.place {
                self.game.player.pos = p;
            }
            if let Some(n) = s.banner {
                self.banners[n].1 = BANNER_TIME;
            }
            for _ in 0..s.ticks {
                if s.input != GameInput::default() {
                    self.close_note();
                }
                if s.aim {
                    self.aim();
                }
                self.tick(r, s.input)?;
                (s.input.select, s.input.wheel) = (None, 0);
                (s.input.use_item, s.input.item_step, s.input.toggle) = (false, 0, None);
                self.follow(1.0);
            }
            let (g, p) = (&self.game, &self.game.player);
            println!(
                "roteiro: nivel {} pos {:?} vel {:?} chao {} agua {} energia {} armadura {} arma {} municao {:?} mortos {}",
                self.level_no,
                p.pos,
                p.vel,
                p.on_ground(),
                p.depth,
                g.energy(),
                g.shield(),
                g.arsenal.current(),
                g.arsenal.ammo(&g.script),
                g.kills
            );
        }
        // O print mostra o estado do ultimo tique.
        self.tick_rest = TICK;
        self.track_aim();
        Ok(())
    }

    pub fn visible(&self, use_pvs: bool) -> Option<Vec<bool>> {
        use_pvs.then(|| self.scene.visible_chunks(self.camera.pos)).flatten()
    }

    /// Camera do quadro: queda na morte e tremor das explosoes.
    fn view(&self) -> Camera {
        let mut c = self.camera;
        if self.playing {
            if let Some(p) = self.game.fallen_pitch() {
                c.pitch = p / 1024.0 * std::f32::consts::TAU;
            }
            if self.shake > 0 {
                let s = self.shake as f32 * 0.0004;
                c.turn((self.shake * 7 % 5 - 2) as f32 * s, (self.shake * 3 % 5 - 2) as f32 * s);
            }
        }
        c
    }

    /// Desenha o nivel, os objetos e o painel; devolve as chamadas de desenho.
    pub fn draw(&self, r: &mut Renderer, size: (i32, i32), opt: &RenderOptions, vis: Option<&[bool]>) -> usize {
        let camera = self.view();
        let t = (self.tick_rest / TICK).min(1.0);
        let mut opt = opt.clone();
        opt.fog = self.fog(camera.pos);
        opt.zoom = self.zoom();
        let stage = &self.level.stage;
        if let Some(c) = stage.sky_colors {
            opt.sky.colors = c.map(|c| c.map(|v| v as f32 / 255.0));
        }
        opt.sky.clouds = stage.sky_model.unwrap_or(0) > 2;
        // 2048 tiques por volta (0x40a5c7).
        opt.sky.shift = ((self.game.tick & 0x7ff) as f32 + t) / 2048.0;
        if self.playing {
            let on = |p| self.game.arsenal.power(p) > 0;
            // O ultimo da lista ganha (0x46e9f0).
            opt.sight = match () {
                _ if on(Power::NightVision) => Sight::Night,
                _ if on(Power::Infrared) => Sight::Infrared,
                _ if on(Power::OmniProtection) => Sight::Omni,
                _ => Sight::Normal,
            };
            for (slot, l) in opt.lights.iter_mut().zip(self.game.lights(&camera, &self.lamp_colors)) {
                *slot = l;
            }
        }
        let opt = &opt;
        r.set_dynamic(&self.scene.mover_batches(&self.game.movers, vis, &self.lamp_colors));
        r.clear(size, opt);
        let mut calls = 0;
        let frame = Frame {
            t,
            visible: vis,
            light: opt.lighting.then_some(opt.light_scale),
            lamp_colors: &self.lamp_colors,
            lights: &opt.lights,
            hidden: self.show_hidden,
        };
        let list = if self.show_objects { self.actors.instances(&self.game, &self.level, &frame) } else { Vec::new() };
        // O piso espelhado mostra a cena desenhada de cabeca para baixo, com
        // metade da cor, e soma a propria textura por cima.
        let plane = if opt.reflections { self.scene.mirror_plane(camera.pos, vis) } else { None };
        if plane.is_some() {
            let under = RenderOptions { mirror: plane, ..*opt };
            calls += r.draw_pass(&camera, size, &under, vis, Pass::Opaque);
            self.models.draw(&camera, size, &under, &list);
            calls += r.draw_pass(&camera, size, &under, vis, Pass::Blended) + list.len();
            self.effects.draw_glows(&self.sprites, &camera, size, &under, self.game.tick, vis);
            r.clear_depth();
        }
        if opt.reflections {
            calls += r.draw_pass(&camera, size, opt, vis, Pass::MirrorDepth);
        }
        calls += r.draw_pass(&camera, size, opt, vis, Pass::Opaque);
        self.models.draw(&camera, size, opt, &list);
        calls += list.len();
        if opt.reflections {
            calls += r.draw_pass(&camera, size, opt, vis, Pass::MirrorFloor);
        }
        calls += r.draw_pass(&camera, size, opt, vis, Pass::Blended);
        self.draw_weather(&camera, size, opt, t);
        self.effects.draw_glows(&self.sprites, &camera, size, opt, self.game.tick, vis);
        self.effects.draw(&self.sprites, &camera, size, opt, t);
        if self.playing {
            if let Some(gun) = self.actors.hand(&self.game, &self.level, &camera, &frame) {
                // A arma nunca entra na parede: ganha a profundidade so para ela.
                unsafe { gl::Clear(gl::DEPTH_BUFFER_BIT) };
                self.models.draw(&camera, size, &RenderOptions { hand: true, ..*opt }, &[gun]);
            }
            self.hud.draw(&self.sprites, &self.game, size);
            if self.game.dead == 0 {
                self.draw_crosshair(size);
            }
        }
        self.draw_texts(size);
        calls
    }

    /// Neblina no ponto da camera: a do ar (`zamglenie_powietrze`) ou a do
    /// liquido em que ela esta, mais os volumes de luz do nivel.
    fn fog(&self, eye: [f32; 3]) -> Fog {
        let stage = &self.level.stage;
        let voxel = self.scene.chunk_at(eye).map(|c| c.index as usize);
        let key = match voxel.map_or(0, |v| self.level.vox.liquid(v)) {
            1 => "zamglenie_woda",
            2 => "zamglenie_kwas",
            3 => "zamglenie_lawa",
            _ => "",
        };
        // Desligada, some a do ar; dentro de um liquido ela fica [escolha].
        if !self.show_fog && key.is_empty() {
            return Fog::default();
        }
        let mut f = Fog { linear: stage.linear_fog, liquid: !key.is_empty(), ..Default::default() };
        f.color = match stage.air_fog {
            _ if f.liquid => self.ic.fog_color(key),
            Some(c) => c.map(|c| c as f32 / 255.0),
            None => self.ic.fog_color("zamglenie_powietrze"),
        };
        let mut near = self.level.vox.light_volumes();
        near.sort_by_key(|(c, _)| (0..3).map(|k| (c[k] as i64 - eye[k] as i64).pow(2)).sum::<i64>());
        for (slot, (c, half)) in f.volumes.iter_mut().zip(&near) {
            *slot = FogVolume { center: c.map(|v| v as f32), half: half.map(|v| v as f32) };
        }
        f.volume_count = near.len().min(MAX_VOLUMES);
        f
    }

    fn draw_weather(&self, camera: &Camera, size: (i32, i32), opt: &RenderOptions, t: f32) {
        let Some(kind) = Weather::from_stage(self.level.stage.weather).filter(|_| self.show_weather) else { return };
        let (Some(lam), Some(c)) = (&self.level.lam, self.scene.chunk_at(camera.pos)) else { return };
        let mut d = weather::build(kind, &lam.rain, c.index as usize, camera, self.game.tick, t);
        // Os oculos so deixam passar o canal deles.
        let (tint, _) = opt.sight.tint(false);
        for v in d.sheet.iter_mut().chain(&mut d.lines) {
            for k in 0..3 {
                v.color[k] = (v.color[k] as f32 * tint[k].min(1.0)) as u8;
            }
        }
        self.sprites.draw_world(camera, size, opt, 0, Blend::Additive, &d.lines);
        self.sprites.draw_world(camera, size, opt, self.effects.sheet(), Blend::Additive, &d.sheet);
    }

    fn draw_crosshair(&self, size: (i32, i32)) {
        let target = self.game.aim(&self.camera).1;
        let at = if self.moving_aim {
            let (t, [a, b]) = ((self.tick_rest / TICK).min(1.0), self.aim_mean);
            [0, 1].map(|k| (a[k] + (b[k] - a[k]) * t) * size.1 as f32 / 2.0)
        } else {
            [0.0; 2]
        };
        let weapon = self.game.arsenal.current();
        Crosshair { kind: self.crosshair, target, weapon }.draw(&self.sprites, size, at);
    }

    fn draw_texts(&self, size: (i32, i32)) {
        let (w, h) = (size.0 as f32, size.1 as f32);
        let s = (h / 240.0).floor().max(1.0);
        if self.playing {
            self.messages.draw(&self.sprites, &self.font, size);
        }
        // So um aviso por vez, pela ordem do jogo; 160x100 pixels no centro.
        if let Some((Some(tex), _)) = self.banners.iter().find(|b| b.1 > 0) {
            let k = ui_scale(size);
            let mut v = Vec::new();
            let (x, y) = ((w / 2.0 - 80.0 * k).floor(), (h / 2.0 - 50.0 * k).floor());
            rect(&mut v, x, y, 160.0 * k, 100.0 * k, [0.0, 0.0, 1.0, 1.0], [255; 4]);
            self.sprites.draw_screen(size, *tex, Blend::Alpha, &v);
        }
        if self.playing && self.game.dead > 65 {
            self.font.draw(&self.sprites, size, "press fire to restart", w / 2.0, h * 0.45, s * 1.5, [255, 80, 60, 255]);
        }
        if let Some(n) = self.note {
            let [tw, th] = self.sprites.size(n);
            let k = (w / tw).min(h / th);
            let mut v = Vec::new();
            rect(&mut v, 0.0, 0.0, w, h, [0.0, 0.0, 1.0, 1.0], [0, 0, 0, 160]);
            self.sprites.draw_screen(size, 0, Blend::Alpha, &v);
            v.clear();
            rect(&mut v, (w - tw * k) / 2.0, (h - th * k) / 2.0, tw * k, th * k, [0.0, 0.0, 1.0, 1.0], [255; 4]);
            self.sprites.draw_screen(size, n, Blend::Alpha, &v);
        }
    }
}
