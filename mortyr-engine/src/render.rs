//! Renderizador OpenGL ES 2.0.
//!
//! So usa o que existe em OpenGL ES 2.0 / GLSL ES 1.00 (e em vitaGL):
//! VBOs, `glDrawArrays(GL_TRIANGLES)`, texturas RGBA 2D com mipmaps e
//! GL_REPEAT (texturas potencia de 2), blending e depth test. Nada de VAO,
//! UBO, instancing ou indices de 32 bits.
//!
//! Em contexto OpenGL de desktop (fallback quando nao ha perfil ES), o mesmo
//! GLSL e compilado com um preambulo `#version 120`.

use crate::camera::Camera;
use crate::math::{self, Mat4};
use crate::scene::{DynamicBatch, Effect, FaceSpan, LevelScene, Vertex};
use gl::types::*;
use std::collections::HashMap;
use std::ffi::CString;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlFlavor {
    /// Contexto OpenGL ES 2.0 (vitaGL, ANGLE, drivers com perfil ES).
    Es2,
    /// Contexto OpenGL 2.1 de desktop, usado so como alternativa no PC.
    Desktop,
}

#[derive(Debug, Clone, Copy)]
pub struct RenderOptions {
    /// `true` = como o jogo mostra (sistema canhoto). `false` = espelhado em X.
    pub game_handedness: bool,
    pub lighting: bool,
    /// Multiplicador da luz do LAM (ver docs/03-mapas.md).
    pub light_scale: f32,
    /// Segundos desde o inicio (animacao de agua/lava).
    pub time: f32,
    /// Aproximacao do zoom, 1..16 (0x4c223c / 128).
    pub zoom: f32,
    /// Projecao da arma na mao (`deformacja_ogniskowej`, 0x442370).
    pub hand: bool,
    pub fog: Fog,
    /// Passada do reflexo: altura (z) do piso espelhado.
    pub mirror: Option<f32>,
    /// Desenha os pisos espelhados refletindo; `false` = opacos.
    pub reflections: bool,
    /// Cor de fundo (diagnostico de buracos: magenta).
    pub clear_color: [f32; 3],
    /// Canto inferior esquerdo da area de desenho na janela (imagem 4:3 com faixas).
    pub origin: (i32, i32),
    /// Descarta faces vistas por tras (padrao). Desligar ajuda a diagnosticar.
    pub backface_culling: bool,
    pub sight: Sight,
    pub sky: Sky,
    /// Clarões e projeteis acesos (0x40e780); intensidade 0 = vazio.
    pub lights: [DynLight; MAX_LIGHTS],
}

/// Quantas luzes dinamicas o shader do mapa soma (o jogo aceita 32).
pub const MAX_LIGHTS: usize = 16;

/// Luz dinamica: posicao no mundo, intensidade (`b` x 0,01 x queda) e cor 0..1.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DynLight {
    pub pos: [f32; 3],
    pub intensity: f32,
    pub color: [f32; 3],
}

/// Ceu (0x41ab00): textura presa a camera, com a cor em gradiente na diagonal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sky {
    /// `kolory_nieba`, RGB 0..1.
    pub colors: [[f32; 3]; 2],
    /// `model_nieba` acima de 2: soma a textura seguinte, com o dobro da velocidade.
    pub clouds: bool,
    /// Deslocamento da textura, 0..1.
    pub shift: f32,
}

impl Default for Sky {
    /// Cores que o jogo poe antes de ler a etapa (0x44d7d0).
    fn default() -> Self {
        let half = 128.0 / 255.0;
        Sky { colors: [[0.0, half, half], [1.0, half, half]], clouds: false, shift: 0.0 }
    }
}

/// Quantos volumes de luz o jogo guarda por voxel.
pub const MAX_VOLUMES: usize = 8;

/// Elipsoide de luz (registros de 40 bytes do VOXA): os feixes das janelas.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FogVolume {
    pub center: [f32; 3],
    /// Meios eixos.
    pub half: [f32; 3],
}

/// Neblina (0x430910): cor somada depois da textura, por vertice.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Fog {
    /// Cor na distancia maxima, RGB 0..1 (`zamglenie_*`).
    pub color: [f32; 3],
    /// Cresce com a distancia (`mgla_liniowa_dozwolona`, ou camera num liquido).
    pub linear: bool,
    /// Camera dentro de agua, acido ou lava: a neblina comeca ja perto.
    pub liquid: bool,
    pub volumes: [FogVolume; MAX_VOLUMES],
    pub volume_count: usize,
}

/// Cor da luz com os oculos (0x40abb0).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Sight {
    #[default]
    Normal,
    Night,
    Infrared,
    Omni,
}

