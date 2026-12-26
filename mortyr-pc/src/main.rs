//! mortyr-pc: o Mortyr (1999) rodando sobre o MAIN.HAL do jogador.
//!
//! Abre nos videos de abertura e no menu (docs/08). Le tudo direto do MAIN.HAL
//! (ver `find_hal`); nunca altera os arquivos do jogo. Opcoes em `mortyr.cfg`,
//! jogos gravados em `saves\`, prints (F12) em `prints\`.
//!
//! Jogo: teclas do `mortyr.cfg` (padrao WASD, Espaco pula, C agacha, Shift anda,
//! botao esquerdo atira, direito chuta, 1 a 9 e roda trocam de arma), Esc = menu.
//!
//! Ferramentas de desenvolvimento (`--visualizador`, `--jogador`, `--roteiro`...):
//! F1 espelhamento, F2 iluminacao, F3/F4 luz -/+, PageUp/PageDown nivel,
//! F5 objetos (Shift+F5 inclui os que dependem de gatilho), F6 modo jogador / voo
//! livre, F7 PVS, F8 visualizador de modelos, F9 todas as armas, Home recomeca.

#[macro_use]
mod platform;
mod audio;
mod config;
mod menu;
mod models;
mod search;
mod video;
mod viewer;

use config::{Act, Config, ACTS, MODES};
use menu::{Action, Menu, MenuKey, Screen};
use models::ModelViewer;
use viewer::Viewer;
use platform::PadAct;
use mortyr_engine::game::{Power, SaveGame};
use mortyr_engine::hud::HudPlace;
use mortyr_engine::{Camera, GameInput, GlFlavor, PlayerInput, RenderOptions, Renderer, TextRenderer};
use mortyr_formats::{HalArchive, HalDir, Level, Zinf};
use sdl2::controller::{Axis, Button, GameController};
use sdl2::event::Event;
use sdl2::keyboard::{Keycode, Mod, Scancode};
use sdl2::mouse::MouseButton;
use sdl2::video::{GLProfile, Window};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Instant;

const FIRST_LEVEL: i32 = 1;
const LAST_LEVEL: i32 = 42;
const WALK_SPEED: f32 = 600.0; // unidades/s
const RUN_FACTOR: f32 = 3.0;

type Res<T> = Result<T, Box<dyn std::error::Error>>;

struct Args {
    /// `None` = procura (ver [`find_hal`]).
    hal: Option<PathBuf>,
    level: i32,
    prints: PathBuf,
    /// Renderiza um quadro, salva neste arquivo e sai (para testes).
    shot: Option<PathBuf>,
    /// `None` = o da configuracao.
    size: Option<(u32, u32)>,
    mirror_off: bool,
    no_light: bool,
    yaw_offset: f32,
    look_code: Option<i16>,
    /// Camera explicita: posicao do olho (x, y, z do jogo), angulo (1/1024) e inclinacao (graus).
    cam_pos: Option<[f32; 3]>,
    cam_angle: Option<f32>,
    cam_pitch: Option<f32>,
    debug_magenta: bool,
    no_cull: bool,
    no_pvs: bool,
    benchmark: Option<u32>,
    no_objects: bool,
    all_objects: bool,
    /// Instante da animacao no print de teste (segundos).
    time: f32,
    /// 0 facil .. 3 muito dificil.
    difficulty: usize,
    /// Abre direto no visualizador de modelos (nome opcional do arquivo).
    models: bool,
    model: Option<String>,
    action: Option<String>,
    skin: usize,
    tick: Option<f32>,
    /// Comeca no modo jogador.
    player: bool,
    /// Roteiro de teclas do modo jogador, executado antes do primeiro quadro.
    script: Option<String>,
    /// Abre no visualizador em vez do menu.
    viewer_mode: bool,
    /// Abre no menu mesmo com opcoes de teste (print do menu).
    force_menu: bool,
    /// Grava o jogo neste arquivo depois do roteiro.
    save_to: Option<PathBuf>,
    /// Abre este jogo gravado antes do primeiro quadro.
    load_from: Option<PathBuf>,
    no_video: bool,
    /// Pisos espelhados opacos.
    no_reflections: bool,
    /// Print da carta da dificuldade.
    skill_card: bool,
    /// Tipo da mira nos prints.
    crosshair: Option<u8>,
    /// Print de uma tela do menu (teste de layout).
    menu_screen: Option<Screen>,
    /// Procura no nivel os quadros desta pasta (ver `search`).
    find: Option<PathBuf>,
}