impl Sight {
    /// Fator por canal e luz minima. O jogo so corta canais; o minimo e escolha do port.
    pub fn tint(self, object: bool) -> ([f32; 3], f32) {
        match self {
            Sight::Normal => ([1.0; 3], 0.0),
            Sight::Night => ([0.0, 1.0, 0.0], 0.45),
            Sight::Infrared => ([1.0, 0.0, 0.0], if object { 1.0 } else { 0.1 }),
            Sight::Omni => ([0.5, 0.5, 2.0], 0.0),
        }
    }
}

impl Default for RenderOptions {
    fn default() -> Self {
        RenderOptions {
            game_handedness: true,
            lighting: true,
            light_scale: 1.0,
            time: 0.0,
            zoom: 1.0,
            hand: false,
            fog: Fog::default(),
            mirror: None,
            reflections: true,
            clear_color: [0.02, 0.02, 0.03],
            origin: (0, 0),
            backface_culling: true,
            sight: Sight::Normal,
            sky: Sky::default(),
            lights: [DynLight::default(); MAX_LIGHTS],
        }
    }
}

/// Neblina e recorte do reflexo, iguais no mapa e nos modelos.
// Nos shaders, produto dentro de comparacao vai entre parenteses: sem eles o tradutor do
// vitaGL (PS Vita) engole o resto da expressao (docs/12-vita.md).
pub(crate) const SCENE_VERTEX: &str = r#"
uniform float u_lens;       // recuo da camera (0x55978c): w = recuo + distancia
uniform vec4 u_fog;         // cor na distancia maxima; w = 1 com neblina linear
uniform float u_fog_base;   // 0.4 dentro de liquido
uniform vec3 u_eye;
uniform vec3 u_vol_pos[8];
uniform vec3 u_vol_scale[8]; // 9.7979 / meio eixo
uniform float u_vol_count;
uniform vec4 u_clip;        // plano do espelho; so passa quem fica do lado positivo
varying vec3 v_fog;
varying float v_side;
void scene(vec3 world, float w) {
    float i = 0.0;
    if (u_fog.w > 0.5) {
        // Diferenca dos bits do float (0x3c800000 - 1/w) >> 18: 32 passos por oitava.
        float r = (u_lens / max(w, 0.001) - u_fog_base) * 64.0;
        if (r < 0.001) i = 95.0;
        else if (r < 1.0) {
            float e = floor(log2(r));
            i = min((1.0 - e - r / exp2(e)) * 32.0, 95.0);
        }
    }
    float best = 0.0;
    for (int k = 0; k < 8; k++) {
        if (float(k) >= u_vol_count) break;
        vec3 c = (u_vol_pos[k] - u_eye) * u_vol_scale[k];
        vec3 d = (world - u_eye) * u_vol_scale[k];
        float dd = max(dot(d, d), 0.001);
        float b = -2.0 * dot(d, c);
        float q = dot(c, c) - 96.0;
        float disc = b * b - 4.0 * dd * q;
        if (disc > 0.0) {
            if (q > 0.0) {
                float near = sqrt(q + 96.0) - 9.7979;
                if (dd > (near * near) && b < 0.0) best = max(best, disc / dd);
            } else {
                float t = sqrt(disc) - b;
                best = max(best, t * t / (4.0 * dd));
            }
        }
    }
    v_fog = u_fog.rgb * ((i + min(best, 190.0) * 0.5) / 95.0);
    v_side = dot(u_clip, vec4(world, 1.0));
}
"#;

const VERTEX_SHADER: &str = r#"
attribute vec3 a_pos;
attribute vec2 a_uv;
attribute vec4 a_color;
uniform mat4 u_mvp;
uniform vec2 u_scroll;
uniform vec4 u_lpos[16];    // xyz; w = intensidade x 2560000
uniform vec3 u_lcol[16];
uniform float u_sky;        // camada do ceu: 0 = nao e ceu, 1, 2
uniform float u_sky_shift;
uniform vec3 u_sky_from;
uniform vec3 u_sky_to;
varying vec2 v_uv;
varying vec4 v_color;
varying vec3 v_dyn;
void main() {
    v_uv = a_uv + u_scroll;
    v_color = a_color;
    // 0x40e780: dentro de d^2 < 128000 soma cor x k / 256, k = int(I x 2560000 / (d^2 + 20)).
    v_dyn = vec3(0.0);
    for (int i = 0; i < 16; i++) {
        vec3 d = u_lpos[i].xyz - a_pos;
        float d2 = dot(d, d);
        if (d2 < 128000.0) {
            v_dyn += u_lcol[i] * (floor(u_lpos[i].w / (d2 + 20.0)) / 256.0);
        }
    }
    // O teto de 255 vale por vertice, antes de interpolar.
    v_dyn = min(v_dyn, 1.0 - a_color.rgb);
    gl_Position = u_mvp * vec4(a_pos, 1.0);
    scene(a_pos, gl_Position.w);
    if (u_sky > 0.5) {
        vec2 d = a_pos.xy - u_eye.xy;
        v_uv = d * 0.0008 + u_sky * u_sky_shift;
        v_color.rgb = mix(u_sky_from, u_sky_to, (clamp((d.x + d.y) * 0.1, -127.0, 128.0) + 127.0) / 256.0);
        v_dyn = vec3(0.0);
        if (u_sky > 1.5) v_fog = vec3(0.0);
    }
}
"#;

const FRAGMENT_SHADER: &str = r#"
uniform sampler2D u_tex;
uniform float u_use_tex;
uniform float u_light;      // 0 = sem luz; >0 = multiplicador da cor do LAM
uniform float u_alpha;
uniform float u_alpha_test;
uniform vec3 u_flat;
uniform vec3 u_tint;        // canais dos oculos
uniform float u_floor;      // luz minima
uniform float u_dim;        // 0.5 no reflexo e no piso espelhado
varying vec2 v_uv;
varying vec4 v_color;
varying vec3 v_dyn;
varying vec3 v_fog;
varying float v_side;
void main() {
    if (v_side < 0.0) discard;
    vec4 t = texture2D(u_tex, v_uv);
    vec4 base = mix(vec4(u_flat, 1.0), t, u_use_tex);
    if (u_alpha_test > 0.5 && base.a < 0.5) discard;
    vec3 light = u_light > 0.0 ? min(v_color.rgb * u_light + v_dyn, vec3(1.0)) : vec3(1.0);
    light = min(max(light, vec3(u_floor)) * u_tint, vec3(1.0));
    gl_FragColor = vec4((base.rgb * light + v_fog * min(u_tint, vec3(1.0))) * u_dim, u_alpha);
}
"#;

/// Recuo da camera em unidades, por ponto de zoom (`zoom * 0,0625`, 0x40a090).
const LENS: f32 = 8.0;
/// Meia altura da tela sobre a distancia focal: 240 / 256 pixels a 640x480.
const TAN_HALF: f32 = 240.0 / 256.0;

/// Recuo da camera e tangente do meio angulo vertical.
///
/// O jogo projeta com `x * f / (K + profundidade)`: a camera fica K atras do
/// olho e nada antes do olho aparece. A arma usa o dobro do K com o mesmo f/K.
pub(crate) fn lens(opt: &RenderOptions) -> (f32, f32) {
    let k = if opt.hand { 2.0 } else { 1.0 };
    let zoom = opt.zoom.max(0.1);
    (LENS * zoom * k, TAN_HALF / (zoom * k))
}

/// Matriz mundo -> tela, com o modo "nao espelhado" (inverte o X da tela).
pub(crate) fn view_projection(camera: &Camera, viewport: (i32, i32), opt: &RenderOptions) -> Mat4 {
    let aspect = viewport.0.max(1) as f32 / viewport.1.max(1) as f32;
    let (back, tan) = lens(opt);
    let mut proj = math::perspective(2.0 * tan.atan(), aspect, back, 40000.0);
    // Recuo da camera: soma `-back` ao z da visao.
    for r in 0..4 {
        proj[12 + r] -= proj[8 + r] * back;
    }
    let flip = if opt.game_handedness { math::identity() } else { math::scale(-1.0, 1.0, 1.0) };
    let mut view = camera.view();
    if let Some(z) = opt.mirror {
        let mut m = math::scale(1.0, 1.0, -1.0);
        m[14] = 2.0 * z;
        view = math::mul(&view, &m);
    }
    math::mul(&math::mul(&flip, &proj), &view)
}

/// Sentido das faces de frente: o mapeamento do jogo e uma reflexao, e o
/// espelho e outra.
pub(crate) fn front_face(opt: &RenderOptions) -> GLenum {
    if opt.game_handedness != opt.mirror.is_some() {
        gl::CW
    } else {
        gl::CCW
    }
}

/// Oculos, neblina e reflexo, iguais no mapa e nos modelos.
pub(crate) struct SceneUniforms {
    tint: GLint,
    floor: GLint,
    dim: GLint,
    lens: GLint,
    fog: GLint,
    fog_base: GLint,
    eye: GLint,
    vol_pos: GLint,
    vol_scale: GLint,
    vol_count: GLint,
    clip: GLint,
}

impl SceneUniforms {
    pub(crate) unsafe fn new(program: GLuint) -> SceneUniforms {
        let uni = |n: &str| uniform(program, n);
        SceneUniforms {
            tint: uni("u_tint"),
            floor: uni("u_floor"),
            dim: uni("u_dim"),
            lens: uni("u_lens"),
            fog: uni("u_fog"),
            fog_base: uni("u_fog_base"),
            eye: uni("u_eye"),
            vol_pos: uni("u_vol_pos"),
            vol_scale: uni("u_vol_scale"),
            vol_count: uni("u_vol_count"),
            clip: uni("u_clip"),
        }
    }