fn parse_args() -> Res<Args> {
    let mut a = Args {
        hal: None,
        level: FIRST_LEVEL,
        prints: default_prints(),
        shot: None,
        size: None,
        mirror_off: false,
        no_light: false,
        yaw_offset: 0.0,
        look_code: None,
        cam_pos: None,
        cam_angle: None,
        cam_pitch: None,
        debug_magenta: false,
        no_cull: false,
        no_pvs: false,
        benchmark: None,
        no_objects: false,
        all_objects: false,
        time: 0.0,
        difficulty: 1,
        models: false,
        model: None,
        action: None,
        skin: 0,
        tick: None,
        player: false,
        script: None,
        viewer_mode: false,
        force_menu: false,
        save_to: None,
        load_from: None,
        no_video: false,
        no_reflections: false,
        skill_card: false,
        crosshair: None,
        menu_screen: None,
        find: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut val = |n: &str| it.next().ok_or_else(|| format!("{n} precisa de valor"));
        match arg.as_str() {
            "--hal" => a.hal = Some(val("--hal")?.into()),
            "--nivel" => a.level = val("--nivel")?.parse()?,
            "--prints" => a.prints = val("--prints")?.into(),
            "--print-e-sair" => a.shot = Some(val("--print-e-sair")?.into()),
            "--sem-espelhar" => a.mirror_off = true,
            "--sem-luz" => a.no_light = true,
            "--pos" => {
                let v = val("--pos")?;
                let p: Vec<f32> = v.split(',').map(|x| x.trim().parse()).collect::<Result<_, _>>()?;
                if p.len() != 3 {
                    return Err("use --pos x,y,z".into());
                }
                a.cam_pos = Some([p[0], p[1], p[2]]);
            }
            "--fundo-magenta" => a.debug_magenta = true,
            "--sem-culling" => a.no_cull = true,
            "--sem-pvs" => a.no_pvs = true,
            "--benchmark" => a.benchmark = Some(val("--benchmark")?.parse()?),
            "--jogador" => a.player = true,
            "--visualizador" => a.viewer_mode = true,
            "--menu" => a.force_menu = true,
            "--menu-tela" => {
                a.force_menu = true;
                a.menu_screen = Some(match val("--menu-tela")?.as_str() {
                    "controles" => Screen::Keys,
                    "modos" => Screen::Modes,
                    "mira" => Screen::Aim,
                    "opcoes" => Screen::Options,
                    "adulto" => Screen::Adult,
                    "avancado" => Screen::Advanced,
                    o => return Err(format!("--menu-tela {o}?").into()),
                });
            }
            "--procurar-quadros" => (a.find, a.viewer_mode) = (Some(val("--procurar-quadros")?.into()), true),
            "--sem-videos" => a.no_video = true,
            "--sem-reflexos" => a.no_reflections = true,
            "--carta-dificuldade" => (a.skill_card, a.player) = (true, true),
            "--mira" => a.crosshair = Some(val("--mira")?.parse::<u8>()?.min(3)),
            "--gravar" => a.save_to = Some(val("--gravar")?.into()),
            "--carregar" => a.load_from = Some(val("--carregar")?.into()),
            "--roteiro" => {
                a.player = true;
                a.script = Some(val("--roteiro")?);
            }
            "--sem-objetos" => a.no_objects = true,
            "--todos-objetos" => a.all_objects = true,
            "--tempo" => a.time = val("--tempo")?.parse()?,
            "--dificuldade" => a.difficulty = val("--dificuldade")?.parse()?,
            "--modelos" => a.models = true,
            "--modelo" => {
                a.models = true;
                a.model = Some(val("--modelo")?);
            }
            "--acao" => a.action = Some(val("--acao")?),
            "--skin" => a.skin = val("--skin")?.parse()?,
            "--meio-quadro" => a.tick = Some(val("--meio-quadro")?.parse()?),
            "--ang" => a.cam_angle = Some(val("--ang")?.parse()?),
            "--incl" => a.cam_pitch = Some(val("--incl")?.parse()?),
            "--olhar-codigo" => a.look_code = Some(val("--olhar-codigo")?.parse()?),
            "--girar" => a.yaw_offset = val("--girar")?.parse::<f32>()?.to_radians(),
            "--tamanho" => {
                let v = val("--tamanho")?;
                let (w, h) = v.split_once('x').ok_or("use --tamanho LxA")?;
                a.size = Some((w.parse()?, h.parse()?));
            }
            "-h" | "--help" => {
                println!(
                    "mortyr-pc [--hal MAIN.HAL] [--nivel N] [--tamanho 1280x720] [--sem-espelhar] [--sem-luz]\n\
                     \x20         [--prints PASTA] [--print-e-sair ARQ.png] [--girar GRAUS] [--olhar-codigo C]\n\
                     \x20         [--pos x,y,z] [--ang A(0..1023)] [--incl GRAUS] [--fundo-magenta] [--sem-culling]\n\
                     \x20         [--sem-pvs] [--benchmark QUADROS] [--sem-objetos] [--todos-objetos] [--jogador] [--roteiro TECLAS:TIQUES,...] [--tempo S] [--dificuldade 0..3]\n\
                     \x20         [--modelos] [--modelo NOME] [--acao N|TEXTO] [--skin N] [--meio-quadro N] [--visualizador] [--menu] [--gravar ARQ.sav] [--carregar ARQ.sav] [--sem-videos] [--sem-reflexos] [--carta-dificuldade] [--mira 0..3] [--menu-tela controles|modos|mira|opcoes|adulto|avancado]"
                );
                std::process::exit(0);
            }
            o => return Err(format!("opcao desconhecida: {o}").into()),
        }
    }
    Ok(a)
}

/// Desenha o jogo na area da imagem (4:3 com faixas sem widescreen).
fn draw_world(viewer: &Viewer, r: &mut Renderer, cfg: &Config, size: (i32, i32), opt: &RenderOptions, vis: Option<&[bool]>) -> usize {
    let (x, y, w, h) = cfg.view(size.0, size.1);
    if x != 0 || y != 0 {
        r.clear(size, &RenderOptions { clear_color: [0.0; 3], ..opt.clone() });
    }
    let calls = viewer.draw(r, (w, h), &RenderOptions { origin: (x, y), ..opt.clone() }, vis);
    unsafe { gl::Viewport(0, 0, size.0, size.1) };
    calls
}

/// Nome da tecla com letras que a fonte do jogo tem.
fn key_label(sc: Scancode) -> String {
    match sc {
        Scancode::LeftBracket => "left bracket".into(),
        Scancode::RightBracket => "right bracket".into(),
        _ => sc.name().to_lowercase(),
    }
}

/// Linhas das telas de controles e de modos.
fn fill_lists(menu: &mut Menu, cfg: &Config, binding: Option<usize>) {
    let yes_no = |b: bool| if b { "yes" } else { "no" };
    match menu.state.screen {
        Some(Screen::Keys) => {
            menu.lines = vec![format!("{} {}", menu.text("invert mouse:"), yes_no(cfg.invert_mouse))];
            if platform::VITA {
                menu.lines.extend(platform::VITA_KEYS.map(String::from));
                menu.state.list_len = menu.lines.len();
                return;
            }
            for (i, a) in ACTS.iter().enumerate() {
                let key = if binding == Some(i) { "?".to_string() } else { key_label(cfg.keys[i]) };
                menu.lines.push(format!("{}: {key}", a.name()));
            }
        }
        Some(Screen::Modes) if platform::VITA => menu.lines = vec![format!("widescreen: {}", yes_no(cfg.widescreen))],
        Some(Screen::Modes) => {
            menu.lines = MODES
                .iter()
                .map(|&(w, h)| format!("{}{w} x {h}", if (w, h) == cfg.size && !cfg.fullscreen { "* " } else { "" }))
                .collect();
            menu.lines.push(format!("full screen: {}", yes_no(cfg.fullscreen)));
            menu.lines.push(format!("widescreen: {}", yes_no(cfg.widescreen)));
        }
        Some(Screen::Aim) => {
            let how = |original: bool, new: &'static str| if original { "original" } else { new };
            menu.lines = vec![
                format!("crosshair type: {}", cfg.crosshair),
                format!("crosshair: {}", how(cfg.moving_aim, "fixed")),
                format!("zoom: {}", how(cfg.slow_zoom, "fast")),
                if cfg.slow_zoom { "max zoom: 16 (original)".into() } else { format!("max zoom: {}", cfg.zoom_text()) },
            ];
            menu.footer.clear();
        }
        Some(Screen::Options) => {
            menu.footer = match menu.state.sel {
                2 => format!("volume: {} (< >)", cfg.volume),
                3 => format!("mouse: {} (< >)", cfg.sensitivity),
                5 => format!("crosshair: {} (enter: more)", cfg.crosshair),
                4 => format!("hud position: {}", ["off", "bottom", "top"][cfg.hud as usize]),
                _ => String::new(),
            };
        }
        Some(Screen::Adult) => menu.state.flags = vec![Some(!cfg.parent_lock), None],
        Some(Screen::Advanced) => menu.state.flags = cfg.clone().advanced().map(|f| f.map(|b| *b)).to_vec(),
        _ => {}
    }
    menu.state.list_len = menu.lines.len();
    if !matches!(menu.state.screen, Some(Screen::Keys | Screen::Modes | Screen::Aim)) {
        menu.state.list_len = 0;
    }
}