    /// O programa ja deve estar em uso.
    pub(crate) unsafe fn set(&self, camera: &Camera, opt: &RenderOptions, object: bool) {
        let (t, floor) = opt.sight.tint(object);
        gl::Uniform3f(self.tint, t[0], t[1], t[2]);
        gl::Uniform1f(self.floor, floor);
        gl::Uniform1f(self.dim, if opt.mirror.is_some() { 0.5 } else { 1.0 });
        gl::Uniform1f(self.lens, lens(opt).0);
        let f = &opt.fog;
        gl::Uniform4f(self.fog, f.color[0], f.color[1], f.color[2], if f.linear || f.liquid { 1.0 } else { 0.0 });
        gl::Uniform1f(self.fog_base, if f.liquid { 0.4 } else { 0.0 });
        let [x, y, z] = camera.pos;
        gl::Uniform3f(self.eye, x, y, opt.mirror.map_or(z, |m| 2.0 * m - z));
        let pos = f.volumes.map(|v| v.center);
        let scale = f.volumes.map(|v| v.half.map(|r| 9.7979 / r.max(1.0)));
        gl::Uniform3fv(self.vol_pos, MAX_VOLUMES as GLsizei, pos.as_ptr() as *const _);
        gl::Uniform3fv(self.vol_scale, MAX_VOLUMES as GLsizei, scale.as_ptr() as *const _);
        gl::Uniform1f(self.vol_count, f.volume_count.min(MAX_VOLUMES) as f32);
        // z cresce para baixo: acima do piso = z menor.
        let c = opt.mirror.map_or([0.0, 0.0, 0.0, 1.0], |m| [0.0, 0.0, -1.0, m + 0.5]);
        gl::Uniform4f(self.clip, c[0], c[1], c[2], c[3]);
    }

    /// Piso espelhado: metade da cor.
    unsafe fn set_dim(&self, dim: f32) {
        gl::Uniform1f(self.dim, dim);
    }
}

/// O que uma passada desenha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    Opaque,
    Blended,
    /// So a profundidade dos pisos espelhados: guarda o reflexo do que ha embaixo.
    MirrorDepth,
    /// Os pisos espelhados somados ao reflexo, com metade da cor (0x41c640).
    MirrorFloor,
}

impl Pass {
    fn takes(self, e: Effect, opt: &RenderOptions) -> bool {
        match self {
            Pass::Opaque => !e.is_blended() && (e != Effect::Mirror || !opt.reflections),
            Pass::Blended => e.is_blended(),
            Pass::MirrorDepth | Pass::MirrorFloor => e == Effect::Mirror,
        }
    }
}

struct GpuBatch {
    code: Option<i32>,
    ranges: Vec<crate::scene::ChunkRange>,
    vbo: GLuint,
    count: GLsizei,
    texture: Option<GLuint>,
    effect: Effect,
}

impl GpuBatch {
    /// Desenha as faixas visiveis do lote (ja ligado) e devolve quantas chamadas fez.
    unsafe fn draw(&self, visible: Option<&[bool]>) -> usize {
        let Some(vis) = visible.filter(|_| !self.ranges.is_empty()) else {
            gl::DrawArrays(gl::TRIANGLES, 0, self.count);
            return 1;
        };
        let mut calls = 0;
        // Junta faixas visiveis contiguas numa chamada so.
        let mut run: Option<(u32, u32)> = None;
        for r in &self.ranges {
            if !vis.get(r.chunk as usize).copied().unwrap_or(true) {
                continue;
            }
            run = match run {
                Some((s, e)) if e == r.start => Some((s, r.start + r.count)),
                Some((s, e)) => {
                    gl::DrawArrays(gl::TRIANGLES, s as GLint, (e - s) as GLsizei);
                    calls += 1;
                    Some((r.start, r.start + r.count))
                }
                None => Some((r.start, r.start + r.count)),
            };
        }
        if let Some((s, e)) = run {
            gl::DrawArrays(gl::TRIANGLES, s as GLint, (e - s) as GLsizei);
            calls += 1;
        }
        calls
    }
}

pub struct Renderer {
    flavor: GlFlavor,
    program: GLuint,
    a_pos: GLuint,
    a_uv: GLuint,
    a_color: GLuint,
    u_mvp: GLint,
    u_scroll: GLint,
    u_tex: GLint,
    u_use_tex: GLint,
    u_light: GLint,
    u_alpha: GLint,
    u_alpha_test: GLint,
    u_flat: GLint,
    u_lpos: GLint,
    u_lcol: GLint,
    u_sky: GLint,
    u_sky_shift: GLint,
    u_sky_from: GLint,
    u_sky_to: GLint,
    shared: SceneUniforms,
    batches: Vec<GpuBatch>,
    textures: Vec<GLuint>,
    by_code: HashMap<i32, GLuint>,
    /// Lotes refeitos a cada quadro (portas e elevadores).
    dynamic: Vec<GpuBatch>,
    spare: Vec<GLuint>,
}