/// Com um `teste.txt` na pasta do jogo (`ux0:data/mortyr` no Vita), so le niveis e roda as regras,
/// sem tela, e imprime os tempos (log.txt no Vita).
fn self_test(hal: &Path) -> Res<()> {
    use mortyr_engine::game::{Game, Rules};
    let mut hal = HalArchive::open(hal).map_err(|e| e.to_string())?;
    let index = mortyr_formats::LevelIndex::load(&mut hal)?;
    let e = hal.find_in(HalDir::Data, "IC.STD").cloned().ok_or("IC.STD?")?;
    let ic = mortyr_formats::IcFile::parse(&hal.read(&e)?);
    for n in [41, 1, 30, 39] {
        let t = Instant::now();
        let level = Level::load(&mut hal, &index, n)?;
        let read = t.elapsed();
        let scene = mortyr_engine::LevelScene::build(&mut hal, &level, &index.txtab)?;
        let built = t.elapsed();
        let script = std::rc::Rc::new(mortyr_formats::level::load_script(&mut hal, &level.stage)?);
        let world = mortyr_engine::CollisionWorld::build(&level, &index.txtab, &index.txmat, 8);
        let mut g = Game::new(&level, script, world, Rules::new(&ic, 1), None);
        let look = level.poz.player_start().map(|s| Camera::from_player_start(s.pos, s.angle)).ok_or("sem inicio")?;
        let ready = t.elapsed();
        let mut input = GameInput::default();
        input.walk.forward = true;
        let (t, mut worst) = (Instant::now(), 0);
        for _ in 0..300 {
            let one = Instant::now();
            g.step(input, &look);
            worst = worst.max(one.elapsed().as_micros());
        }
        println!(
            "nivel {n}: leitura {read:?}, cena {:?}, regras {:?}, 300 tiques em {:?}, pior {worst} us, {} texturas, jogador em {:?}, energia {}, memoria {} MB",
            built - read,
            ready - built,
            t.elapsed(),
            scene.textures.len(),
            g.player.pos,
            g.energy(),
            platform::heap_mb()
        );
    }
    println!("teste completo");
    Ok(())
}

/// Pasta dos jogos gravados: `MORTYR_SAVES` ou `saves` ao lado do executavel.
fn saves_dir() -> PathBuf {
    if let Ok(d) = std::env::var("MORTYR_SAVES") {
        return d.into();
    }
    platform::home().join("saves")
}

fn slot_path(n: usize) -> PathBuf {
    saves_dir().join(format!("jogo{n:02}.sav"))
}

fn refresh_slots(menu: &mut Menu) {
    for n in 0..menu::SLOTS {
        let save = std::fs::read(slot_path(n)).ok().and_then(|b| SaveGame::from_bytes(&b).ok());
        menu.state.used[n] = save.is_some();
        menu.slot_names[n] = save.map(|s| s.name).unwrap_or_default();
    }
}

/// Prints: `prints` ao lado do executavel.
fn default_prints() -> PathBuf {
    platform::home().join("prints")
}

/// MAIN.HAL: `--hal`, `MORTYR_MAIN_HAL`, `hal =` do mortyr.cfg, ao lado do
/// executavel ou em `Data\`.
fn find_hal(cli: Option<&Path>, cfg: &Config) -> Res<PathBuf> {
    let dir = platform::home();
    let mut tried: Vec<PathBuf> = Vec::new();
    if let Some(p) = cli {
        return Ok(p.into());
    }
    if let Some(p) = std::env::var_os("MORTYR_MAIN_HAL") {
        return Ok(p.into());
    }
    tried.extend(cfg.hal.clone());
    tried.push(dir.join("MAIN.HAL"));
    tried.push(dir.join("Data").join("MAIN.HAL"));
    if let Some(p) = tried.iter().find(|p| p.is_file()) {
        return Ok(p.clone());
    }
    let list: Vec<String> = tried.iter().map(|p| format!("  {}", p.display())).collect();
    Err(format!(
        "MAIN.HAL nao encontrado. Copie o MAIN.HAL do CD (pasta Data) para a pasta do jogo,\n\
         ou ponha o caminho em {} (linha `hal = ...`). Procurei em:\n{}",
        Config::path().display(),
        list.join("\n")
    )
    .into())
}

/// Recusa qualquer caminho dentro de uma pasta chamada CD-original.
fn guard_output(path: &Path) -> Res<()> {
    let bad = path.components().any(|c| c.as_os_str().to_string_lossy().eq_ignore_ascii_case("CD-original"));
    if bad {
        return Err(format!("recusado: nao escrevo dentro de CD-original ({})", path.display()).into());
    }
    Ok(())
}

fn create_gl(window: &Window, video: &sdl2::VideoSubsystem) -> Res<(sdl2::video::GLContext, GlFlavor)> {
    match window.gl_create_context() {
        Ok(ctx) => Ok((ctx, GlFlavor::Es2)),
        Err(e) => {
            eprintln!("contexto OpenGL ES 2.0 indisponivel ({e}); tentando OpenGL 2.1 de desktop");
            let attr = video.gl_attr();
            attr.set_context_profile(GLProfile::Compatibility);
            attr.set_context_version(2, 1);
            Ok((window.gl_create_context()?, GlFlavor::Desktop))
        }
    }
}

/// Camera olhando para a primeira face com o codigo dado (para testes): fica
/// 300 unidades a frente da face (lado da normal (v1-v0)x(v2-v0)).
fn look_at_code(level: &Level, code: i16) -> Option<Camera> {
    let owners = level.world_faces();
    let (i, f) = level
        .map
        .faces
        .iter()
        .enumerate()
        .filter(|(i, f)| f.texture == code && owners[*i].0 != usize::MAX)
        .max_by_key(|(_, f)| {
            let p = f.polygon();
            let pts: Vec<[f64; 3]> = p.iter().map(|v| [v[0] as f64, v[1] as f64, v[2] as f64]).collect();
            let n = mortyr_formats::geom::newell_normal(&pts);
            (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]) as i64
        })?;
    let c = owners[i].1;
    let p = f.polygon();
    let pts: Vec<[f64; 3]> =
        p.iter().map(|v| [(v[0] as i32 + c[0]) as f64, (v[1] as i32 + c[1]) as f64, (v[2] as i32 + c[2]) as f64]).collect();
    let mut t = [0.0f64; 3];
    for v in &pts {
        for k in 0..3 {
            t[k] += v[k] / pts.len() as f64;
        }
    }
    // Normal pela regra do jogo: (v1-v0)x(v2-v0), no sentido da frente.
    let mut n = mortyr_formats::geom::newell_normal(&pts);
    let e1 = [pts[1][0] - pts[0][0], pts[1][1] - pts[0][1], pts[1][2] - pts[0][2]];
    let e2 = [pts[2][0] - pts[0][0], pts[2][1] - pts[0][1], pts[2][2] - pts[0][2]];
    let front = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
    if n[0] * front[0] + n[1] * front[1] + n[2] * front[2] < 0.0 {
        n = [-n[0], -n[1], -n[2]];
    }
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9);
    let pos = [(t[0] + n[0] / len * 300.0) as f32, (t[1] + n[1] / len * 300.0) as f32, (t[2] + n[2] / len * 300.0) as f32];
    let target = [t[0] as f32, t[1] as f32, t[2] as f32];
    let d = [target[0] - pos[0], target[1] - pos[1], target[2] - pos[2]];
    let horiz = (d[0] * d[0] + d[1] * d[1]).sqrt();
    Some(Camera { pos, yaw: d[0].atan2(d[1]), pitch: (-d[2]).atan2(horiz) })
}

fn save_png(path: &Path, w: u32, h: u32, rgb: &[u8]) -> Res<()> {
    guard_output(path)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let f = std::io::BufWriter::new(File::create(path)?);
    let mut enc = png::Encoder::new(f, w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()?.write_image_data(rgb)?;
    Ok(())
}

fn main() {
    platform::start();
    if let Err(e) = run() {
        eprintln!("erro: {e}");
        // Sem console (atalho, duplo clique) o jogador ainda ve o motivo.
        if platform::can_show_box() {
            let _ = sdl2::messagebox::show_simple_message_box(
                sdl2::messagebox::MessageBoxFlag::ERROR,
                "Mortyr",
                &e.to_string(),
                None,
            );
        }
        std::process::exit(1);
    }
}

fn run() -> Res<()> {
    let args = parse_args()?;
    let mut cfg = Config::load();
    let hal_path = find_hal(args.hal.as_deref(), &cfg)?;
    if platform::home().join("teste.txt").is_file() {
        return self_test(&hal_path);
    }
    platform::check()?;
    guard_output(&args.prints)?;
    if let Some(s) = &args.shot {
        guard_output(s)?;
    }

    let sdl = sdl2::init()?;
    let video = sdl.video()?;
    {
        let attr = video.gl_attr();
        attr.set_context_profile(GLProfile::GLES);
        attr.set_context_version(2, 0);
        attr.set_depth_size(24);
        attr.set_double_buffer(true);
    }
    let size = if platform::VITA { platform::VITA_SIZE } else { args.size.unwrap_or(cfg.size) };
    platform::gl_is_up();
    let mut window = video.window("Mortyr", size.0, size.1).opengl().resizable().position_centered().build()?;
    if cfg.fullscreen && args.size.is_none() && args.shot.is_none() {
        let _ = window.set_fullscreen(sdl2::video::FullscreenType::Desktop);
    }
    let (_ctx, flavor) = create_gl(&window, &video)?;
    gl::load_with(|s| video.gl_get_proc_address(s) as *const _);
    let _ = video.gl_set_swap_interval(1);
    let mut renderer = Renderer::new(flavor)?;
    println!("OpenGL: {flavor:?}");

    let mut hal = HalArchive::open(&hal_path).map_err(|e| format!("{}: {e}", hal_path.display()))?;
    let zinf_entry = hal.find_in(HalDir::Obkts, "ZINF.STD").cloned().ok_or("ZINF.STD nao existe no pacote")?;
    let zinf = Zinf::parse(&hal.read(&zinf_entry)?);
    let text = TextRenderer::new(flavor)?;
    let mut viewer = Viewer::new(hal, &sdl, flavor, &mut renderer, args.level, args.difficulty)?;
    viewer.show_objects = !args.no_objects;
    viewer.show_hidden = args.all_objects;
    viewer.camera.turn(args.yaw_offset, 0.0);
    if let Some(p) = args.cam_pos {
        viewer.camera.pos = p;
    }
    if let Some(a) = args.cam_angle {
        viewer.camera.yaw = a / 1024.0 * std::f32::consts::TAU;
    }
    if let Some(p) = args.cam_pitch {
        viewer.camera.pitch = p.to_radians();
    }
    if let Some(code) = args.look_code {
        match look_at_code(&viewer.level, code) {
            Some(c) => viewer.camera = c,
            None => eprintln!("nenhuma face com codigo {code} no nivel {}", args.level),
        }
    }

    let mut menu = Menu::new(flavor, &mut viewer.hal)?;
    refresh_slots(&mut menu);
    let testing = args.load_from.is_some() || args.viewer_mode || args.player || args.script.is_some() || args.benchmark.is_some() || args.models || args.shot.is_some();
    if testing && !args.force_menu {
        menu.state.screen = None;
    }
    if args.player {
        viewer.toggle_player();
    }
    if let Some(n) = args.crosshair {
        cfg.crosshair = n;
    }
    viewer.apply(&cfg);
    if let Some(s) = &args.script {
        viewer.run_script(&mut renderer, s)?;
    }
    if let Some(p) = &args.save_to {
        guard_output(p)?;
        std::fs::write(p, viewer.save_game().to_bytes())?;
        let g = &viewer.game;
        println!("gravado em {}: tique {} energia {} pos {:?}", p.display(), g.tick, g.energy(), g.player.eye(0.0));
    }
    if let Some(p) = &args.load_from {
        let save = SaveGame::from_bytes(&std::fs::read(p)?)?;
        viewer.load_game(&mut renderer, &save)?;
        menu.state.screen = None;
        let g = &viewer.game;
        println!("carregado de {}: tique {} energia {} pos {:?}", p.display(), g.tick, g.energy(), g.player.eye(0.0));
    }

    let mut opt = RenderOptions { game_handedness: !args.mirror_off, lighting: !args.no_light, ..Default::default() };
    if args.debug_magenta {
        opt.clear_color = [1.0, 0.0, 1.0];
    }
    opt.backface_culling = !args.no_cull;
    if args.no_reflections {
        cfg.reflections = false;
    }
    opt.reflections = cfg.reflections;
    let mut model_mode = args.models;
    let mut model_viewer = ModelViewer::new(flavor, &viewer.hal)?;
    if let Some(m) = &args.model {
        if !model_viewer.select_file(m) {
            return Err(format!("modelo {m} nao existe").into());
        }
    }
    if model_mode {
        model_viewer.load(&mut viewer.hal, &zinf);
        if let Some(a) = &args.action {
            if !model_viewer.select_clip(a) {
                return Err(format!("acao {a} nao encontrada").into());
            }
        }
        model_viewer.set_skin(args.skin);
        if let Some(t) = args.tick {
            model_viewer.set_tick(t);
        }
        if let Some(a) = args.cam_angle {
            model_viewer.set_yaw(a);
        }
    }
    let draw_models = |v: &ModelViewer, r: &Renderer, size: (i32, i32), opt: &RenderOptions| {
        r.clear(size, &RenderOptions { clear_color: [0.16, 0.18, 0.22], ..*opt });
        v.draw(size, opt);
        let scale = (size.1 as f32 / 360.0).floor().max(1.0);
        text.draw(size, 6.0 * scale, 6.0 * scale, scale, [1.0, 0.95, 0.7], &v.hud());
    };
    let t0 = Instant::now();
    let mut use_pvs = !args.no_pvs;

    if let Some(dir) = &args.find {
        let _ = video.gl_set_swap_interval(0);
        return search::run(&mut viewer, &mut renderer, &opt, dir);
    }

    if let Some(frames) = args.benchmark {
        // Mede o custo de desenho com e sem PVS, sem vsync, na posicao atual.
        let _ = video.gl_set_swap_interval(0);
        let (w, h) = window.drawable_size();
        for pvs_on in [false, true] {
            let vis = viewer.visible(pvs_on);
            let mut calls = 0;
            for _ in 0..10 {
                calls = viewer.draw(&mut renderer, (w as i32, h as i32), &opt, vis.as_deref());
                window.gl_swap_window();
            }
            let t = Instant::now();
            for _ in 0..frames {
                viewer.draw(&mut renderer, (w as i32, h as i32), &opt, vis.as_deref());
                window.gl_swap_window();
            }
            unsafe { gl::Finish() };
            let ms = t.elapsed().as_secs_f64() * 1000.0 / frames as f64;
            let nvis = vis.as_ref().map(|v| v.iter().filter(|&&x| x).count());
            println!(
                "benchmark nivel {} PVS {}: {:.3} ms/quadro ({:.0} fps), {} chamadas, {} triangulos, voxels visiveis {:?} de {}",
                viewer.level_no,
                if pvs_on { "ligado " } else { "desligado" },
                ms,
                1000.0 / ms,
                calls,
                viewer.scene.triangles_visible(vis.as_deref()),
                nvis,
                viewer.scene.chunks.len()
            );
        }
        benchmark_worst(&mut viewer, &mut renderer, &window, &opt, frames)?;
        return Ok(());
    }

    if let Some(shot) = &args.shot {
        let (w, h) = window.drawable_size();
        opt.time = args.time;
        viewer.advance(&mut renderer, if args.player { 0.0 } else { args.time }, GameInput::default())?;
        if model_mode {
            model_viewer.advance(0.0);
            draw_models(&model_viewer, &renderer, (w as i32, h as i32), &opt);
        } else {
            let vis = viewer.visible(use_pvs);
            viewer.draw(&mut renderer, (w as i32, h as i32), &opt, vis.as_deref());
            if let Some(s) = args.menu_screen {
                menu.state.open(s);
                fill_lists(&mut menu, &cfg, None);
            }
            if args.skill_card {
                menu.state.open(Screen::Skill);
            }
            menu.draw((w as i32, h as i32), false);
        }
        let rgb = renderer.read_pixels(w as i32, h as i32);
        window.gl_swap_window();
        save_png(shot, w, h, &rgb)?;
        let c = &viewer.camera;
        println!(
            "print salvo em {} (pos {:.0},{:.0},{:.0} ang {} incl {:.0})",
            shot.display(),
            c.pos[0],
            c.pos[1],
            c.pos[2],
            c.game_angle(),
            c.pitch.to_degrees()
        );
        return Ok(());
    }

    let mut events = sdl.event_pump()?;
    let video_dir = hal_path.parent().map(PathBuf::from).unwrap_or_default();
    let ic_text = viewer.hal.find_in(HalDir::Data, "IC.STD").cloned().map(|e| viewer.hal.read(&e)).transpose()?.unwrap_or_default();
    let logos = video::front_logos(&ic_text);
    let play_video = |name: &str, events: &mut sdl2::EventPump, viewer: &mut Viewer, window: &Window, renderer: &Renderer| -> Res<bool> {
        match video::find(&video_dir, name) {
            Some(p) => video::play(&p, flavor, window, events, renderer, &mut viewer.audio).or_else(|e| {
                eprintln!("video {name}: {e}");
                Ok(true)
            }),
            None => {
                println!("video {name} nao esta em {}; pulado", video_dir.display());
                Ok(true)
            }
        }
    };
    // Antes dos videos, para o controle tambem poder pula-los.
    let controllers = sdl.game_controller().inspect_err(|e| eprintln!("sem controle: {e}")).ok();
    let mut pads: Vec<GameController> = Vec::new();
    if let Some(c) = &controllers {
        pads.extend((0..c.num_joysticks().unwrap_or(0)).filter(|i| c.is_game_controller(*i)).filter_map(|i| c.open(i).ok()));
    }
    if menu.state.screen.is_some() && !args.no_video && args.shot.is_none() {
        for name in logos.iter().filter(|n| !n.to_lowercase().starts_with("outro")) {
            if !play_video(name, &mut events, &mut viewer, &window, &renderer)? {
                return Ok(());
            }
        }
    }
    let mut last = Instant::now();
    let mut fps_acc = (0u32, Instant::now(), 0.0f32);
    let (mut wheel, mut select) = (0, None);
    let (mut use_item, mut item_step, mut toggle) = (false, 0, None);
    let mut binding: Option<usize> = None;
    viewer.audio.set_volume(cfg.volume as f32 / 10.0);
    'main: loop {
        let mut screenshot = false;
        viewer.apply(&cfg);
        opt.reflections = cfg.reflections;
        if menu.state.screen == Some(Screen::Skill) && !menu.state.in_game && !viewer.playing {
            // A dificuldade se escolhe numa carta sobre o primeiro nivel, ainda parado.
            let first = viewer.ic.first_level();
            if viewer.level_no != first || viewer.game.tick != 0 {
                viewer.load(&mut renderer, first, None)?;
            }
            viewer.playing = true;
        }
        let in_menu = menu.state.screen.is_some();
        sdl.mouse().set_relative_mouse_mode(!in_menu);
        if in_menu {
            let size = window.drawable_size();
            let size = (size.0 as i32, size.1 as i32);
            let mut action = Action::None;
            fill_lists(&mut menu, &cfg, binding);
            for ev in events.poll_iter() {
                if let (Some(i), Event::KeyDown { scancode: Some(sc), .. }) = (binding, &ev) {
                    if *sc != Scancode::Escape {
                        cfg.bind(i, *sc);
                        cfg.save();
                    }
                    binding = None;
                    continue;
                }
                if menu.state.typing {
                    // Letras vao para a senha; so Enter e Esc continuam valendo para o menu.
                    if let Event::KeyDown { keycode: Some(k), .. } = &ev {
                        let k = *k;
                        if k == Keycode::Backspace {
                            menu.state.type_char('\u{8}');
                        } else if let Some(c) = char::from_u32(k.into_i32() as u32).filter(char::is_ascii_alphanumeric) {
                            menu.state.type_char(c);
                        }
                        if !matches!(k, Keycode::Return | Keycode::KpEnter | Keycode::Escape) {
                            continue;
                        }
                    }
                }
                let key = match ev {
                    Event::Quit { .. } => break 'main,
                    Event::ControllerDeviceAdded { which, .. } => {
                        pads.extend(controllers.as_ref().and_then(|c| c.open(which).ok()));
                        None
                    }
                    Event::ControllerButtonDown { button, .. } => match button {
                        Button::DPadUp => Some(MenuKey::Up),
                        Button::DPadDown => Some(MenuKey::Down),
                        Button::DPadLeft => Some(MenuKey::Left),
                        Button::DPadRight => Some(MenuKey::Right),
                        Button::A => Some(if menu.state.screen == Some(Screen::Quit) { MenuKey::Yes } else { MenuKey::Enter }),
                        Button::B | Button::Start | Button::Back => Some(MenuKey::Back),
                        _ => None,
                    },
                    Event::KeyDown { keycode: Some(k), .. } => match k {
                        Keycode::Up | Keycode::W => Some(MenuKey::Up),
                        Keycode::Down | Keycode::S => Some(MenuKey::Down),
                        Keycode::Left | Keycode::A => Some(MenuKey::Left),
                        Keycode::Right | Keycode::D => Some(MenuKey::Right),
                        Keycode::Return | Keycode::KpEnter | Keycode::Space => Some(MenuKey::Enter),
                        Keycode::Escape | Keycode::Backspace => Some(MenuKey::Back),
                        Keycode::Y | Keycode::T => Some(MenuKey::Yes),
                        Keycode::N => Some(MenuKey::No),
                        _ => None,
                    },
                    Event::MouseMotion { x, y, .. } => {
                        let (mx, my) = menu.to_menu(size, x, y);
                        menu.state.item_at(mx, my).map(MenuKey::Point)
                    }
                    Event::MouseButtonDown { mouse_btn: MouseButton::Left, x, y, .. } => {
                        let (mx, my) = menu.to_menu(size, x, y);
                        match (menu.state.screen, menu.state.item_at(mx, my)) {
                            (Some(Screen::Quit), _) => Some(MenuKey::Yes),
                            (_, Some(i)) => {
                                menu.state.key(MenuKey::Point(i));
                                Some(MenuKey::Enter)
                            }
                            _ => None,
                        }
                    }
                    Event::MouseButtonDown { mouse_btn: MouseButton::Right, .. } => Some(MenuKey::Back),
                    _ => None,
                };
                if let Some(k) = key {
                    action = menu.state.key(k);
                    if action != Action::None {
                        break;
                    }
                }
            }
            match action {
                Action::Quit => break 'main,
                Action::NewGame(d) => {
                    viewer.difficulty = d;
                    let first = viewer.ic.first_level();
                    viewer.load(&mut renderer, first, None)?;
                    viewer.playing = true;
                    menu.state.in_game = true;
                }
                Action::Resume => {}
                Action::Load(n) => {
                    let read = std::fs::read(slot_path(n)).map_err(|e| e.to_string());
                    match read.and_then(|b| SaveGame::from_bytes(&b)) {
                        Ok(save) => {
                            viewer.load_game(&mut renderer, &save)?;
                            menu.state.in_game = true;
                        }
                        Err(e) => {
                            eprintln!("carregar {}: {e}", slot_path(n).display());
                            menu.state.open(Screen::Load);
                            menu.footer = e;
                        }
                    }
                }
                Action::Save(n) => {
                    let path = slot_path(n);
                    let r = std::fs::create_dir_all(saves_dir()).and_then(|_| std::fs::write(&path, viewer.save_game().to_bytes()));
                    match r {
                        Ok(()) => println!("jogo gravado em {}", path.display()),
                        Err(e) => {
                            eprintln!("gravar {}: {e}", path.display());
                            menu.state.open(Screen::Save);
                            menu.footer = e.to_string();
                        }
                    }
                    refresh_slots(&mut menu);
                }
                Action::Option(n) => match n {
                    2 | 3 => action = Action::Adjust(n, 1),
                    4 => action = Action::Adjust(n, -1),
                    _ => {}
                },
                Action::Adult(0) => {
                    if cfg.toggle_lock() {
                        menu.state.ask_password();
                    } else {
                        cfg.save();
                    }
                }
                Action::Adult(_) if cfg.password.is_empty() => menu.state.ask_password(),
                Action::Adult(_) => {}
                Action::Password(i) => {
                    let text = std::mem::take(&mut menu.state.typed);
                    cfg.password_typed(i, &text);
                    cfg.save();
                }
                Action::Advanced(i) => {
                    if let Some(b) = cfg.advanced()[i].as_mut() {
                        **b = !**b;
                    }
                    cfg.save();
                }
                Action::Aim(line, d) => {
                    cfg.adjust_aim(line, d);
                    cfg.save();
                }
                Action::Bind(0) => {
                    cfg.invert_mouse = !cfg.invert_mouse;
                    cfg.save();
                }
                Action::Bind(i) => binding = Some(i - 1).filter(|_| !platform::VITA),
                Action::Mode(_) if platform::VITA => {
                    cfg.widescreen = !cfg.widescreen;
                    cfg.save();
                }
                Action::Mode(i) => {
                    if let Some(&(w, h)) = MODES.get(i) {
                        cfg.size = (w, h);
                        cfg.fullscreen = false;
                        let _ = window.set_fullscreen(sdl2::video::FullscreenType::Off);
                        let _ = window.set_size(w, h);
                        window.set_position(sdl2::video::WindowPos::Centered, sdl2::video::WindowPos::Centered);
                    } else if i == MODES.len() {
                        cfg.fullscreen = !cfg.fullscreen;
                        let kind = if cfg.fullscreen { sdl2::video::FullscreenType::Desktop } else { sdl2::video::FullscreenType::Off };
                        let _ = window.set_fullscreen(kind);
                    } else {
                        cfg.widescreen = !cfg.widescreen;
                    }
                    cfg.save();
                }
                Action::Adjust(..) | Action::None => {}
            }
            if let Action::Adjust(n, d) = action {
                let step = |v: u32, lo: i32, hi: i32| (v as i32 + d).clamp(lo, hi) as u32;
                match n {
                    2 => {
                        cfg.volume = if d > 0 && cfg.volume == 10 { 0 } else { step(cfg.volume, 0, 10) };
                        viewer.audio.set_volume(cfg.volume as f32 / 10.0);
                    }
                    4 => cfg.hud = HudPlace::ALL[(cfg.hud as i32 + d).rem_euclid(3) as usize],
                    5 => cfg.crosshair = (cfg.crosshair as i32 + d).rem_euclid(4) as u8,
                    3 => cfg.sensitivity = if d > 0 && cfg.sensitivity == 10 { 1 } else { step(cfg.sensitivity, 1, 10) },
                    _ => {}
                }
                cfg.save();
            }
            last = Instant::now();
            let now = t0.elapsed().as_secs_f32();
            menu.advance(now - opt.time);
            opt.time = now;
            if menu.state.screen.is_some() {
                fill_lists(&mut menu, &cfg, binding);
                if menu.state.in_game || menu.state.screen == Some(Screen::Skill) {
                    let vis = viewer.visible(use_pvs);
                    draw_world(&viewer, &mut renderer, &cfg, size, &opt, vis.as_deref());
                } else {
                    viewer.playing = false;
                    renderer.clear(size, &RenderOptions { clear_color: [0.0; 3], ..opt });
                }
                menu.draw(size, true);
                window.gl_swap_window();
            }
            continue;
        }
        for ev in events.poll_iter() {
            match ev {
                Event::Quit { .. } => break 'main,
                Event::ControllerDeviceAdded { which, .. } => {
                    pads.extend(controllers.as_ref().and_then(|c| c.open(which).ok()));
                }
                Event::ControllerButtonDown { button: Button::A | Button::B, .. } if viewer.note.is_some() => viewer.close_note(),
                Event::ControllerButtonDown { button, .. } => match platform::pad_press(button, platform::VITA) {
                    Some(PadAct::Menu) => {
                        refresh_slots(&mut menu);
                        menu.state.in_game = viewer.playing;
                        menu.state.open(Screen::Main);
                        menu.footer.clear();
                    }
                    Some(PadAct::UseItem) => use_item = true,
                    Some(PadAct::Weapon(d)) => wheel += d,
                    Some(PadAct::Item(d)) => item_step = d,
                    Some(PadAct::Zoom) => viewer.press_zoom(),
                    Some(PadAct::Toggle(p)) => toggle = Some(p),
                    None => {}
                },
                Event::KeyDown { keycode: Some(Keycode::Escape), .. } => {
                    refresh_slots(&mut menu);
                    menu.state.in_game = viewer.playing;
                    menu.state.open(Screen::Main);
                    menu.footer.clear();
                }
                Event::KeyDown { keycode: Some(Keycode::F8), repeat: false, .. } => {
                    model_mode = !model_mode;
                    if model_mode {
                        model_viewer.load(&mut viewer.hal, &zinf);
                    }
                }
                Event::MouseMotion { xrel, yrel, .. } if model_mode => model_viewer.rotate(xrel as f32, yrel as f32),
                Event::MouseWheel { y, .. } if model_mode => model_viewer.wheel(y),
                Event::KeyDown { keycode: Some(k), .. }
                    if model_mode && model_viewer.key(k, &mut viewer.hal, &zinf) => {}
                Event::MouseMotion { xrel, yrel, .. } => {
                    // Mouse para a direita gira para a direita (o yaw cresce de +y para +x).
                    let sx = if opt.game_handedness { 1.0 } else { -1.0 };
                    let sy = if cfg.invert_mouse { 1.0 } else { -1.0 };
                    let k = cfg.mouse_rad() / viewer.zoom();
                    viewer.camera.turn(xrel as f32 * k * sx, yrel as f32 * k * sy);
                }
                Event::KeyDown { scancode: Some(sc), repeat: false, .. } if cfg.act_of(sc).is_some_and(|a| {
                    matches!(a, Act::UseItem | Act::PrevItem | Act::NextItem | Act::Flashlight | Act::NightVision | Act::Infrared | Act::Jetpack | Act::Zoom)
                }) =>
                {
                    match cfg.act_of(sc) {
                        Some(Act::UseItem) => use_item = true,
                        Some(Act::PrevItem) => item_step = -1,
                        Some(Act::NextItem) => item_step = 1,
                        Some(Act::Flashlight) => toggle = Some(Power::Flashlight),
                        Some(Act::NightVision) => toggle = Some(Power::NightVision),
                        Some(Act::Infrared) => toggle = Some(Power::Infrared),
                        Some(Act::Jetpack) => toggle = Some(Power::Jetpack),
                        Some(Act::Zoom) => viewer.press_zoom(),
                        _ => {}
                    }
                }
                Event::MouseWheel { y, .. } => wheel += y,
                Event::MouseButtonDown { .. } | Event::KeyDown { keycode: Some(Keycode::Return), .. }
                    if viewer.note.is_some() =>
                {
                    viewer.close_note();
                }
                Event::KeyDown { keycode: Some(k), repeat: false, .. } if (k.into_i32() - '1' as i32) as u32 <= 8 => {
                    select = Some((k.into_i32() - '0' as i32) as usize);
                }
                Event::KeyDown { keycode: Some(k), keymod, repeat: false, .. } => match k {
                    Keycode::F9 => {
                        let script = viewer.game.script.clone();
                        viewer.game.arsenal.fill(&script);
                    }
                    Keycode::F5 if keymod.intersects(Mod::LSHIFTMOD | Mod::RSHIFTMOD) => {
                        viewer.show_hidden = !viewer.show_hidden;
                        viewer.show_objects = true;
                    }
                    Keycode::Backspace => {
                        cfg.crosshair = (cfg.crosshair + 1) & 3;
                        cfg.save();
                    }
                    Keycode::F5 => viewer.show_objects = !viewer.show_objects,
                    Keycode::F1 => opt.game_handedness = !opt.game_handedness,
                    Keycode::F2 => opt.lighting = !opt.lighting,
                    Keycode::F3 => opt.light_scale = (opt.light_scale - 0.25).max(0.25),
                    Keycode::F4 => opt.light_scale = (opt.light_scale + 0.25).min(4.0),
                    Keycode::F12 => screenshot = true,
                    Keycode::F6 => viewer.toggle_player(),
                    Keycode::F7 => use_pvs = !use_pvs,
                    Keycode::Home => {
                        let playing = viewer.playing;
                        viewer.restart(&mut renderer)?;
                        viewer.playing = playing;
                    }
                    Keycode::PageUp | Keycode::PageDown => {
                        let step = if k == Keycode::PageUp { 1 } else { -1 };
                        let mut n = viewer.level_no + step;
                        if n > LAST_LEVEL {
                            n = FIRST_LEVEL;
                        }
                        if n < FIRST_LEVEL {
                            n = LAST_LEVEL;
                        }
                        if let Err(e) = viewer.load(&mut renderer, n, None) {
                            eprintln!("nivel {n}: {e}");
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }

        let now = Instant::now();
        let dt = (now - last).as_secs_f32().min(0.1);
        last = now;
        let keys = events.keyboard_state();
        let held = |codes: &[Scancode]| codes.iter().any(|c| keys.is_scancode_pressed(*c));
        let mirrored = !opt.game_handedness;
        let key = |a: Act| keys.is_scancode_pressed(cfg.key(a));
        // Controle: analogico esquerdo anda, direito olha, gatilhos atiram e chutam.
        let pad = pads.iter().find(|p| p.attached());
        let axis = |a: Axis| pad.map_or(0.0, |p| p.axis(a) as f32 / 32767.0);
        let button = |b: Button| pad.is_some_and(|p| p.button(b));
        const DEAD: f32 = 0.35;
        let (lx, ly) = (axis(Axis::LeftX), axis(Axis::LeftY));
        let (left, right) = (key(Act::Left) || held(&[Scancode::Left]) || lx < -DEAD, key(Act::Right) || held(&[Scancode::Right]) || lx > DEAD);
        let jetpack = viewer.game.arsenal.power(Power::Jetpack) > 0;
        let held_pad = pad.map_or(Default::default(), |_| platform::pad_held(button, lx.hypot(ly), jetpack, platform::VITA));
        let input = PlayerInput {
            forward: key(Act::Forward) || held(&[Scancode::Up]) || ly < -DEAD,
            back: key(Act::Back) || held(&[Scancode::Down]) || ly > DEAD,
            left: if mirrored { right } else { left },
            right: if mirrored { left } else { right },
            jump: key(Act::Jump) || held_pad.jump,
            crouch: key(Act::Crouch) || held_pad.crouch,
            walk: key(Act::Walk) || held_pad.walk,
            booster: key(Act::Booster) || held_pad.booster,
        };
        let (rx, ry) = (axis(Axis::RightX), axis(Axis::RightY));
        let curve = |v: f32| if v.abs() < 0.15 { 0.0 } else { v * v.abs() };
        if pad.is_some() && viewer.playing {
            let sx = if opt.game_handedness { 1.0 } else { -1.0 };
            let sy = if cfg.invert_mouse { 1.0 } else { -1.0 };
            let rate = 3.0 * cfg.sensitivity as f32 / 5.0 * dt / viewer.zoom();
            viewer.camera.turn(curve(rx) * rate * sx, curve(ry) * rate * 0.6 * sy);
        }
        let mouse = events.mouse_state();
        let input = GameInput {
            walk: input,
            fire: mouse.is_mouse_button_pressed(MouseButton::Left) || key(Act::Fire) || axis(Axis::TriggerRight) > 0.5 || held_pad.fire,
            kick: mouse.is_mouse_button_pressed(MouseButton::Right) || key(Act::Kick) || axis(Axis::TriggerLeft) > 0.5 || held_pad.kick,
            select,
            wheel: -wheel.signum(),
            use_item,
            item_step,
            toggle,
        };
        let speed = WALK_SPEED
            * dt
            * if keys.is_scancode_pressed(Scancode::LShift) || keys.is_scancode_pressed(Scancode::RShift) {
                RUN_FACTOR
            } else {
                1.0
            };
        let f = viewer.camera.forward();
        let r = viewer.camera.right();
        // No modo espelhado (F1) a tela inverte o X: A/D seguem a tela.
        let rs = if opt.game_handedness { 1.0 } else { -1.0 };
        let mut d = [0.0f32; 3];
        let mut add = |v: [f32; 3], s: f32| {
            for i in 0..3 {
                d[i] += v[i] * s;
            }
        };
        if keys.is_scancode_pressed(Scancode::W) {
            add(f, speed);
        }
        if keys.is_scancode_pressed(Scancode::S) {
            add(f, -speed);
        }
        if keys.is_scancode_pressed(Scancode::D) {
            add(r, speed * rs);
        }
        if keys.is_scancode_pressed(Scancode::A) {
            add(r, -speed * rs);
        }
        if keys.is_scancode_pressed(Scancode::Space) {
            add([0.0, 0.0, -1.0], speed);
        }
        if keys.is_scancode_pressed(Scancode::C) || keys.is_scancode_pressed(Scancode::LCtrl) {
            add([0.0, 0.0, 1.0], speed);
        }
        if !model_mode {
            if !viewer.playing {
                viewer.camera.translate(d);
            }
            // A troca de arma so conta quando um tique a leva.
            if viewer.advance(&mut renderer, dt, input)? {
                (wheel, select) = (0, None);
                (use_item, item_step, toggle) = (false, 0, None);
            }
        }

        if viewer.ended {
            viewer.ended = false;
            viewer.playing = false;
            if let Some(name) = logos.iter().find(|n| n.to_lowercase().starts_with("outro")) {
                if !args.no_video && !play_video(name, &mut events, &mut viewer, &window, &renderer)? {
                    break 'main;
                }
            }
            menu.state.in_game = false;
            menu.state.open(Screen::Main);
            continue;
        }
        opt.time = t0.elapsed().as_secs_f32();
        let (w, h) = window.drawable_size();
        let vis = viewer.visible(use_pvs);
        let calls = if model_mode {
            model_viewer.advance(dt);
            draw_models(&model_viewer, &renderer, (w as i32, h as i32), &opt);
            1
        } else {
            let calls = draw_world(&viewer, &mut renderer, &cfg, (w as i32, h as i32), &opt, vis.as_deref());
            calls
        };
        let nvis = vis.as_ref().map(|v| v.iter().filter(|&&x| x).count());

        if screenshot {
            let rgb = renderer.read_pixels(w as i32, h as i32);
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let path = args.prints.join(format!("mortyr_nivel{:02}_{stamp}.png", viewer.level_no));
            match save_png(&path, w, h, &rgb) {
                Ok(()) => println!("print salvo em {}", path.display()),
                Err(e) => eprintln!("print falhou: {e}"),
            }
        }
        window.gl_swap_window();

        fps_acc.0 += 1;
        if fps_acc.1.elapsed().as_secs_f32() >= 0.5 {
            fps_acc.2 = fps_acc.0 as f32 / fps_acc.1.elapsed().as_secs_f32();
            fps_acc = (0, Instant::now(), fps_acc.2);
            let c = &viewer.camera;
            let title = format!(
                "Mortyr - {} - nivel {} ({}) - {:.0} fps - {} | PVS {} (F7) {} chamadas | {} | luz {}x{} | pos {:.0} {:.0} {:.0} ang {}",
                if viewer.playing { "jogador (F6)" } else { "voo livre (F6)" },
                viewer.level_no,
                viewer.level.stage.map_file,
                fps_acc.2,
                viewer.scene_info,
                match nvis {
                    Some(n) => format!("{n} voxels"),
                    None => "desligado".to_string(),
                },
                calls,
                if opt.game_handedness { "como no jogo (F1)" } else { "espelhado (F1)" },
                if opt.lighting { "" } else { "desligada " },
                opt.light_scale,
                c.pos[0],
                c.pos[1],
                c.pos[2],
                c.game_angle()
            );
            let _ = window.set_title(&title);
        }
    }
    Ok(())
}

/// Procura os lugares mais pesados do nivel (mais triangulos na lista do PVS),
/// mede cada um em 8 direcoes e, a parte, o custo de um tique do jogo.
fn benchmark_worst(viewer: &mut Viewer, r: &mut Renderer, window: &sdl2::video::Window, opt: &RenderOptions, frames: u32) -> Result<(), String> {
    let (w, h) = window.drawable_size();
    let size = (w as i32, h as i32);
    let mut spots: Vec<(usize, [f32; 3])> = Vec::new();
    for v in viewer.level.vox.voxels.iter().filter(|v| v.is_top_level()) {
        viewer.camera.pos = v.center.map(|c| c as f32);
        spots.push((viewer.scene.triangles_visible(viewer.visible(true).as_deref()), viewer.camera.pos));
    }
    spots.sort_by_key(|s| std::cmp::Reverse(s.0));
    let (mut worst, mut sum, mut count) = ((0.0f64, 0usize, [0.0f32; 3]), 0.0, 0);
    for &(triangles, pos) in spots.iter().take(5) {
        viewer.camera.pos = pos;
        for side in 0..8 {
            viewer.camera.yaw = side as f32 * std::f32::consts::FRAC_PI_4;
            let vis = viewer.visible(true);
            let mut run = |n: u32| {
                let t = Instant::now();
                for _ in 0..n {
                    viewer.draw(r, size, opt, vis.as_deref());
                    window.gl_swap_window();
                }
                unsafe { gl::Finish() };
                t.elapsed().as_secs_f64() * 1000.0 / n as f64
            };
            run(3);
            let ms = run((frames / 10).max(10));
            (sum, count) = (sum + ms, count + 1);
            if ms > worst.0 {
                worst = (ms, triangles, pos);
            }
        }
    }
    let mut ticks: Vec<f64> = Vec::new();
    for _ in 0..200 {
        let t = Instant::now();
        viewer.advance(r, 0.04, GameInput::default()).map_err(|e| e.to_string())?;
        ticks.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    ticks.sort_by(f64::total_cmp);
    println!(
        "pior lugar nivel {}: {:.3} ms ({:.0} fps), {} triangulos em {:?}; media dos 5 lugares {:.3} ms; tique do jogo {:.3} ms, pior {:.3} ms",
        viewer.level_no,
        worst.0,
        1000.0 / worst.0,
        worst.1,
        worst.2,
        sum / count as f64,
        ticks[100],
        ticks[199]
    );
    Ok(())
}