impl Renderer {
    /// As funcoes GL ja devem estar carregadas (`gl::load_with`).
    pub fn new(flavor: GlFlavor) -> Result<Renderer, String> {
        unsafe {
            // Drivers de PC podem dar ao contexto ES uma tela sRGB, que clareia
            // tudo ao gravar. O jogo grava a cor crua, como o Direct3D 6.
            // 0x8DB9 = FRAMEBUFFER_SRGB (EXT_sRGB_write_control); onde ele nao
            // existe, a chamada so deixa um erro, que e descartado.
            gl::Disable(0x8DB9);
            gl::GetError();
            let program = build_program(flavor, &format!("{SCENE_VERTEX}{VERTEX_SHADER}"), FRAGMENT_SHADER)?;
            let attr = |n: &str| attribute(program, n);
            let uni = |n: &str| uniform(program, n);
            Ok(Renderer {
                shared: SceneUniforms::new(program),
                flavor,
                program,
                a_pos: attr("a_pos"),
                a_uv: attr("a_uv"),
                a_color: attr("a_color"),
                u_mvp: uni("u_mvp"),
                u_scroll: uni("u_scroll"),
                u_tex: uni("u_tex"),
                u_use_tex: uni("u_use_tex"),
                u_light: uni("u_light"),
                u_alpha: uni("u_alpha"),
                u_alpha_test: uni("u_alpha_test"),
                u_flat: uni("u_flat"),
                u_lpos: uni("u_lpos"),
                u_lcol: uni("u_lcol"),
                u_sky: uni("u_sky"),
                u_sky_shift: uni("u_sky_shift"),
                u_sky_from: uni("u_sky_from"),
                u_sky_to: uni("u_sky_to"),
                batches: Vec::new(),
                textures: Vec::new(),
                by_code: HashMap::new(),
                dynamic: Vec::new(),
                spare: Vec::new(),
            })
        }
    }

    pub fn flavor(&self) -> GlFlavor {
        self.flavor
    }

    /// Envia a cena para a GPU, liberando a anterior.
    pub fn upload(&mut self, scene: &LevelScene) {
        self.clear_scene();
        unsafe {
            for img in &scene.textures {
                let tex = create_texture(img.width, img.height, &img.rgba);
                self.by_code.insert(img.code, tex);
                self.textures.push(tex);
            }
            for b in &scene.batches {
                let mut vbo = 0;
                gl::GenBuffers(1, &mut vbo);
                gl::BindBuffer(gl::ARRAY_BUFFER, vbo);
                gl::BufferData(
                    gl::ARRAY_BUFFER,
                    std::mem::size_of_val(b.vertices.as_slice()) as GLsizeiptr,
                    b.vertices.as_ptr() as *const _,
                    gl::STATIC_DRAW,
                );
                self.batches.push(GpuBatch {
                    code: b.texture,
                    ranges: b.ranges.clone(),
                    vbo,
                    count: b.vertices.len() as GLsizei,
                    texture: b.texture.and_then(|c| self.by_code.get(&c).copied()),
                    effect: b.effect,
                });
            }
            gl::BindBuffer(gl::ARRAY_BUFFER, 0);
        }
        // Opacos primeiro, depois recorte, por fim os transparentes.
        self.batches.sort_by_key(|b| (b.effect.is_blended(), b.effect == Effect::Cutout));
    }

    /// Troca os lotes dinamicos do quadro.
    pub fn set_dynamic(&mut self, list: &[DynamicBatch]) {
        self.spare.extend(self.dynamic.drain(..).map(|b| b.vbo));
        for b in list {
            unsafe {
                let vbo = self.spare.pop().unwrap_or_else(|| {
                    let mut v = 0;
                    gl::GenBuffers(1, &mut v);
                    v
                });
                gl::BindBuffer(gl::ARRAY_BUFFER, vbo);
                let size = std::mem::size_of_val(b.vertices.as_slice()) as GLsizeiptr;
                gl::BufferData(gl::ARRAY_BUFFER, size, b.vertices.as_ptr() as *const _, gl::STREAM_DRAW);
                gl::BindBuffer(gl::ARRAY_BUFFER, 0);
                self.dynamic.push(GpuBatch {
                    code: b.texture,
                    // Sem faixas: ja vem so com o que e visivel.
                    ranges: Vec::new(),
                    vbo,
                    count: b.vertices.len() as GLsizei,
                    texture: b.texture.and_then(|c| self.by_code.get(&c).copied()),
                    effect: b.effect,
                });
            }
        }
    }

    /// Apaga uma face do lote fixo: os triangulos viram pontos.
    pub fn erase(&self, s: FaceSpan) {
        let Some(b) = self.batches.iter().find(|b| b.code == s.texture && b.effect == s.effect) else { return };
        let zero = vec![Vertex::default(); s.count as usize];
        let size = std::mem::size_of::<Vertex>();
        unsafe {
            gl::BindBuffer(gl::ARRAY_BUFFER, b.vbo);
            let (at, len) = (s.start as usize * size, zero.len() * size);
            gl::BufferSubData(gl::ARRAY_BUFFER, at as GLintptr, len as GLsizeiptr, zero.as_ptr() as *const _);
            gl::BindBuffer(gl::ARRAY_BUFFER, 0);
        }
    }

    fn clear_scene(&mut self) {
        self.by_code.clear();
        self.spare.extend(self.dynamic.drain(..).map(|b| b.vbo));
        unsafe {
            for v in self.spare.drain(..) {
                gl::DeleteBuffers(1, &v);
            }
            for b in self.batches.drain(..) {
                gl::DeleteBuffers(1, &b.vbo);
            }
            for t in self.textures.drain(..) {
                gl::DeleteTextures(1, &t);
            }
        }
    }

    /// Desenha a cena. `visible[voxel]` (voxels de primeiro nivel) limita o que
    /// e desenhado; `None` desenha tudo. Devolve o numero de chamadas de desenho.
    pub fn draw(&self, camera: &Camera, viewport: (i32, i32), opt: &RenderOptions, visible: Option<&[bool]>) -> usize {
        self.clear(viewport, opt);
        self.draw_pass(camera, viewport, opt, visible, Pass::Opaque) + self.draw_pass(camera, viewport, opt, visible, Pass::Blended)
    }

    /// Prepara a area de desenho e limpa cor e profundidade.
    pub fn clear(&self, viewport: (i32, i32), opt: &RenderOptions) {
        unsafe {
            let (x, y) = opt.origin;
            gl::Viewport(x, y, viewport.0, viewport.1);
            let cc = opt.clear_color;
            gl::ClearColor(cc[0], cc[1], cc[2], 1.0);
            gl::DepthMask(gl::TRUE);
            if (x, y) != (0, 0) {
                gl::Scissor(x, y, viewport.0, viewport.1);
                gl::Enable(gl::SCISSOR_TEST);
            }
            gl::Clear(gl::COLOR_BUFFER_BIT | gl::DEPTH_BUFFER_BIT);
            gl::Disable(gl::SCISSOR_TEST);
        }
    }

    /// So limpa a profundidade.
    pub fn clear_depth(&self) {
        unsafe {
            gl::DepthMask(gl::TRUE);
            gl::Clear(gl::DEPTH_BUFFER_BIT);
        }
    }

    /// Desenha uma das passadas. Os modelos entram entre a opaca e a transparente.
    pub fn draw_pass(
        &self,
        camera: &Camera,
        viewport: (i32, i32),
        opt: &RenderOptions,
        visible: Option<&[bool]>,
        pass: Pass,
    ) -> usize {
        let mut draw_calls = 0usize;
        let mvp = view_projection(camera, viewport, opt);
        unsafe {
            gl::Enable(gl::DEPTH_TEST);
            gl::DepthFunc(gl::LEQUAL);
            gl::Enable(gl::CULL_FACE);
            gl::CullFace(gl::BACK);
            gl::FrontFace(front_face(opt));
            if pass == Pass::MirrorDepth {
                gl::ColorMask(gl::FALSE, gl::FALSE, gl::FALSE, gl::FALSE);
            }

            gl::UseProgram(self.program);
            gl::UniformMatrix4fv(self.u_mvp, 1, gl::FALSE, mvp.as_ptr());
            gl::Uniform1i(self.u_tex, 0);
            self.shared.set(camera, opt, false);
            if pass == Pass::MirrorFloor {
                self.shared.set_dim(0.5);
            }
            let lpos: Vec<f32> =
                opt.lights.iter().flat_map(|l| [l.pos[0], l.pos[1], l.pos[2], l.intensity * 2_560_000.0]).collect();
            let lcol: Vec<f32> = opt.lights.iter().flat_map(|l| l.color).collect();
            gl::Uniform4fv(self.u_lpos, MAX_LIGHTS as GLsizei, lpos.as_ptr());
            gl::Uniform3fv(self.u_lcol, MAX_LIGHTS as GLsizei, lcol.as_ptr());
            let [from, to] = opt.sky.colors;
            gl::Uniform3f(self.u_sky_from, from[0], from[1], from[2]);
            gl::Uniform3f(self.u_sky_to, to[0], to[1], to[2]);
            gl::Uniform1f(self.u_sky_shift, opt.sky.shift);
            gl::ActiveTexture(gl::TEXTURE0);
            let stride = std::mem::size_of::<Vertex>() as GLsizei;
            gl::EnableVertexAttribArray(self.a_pos);
            gl::EnableVertexAttribArray(self.a_uv);
            gl::EnableVertexAttribArray(self.a_color);

            for b in self.batches.iter().chain(&self.dynamic).filter(|b| pass.takes(b.effect, opt)) {
                let e = b.effect;
                if e.is_blended() || pass == Pass::MirrorFloor {
                    gl::Enable(gl::BLEND);
                    gl::BlendFunc(gl::ONE, gl::ONE); // aditiva, como o D3D do jogo
                    gl::DepthMask(gl::FALSE);
                    gl::Disable(gl::CULL_FACE);
                } else {
                    gl::Disable(gl::BLEND);
                    gl::DepthMask(gl::TRUE);
                    if opt.backface_culling {
                        gl::Enable(gl::CULL_FACE);
                    } else {
                        gl::Disable(gl::CULL_FACE);
                    }
                }
                gl::Uniform1f(self.u_sky, if e == Effect::Sky { 1.0 } else { 0.0 });
                let s = e.scroll();
                gl::Uniform2f(self.u_scroll, s[0] * opt.time, s[1] * opt.time);
                let light = if opt.lighting && e.uses_light() { opt.light_scale } else { 0.0 };
                gl::Uniform1f(self.u_light, light);
                gl::Uniform1f(self.u_alpha, e.alpha());
                gl::Uniform1f(self.u_alpha_test, if e == Effect::Cutout { 1.0 } else { 0.0 });
                match b.texture {
                    Some(t) => {
                        gl::BindTexture(gl::TEXTURE_2D, t);
                        gl::Uniform1f(self.u_use_tex, 1.0);
                    }
                    None => {
                        gl::BindTexture(gl::TEXTURE_2D, 0);
                        gl::Uniform1f(self.u_use_tex, 0.0);
                    }
                }
                gl::Uniform3f(self.u_flat, 0.5, 0.0, 0.5);
                gl::BindBuffer(gl::ARRAY_BUFFER, b.vbo);
                gl::VertexAttribPointer(self.a_pos, 3, gl::FLOAT, gl::FALSE, stride, std::ptr::null());
                gl::VertexAttribPointer(self.a_uv, 2, gl::FLOAT, gl::FALSE, stride, 12 as *const _);
                gl::VertexAttribPointer(self.a_color, 4, gl::UNSIGNED_BYTE, gl::TRUE, stride, 20 as *const _);
                draw_calls += b.draw(visible);
                let clouds = b.code.and_then(|c| self.by_code.get(&(c + 1)));
                if let (Effect::Sky, true, Some(&t)) = (e, opt.sky.clouds, clouds) {
                    gl::Enable(gl::BLEND);
                    gl::BlendFunc(gl::ONE, gl::ONE);
                    gl::BindTexture(gl::TEXTURE_2D, t);
                    gl::Uniform1f(self.u_sky, 2.0);
                    draw_calls += b.draw(visible);
                }
            }
            gl::DepthMask(gl::TRUE);
            gl::ColorMask(gl::TRUE, gl::TRUE, gl::TRUE, gl::TRUE);
            gl::Disable(gl::BLEND);
            gl::BindBuffer(gl::ARRAY_BUFFER, 0);
        }
        draw_calls
    }

    /// Le o framebuffer em RGB, linhas de cima para baixo.
    pub fn read_pixels(&self, w: i32, h: i32) -> Vec<u8> {
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        unsafe {
            gl::PixelStorei(gl::PACK_ALIGNMENT, 1);
            gl::ReadPixels(0, 0, w, h, gl::RGBA, gl::UNSIGNED_BYTE, rgba.as_mut_ptr() as *mut _);
        }
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        for y in (0..h).rev() {
            for x in 0..w {
                let o = ((y * w + x) * 4) as usize;
                rgb.extend_from_slice(&rgba[o..o + 3]);
            }
        }
        rgb
    }
}

impl Drop for Renderer {
    fn drop(&mut self) {
        self.clear_scene();
        unsafe { gl::DeleteProgram(self.program) };
    }
}

/// Textura RGBA com mipmaps e repeticao (lados potencia de 2).
pub(crate) unsafe fn create_texture(width: u32, height: u32, rgba: &[u8]) -> GLuint {
    let mut tex = 0;
    gl::GenTextures(1, &mut tex);
    gl::BindTexture(gl::TEXTURE_2D, tex);
    gl::TexImage2D(
        gl::TEXTURE_2D,
        0,
        gl::RGBA as GLint,
        width as GLsizei,
        height as GLsizei,
        0,
        gl::RGBA,
        gl::UNSIGNED_BYTE,
        rgba.as_ptr() as *const _,
    );
    gl::GenerateMipmap(gl::TEXTURE_2D);
    gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::LINEAR_MIPMAP_LINEAR as GLint);
    gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::LINEAR as GLint);
    gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_S, gl::REPEAT as GLint);
    gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_WRAP_T, gl::REPEAT as GLint);
    tex
}

/// Ponto do mundo em pixels a partir do centro da tela (x direita, y baixo).
pub fn project(camera: &Camera, viewport: (i32, i32), opt: &RenderOptions, p: [f32; 3]) -> Option<[f32; 2]> {
    let v = math::transform_point(&view_projection(camera, viewport, opt), p);
    (v[3] > 0.0).then(|| [v[0] / v[3] * viewport.0 as f32 / 2.0, -v[1] / v[3] * viewport.1 as f32 / 2.0])
}

pub(crate) unsafe fn build_program(flavor: GlFlavor, vertex: &str, fragment: &str) -> Result<GLuint, String> {
    let vs = compile(flavor, gl::VERTEX_SHADER, vertex)?;
    let fs = compile(flavor, gl::FRAGMENT_SHADER, fragment)?;
    let program = gl::CreateProgram();
    gl::AttachShader(program, vs);
    gl::AttachShader(program, fs);
    // Atributo 0 fixo na posicao (recomendado em GL de desktop).
    let n = CString::new("a_pos").unwrap();
    gl::BindAttribLocation(program, 0, n.as_ptr());
    gl::LinkProgram(program);
    let mut ok = 0;
    gl::GetProgramiv(program, gl::LINK_STATUS, &mut ok);
    if ok == 0 {
        return Err(format!("link do shader falhou: {}", program_log(program)));
    }
    gl::DeleteShader(vs);
    gl::DeleteShader(fs);
    Ok(program)
}

pub(crate) unsafe fn attribute(program: GLuint, name: &str) -> GLuint {
    let c = CString::new(name).unwrap();
    gl::GetAttribLocation(program, c.as_ptr()) as GLuint
}

pub(crate) unsafe fn uniform(program: GLuint, name: &str) -> GLint {
    let c = CString::new(name).unwrap();
    gl::GetUniformLocation(program, c.as_ptr())
}

unsafe fn compile(flavor: GlFlavor, kind: GLenum, body: &str) -> Result<GLuint, String> {
    let header = match flavor {
        GlFlavor::Es2 => "#version 100\nprecision mediump float;\n",
        // GLSL 1.20 nao conhece qualificadores de precisao; o corpo nao usa nenhum.
        GlFlavor::Desktop => "#version 120\n",
    };
    let src = CString::new(format!("{header}{body}")).unwrap();
    let sh = gl::CreateShader(kind);
    gl::ShaderSource(sh, 1, &src.as_ptr(), std::ptr::null());
    gl::CompileShader(sh);
    let mut ok = 0;
    gl::GetShaderiv(sh, gl::COMPILE_STATUS, &mut ok);
    if ok == 0 {
        let mut len = 0;
        gl::GetShaderiv(sh, gl::INFO_LOG_LENGTH, &mut len);
        let mut buf = vec![0u8; len.max(1) as usize];
        gl::GetShaderInfoLog(sh, len, std::ptr::null_mut(), buf.as_mut_ptr() as *mut _);
        return Err(format!("shader nao compilou: {}", String::from_utf8_lossy(&buf)));
    }
    Ok(sh)
}

unsafe fn program_log(p: GLuint) -> String {
    let mut len = 0;
    gl::GetProgramiv(p, gl::INFO_LOG_LENGTH, &mut len);
    let mut buf = vec![0u8; len.max(1) as usize];
    gl::GetProgramInfoLog(p, len, std::ptr::null_mut(), buf.as_mut_ptr() as *mut _);
    String::from_utf8_lossy(&buf).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0x40a090: a 640x480, x = X * 256 / (8 + profundidade); com zoom 16, 4096 / (128 + p).
    #[test]
    fn projection_matches_the_exe() {
        let cam = Camera { pos: [0.0; 3], yaw: 0.0, pitch: 0.0 };
        let at = |opt: &RenderOptions| project(&cam, (640, 480), opt, [50.0, 100.0, 20.0]).unwrap();
        let near = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.01;
        let mut o = RenderOptions::default();
        assert!(near(at(&o), [50.0 * 256.0 / 108.0, 20.0 * 256.0 / 108.0]), "{:?}", at(&o));
        o.zoom = 16.0;
        assert!(near(at(&o), [50.0 * 4096.0 / 228.0, 20.0 * 4096.0 / 228.0]), "{:?}", at(&o));
        // Arma: o mesmo f/K com o dobro do recuo.
        o = RenderOptions { hand: true, ..Default::default() };
        assert!(near(at(&o), [50.0 * 512.0 / 116.0, 20.0 * 512.0 / 116.0]), "{:?}", at(&o));
    }

    #[test]
    fn mirror_reflects_across_the_floor() {
        let cam = Camera { pos: [0.0; 3], yaw: 0.0, pitch: 0.0 };
        let o = RenderOptions { mirror: Some(50.0), ..Default::default() };
        let plain = RenderOptions::default();
        let a = project(&cam, (640, 480), &o, [10.0, 100.0, 30.0]).unwrap();
        let b = project(&cam, (640, 480), &plain, [10.0, 100.0, 70.0]).unwrap();
        assert!((a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.01);
    }
}
