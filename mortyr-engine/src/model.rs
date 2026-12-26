//! Desenho dos modelos MORS em OpenGL ES 2.0.
//!
//! As posicoes de todos os quadros ficam num VBO; cada desenho liga dois
//! quadros a dois atributos e a interpolacao e feita no vertex shader. A
//! colocacao no mundo segue 0x438330. A luz (0x439250) e a cor do LEM mais as
//! lampadas do voxel, por vertice, multiplicada pela textura
//! (docs/04-modelos.md).

use crate::camera::Camera;
use crate::math::{self, Mat4};
use crate::render::{attribute, build_program, create_texture, uniform, front_face, view_projection, GlFlavor, RenderOptions, SceneUniforms, SCENE_VERTEX};
use gl::types::*;
use mortyr_formats::{obb::normal_vector, ObbModel};
use std::f32::consts::TAU;

const VERTEX_SHADER: &str = r#"
attribute vec3 a_pos;
attribute vec3 a_next;
attribute vec3 a_normal;
attribute vec2 a_uv;
uniform mat4 u_mvp;
uniform mat4 u_model;
uniform float u_mix;
uniform vec3 u_color;
// Lampadas em coordenadas do modelo: posicao e fator da distancia (w), cor.
uniform vec4 u_lamp_pos[32];
uniform vec3 u_lamp_color[32];
uniform float u_lamp_count;
varying vec2 v_uv;
varying vec3 v_light;
void main() {
    v_uv = a_uv;
    vec3 light = u_color;
    for (int i = 0; i < 32; i++) {
        if (float(i) >= u_lamp_count) break;
        float d = dot(u_lamp_pos[i].xyz, a_normal);
        if (d > 0.0) light += u_lamp_color[i] * (u_lamp_pos[i].w * (d * 0.9 + 0.1));
    }
    v_light = min(light, vec3(1.0));
    vec4 p = vec4(mix(a_pos, a_next, u_mix), 1.0);
    gl_Position = u_mvp * p;
    scene((u_model * p).xyz, gl_Position.w);
}
"#;

const FRAGMENT_SHADER: &str = r#"
uniform sampler2D u_tex;
uniform float u_use_tex;
uniform vec3 u_tint;        // canais dos oculos
uniform float u_floor;      // luz minima
uniform float u_dim;
varying vec2 v_uv;
varying vec3 v_light;
varying vec3 v_fog;
varying float v_side;
void main() {
    if (v_side < 0.0) discard;
    vec3 t = mix(vec3(0.75), texture2D(u_tex, v_uv).rgb, u_use_tex);
    vec3 light = v_light;
    light = min(max(light, vec3(u_floor)) * u_tint, vec3(1.0));
    gl_FragColor = vec4((t * light + v_fog * min(u_tint, vec3(1.0))) * u_dim, 1.0);
}
"#;

/// O jogo guarda no maximo 32 luzes por voxel (0x443680).
pub const MAX_LAMPS: usize = 32;

/// Lampada que ilumina um objeto: posicao no mundo e cor 0..1.
#[derive(Debug, Clone, Copy)]
pub struct LampLight {
    pub pos: [f32; 3],
    pub color: [f32; 3],
}

/// Um objeto a desenhar.
#[derive(Debug, Clone)]
pub struct ModelInstance {
    /// Indice devolvido por [`ModelRenderer::add`].
    pub model: usize,
    pub skin: usize,
    /// Posicao na animacao, em quadros do arquivo (a parte fracionaria interpola).
    pub frame: f32,
    pub pos: [f32; 3],
    /// Angulo horizontal em 1/1024 de volta; com 0 o +y do modelo e a frente.
    pub angle: f32,
    /// Inclinacao em 1/1024 de volta (segundo angulo de 0x438330).
    pub tilt: f32,
    pub scale: f32,
    /// Luz ambiente 0..1 por canal.
    pub color: [f32; 3],
    pub lamps: Vec<LampLight>,
}

struct GpuModel {
    positions: GLuint,
    uvs: GLuint,
    indices: GLuint,
    index_count: GLsizei,
    verts: usize,
    frames: usize,
    textures: Vec<GLuint>,
}

pub struct ModelRenderer {
    program: GLuint,
    a_pos: GLuint,
    a_next: GLuint,
    a_normal: GLuint,
    a_uv: GLuint,
    shared: SceneUniforms,
    u_mvp: GLint,
    u_model: GLint,
    u_mix: GLint,
    u_tex: GLint,
    u_use_tex: GLint,
    u_color: GLint,
    u_lamp_pos: GLint,
    u_lamp_color: GLint,
    u_lamp_count: GLint,
    models: Vec<GpuModel>,
}

impl ModelRenderer {
    pub fn new(flavor: GlFlavor) -> Result<Self, String> {
        unsafe {
            let p = build_program(flavor, &format!("{SCENE_VERTEX}{VERTEX_SHADER}"), FRAGMENT_SHADER)?;
            Ok(ModelRenderer {
                program: p,
                a_pos: attribute(p, "a_pos"),
                a_next: attribute(p, "a_next"),
                a_normal: attribute(p, "a_normal"),
                a_uv: attribute(p, "a_uv"),
                shared: SceneUniforms::new(p),
                u_mvp: uniform(p, "u_mvp"),
                u_model: uniform(p, "u_model"),
                u_mix: uniform(p, "u_mix"),
                u_tex: uniform(p, "u_tex"),
                u_use_tex: uniform(p, "u_use_tex"),
                u_color: uniform(p, "u_color"),
                u_lamp_pos: uniform(p, "u_lamp_pos"),
                u_lamp_color: uniform(p, "u_lamp_color"),
                u_lamp_count: uniform(p, "u_lamp_count"),
                models: Vec::new(),
            })
        }
    }

    /// Envia um modelo para a GPU e devolve o indice dele.
    pub fn add(&mut self, m: &ObbModel) -> usize {
        let indices: Vec<u16> = m.faces.iter().flatten().copied().collect();
        let verts: Vec<[[f32; 3]; 2]> =
            m.positions.iter().zip(&m.normal_index).map(|(p, n)| [*p, normal_vector(*n)]).collect();
        unsafe {
            let positions = buffer(gl::ARRAY_BUFFER, &verts);
            let uvs = buffer(gl::ARRAY_BUFFER, &m.uvs);
            let ibo = buffer(gl::ELEMENT_ARRAY_BUFFER, &indices);
            gl::BindBuffer(gl::ARRAY_BUFFER, 0);
            gl::BindBuffer(gl::ELEMENT_ARRAY_BUFFER, 0);
            let textures = (0..m.skins)
                .filter_map(|s| m.texture(s))
                .map(|t| create_texture(t.width as u32, t.height as u32, &t.to_rgba()))
                .collect();
            self.models.push(GpuModel {
                positions,
                uvs,
                indices: ibo,
                index_count: indices.len() as GLsizei,
                verts: m.verts_per_frame,
                frames: m.frame_count(),
                textures,
            });
        }
        self.models.len() - 1
    }

    pub fn clear(&mut self) {
        for m in self.models.drain(..) {
            unsafe {
                gl::DeleteBuffers(3, [m.positions, m.uvs, m.indices].as_ptr());
                gl::DeleteTextures(m.textures.len() as GLsizei, m.textures.as_ptr());
            }
        }
    }

    /// Desenha as instancias sobre o que ja esta na tela (com teste de profundidade).
    pub fn draw(&self, camera: &Camera, viewport: (i32, i32), opt: &RenderOptions, list: &[ModelInstance]) {
        let vp = view_projection(camera, viewport, opt);
        unsafe {
            gl::Enable(gl::DEPTH_TEST);
            gl::DepthFunc(gl::LEQUAL);
            gl::DepthMask(gl::TRUE);
            gl::Disable(gl::BLEND);
            if opt.backface_culling {
                gl::Enable(gl::CULL_FACE);
            } else {
                gl::Disable(gl::CULL_FACE);
            }
            gl::CullFace(gl::BACK);
            gl::FrontFace(front_face(opt));
            gl::UseProgram(self.program);
            gl::ActiveTexture(gl::TEXTURE0);
            gl::Uniform1i(self.u_tex, 0);
            self.shared.set(camera, opt, true);
            for a in [self.a_pos, self.a_next, self.a_normal, self.a_uv] {
                gl::EnableVertexAttribArray(a);
            }
            for i in list {
                let Some(m) = self.models.get(i.model) else { continue };
                let whole = i.frame.max(0.0) as usize;
                // Fora do intervalo o jogo desenha o quadro 0; no ultimo nao interpola.
                let (a, mix) = if whole < m.frames { (whole, i.frame.max(0.0).fract()) } else { (0, 0.0) };
                let b = if a + 1 < m.frames { a + 1 } else { a };
                let frame_bytes = m.verts * VERTEX_BYTES;

                let world = world_matrix(i);
                gl::UniformMatrix4fv(self.u_mvp, 1, gl::FALSE, math::mul(&vp, &world).as_ptr());
                gl::UniformMatrix4fv(self.u_model, 1, gl::FALSE, world.as_ptr());
                gl::Uniform1f(self.u_mix, mix);
                gl::Uniform3f(self.u_color, i.color[0], i.color[1], i.color[2]);
                self.set_lamps(i);
                let tex = m.textures.get(i.skin.min(m.textures.len().saturating_sub(1))).copied();
                gl::BindTexture(gl::TEXTURE_2D, tex.unwrap_or(0));
                gl::Uniform1f(self.u_use_tex, if tex.is_some() { 1.0 } else { 0.0 });
                gl::BindBuffer(gl::ARRAY_BUFFER, m.positions);
                gl::VertexAttribPointer(self.a_pos, 3, gl::FLOAT, gl::FALSE, VERTEX_BYTES as GLsizei, (a * frame_bytes) as *const _);
                // Entre dois quadros o jogo usa a normal do primeiro.
                gl::VertexAttribPointer(self.a_normal, 3, gl::FLOAT, gl::FALSE, VERTEX_BYTES as GLsizei, (a * frame_bytes + 12) as *const _);
                gl::VertexAttribPointer(self.a_next, 3, gl::FLOAT, gl::FALSE, VERTEX_BYTES as GLsizei, (b * frame_bytes) as *const _);
                gl::BindBuffer(gl::ARRAY_BUFFER, m.uvs);
                gl::VertexAttribPointer(self.a_uv, 2, gl::FLOAT, gl::FALSE, 0, std::ptr::null());
                gl::BindBuffer(gl::ELEMENT_ARRAY_BUFFER, m.indices);
                gl::DrawElements(gl::TRIANGLES, m.index_count, gl::UNSIGNED_SHORT, std::ptr::null());
            }
            for a in [self.a_pos, self.a_next, self.a_normal, self.a_uv] {
                gl::DisableVertexAttribArray(a);
            }
            gl::BindBuffer(gl::ARRAY_BUFFER, 0);
            gl::BindBuffer(gl::ELEMENT_ARRAY_BUFFER, 0);
        }
    }

    /// Leva as lampadas para o espaco do modelo, com a formula de 0x439250: a
    /// direcao e a distancia sao medidas do centro do objeto, nao do vertice.
    unsafe fn set_lamps(&self, i: &ModelInstance) {
        let m = world_matrix(&ModelInstance { scale: 1.0, pos: [0.0; 3], lamps: Vec::new(), ..*i });
        let (mut pos, mut color) = ([[0f32; 4]; MAX_LAMPS], [[0f32; 3]; MAX_LAMPS]);
        let n = i.lamps.len().min(MAX_LAMPS);
        for (k, l) in i.lamps.iter().take(n).enumerate() {
            let d: [f32; 3] = std::array::from_fn(|a| l.pos[a] - i.pos[a]);
            let len2 = d.iter().map(|v| v * v).sum::<f32>();
            let inv = if len2 > 0.0 { len2.sqrt().recip() } else { 0.0 };
            for c in 0..3 {
                pos[k][c] = (0..3).map(|a| d[a] * inv * m[c * 4 + a]).sum();
            }
            pos[k][3] = 64.0 / (len2 / 512.0 + 2.0);
            color[k] = l.color;
        }
        gl::Uniform1f(self.u_lamp_count, n as f32);
        gl::Uniform4fv(self.u_lamp_pos, MAX_LAMPS as GLsizei, pos.as_ptr() as *const _);
        gl::Uniform3fv(self.u_lamp_color, MAX_LAMPS as GLsizei, color.as_ptr() as *const _);
    }
}

/// Posicao + normal.
const VERTEX_BYTES: usize = 24;

impl Drop for ModelRenderer {
    fn drop(&mut self) {
        self.clear();
        unsafe { gl::DeleteProgram(self.program) };
    }
}

unsafe fn buffer<T>(target: GLenum, data: &[T]) -> GLuint {
    let mut b = 0;
    gl::GenBuffers(1, &mut b);
    gl::BindBuffer(target, b);
    gl::BufferData(target, std::mem::size_of_val(data) as GLsizeiptr, data.as_ptr() as *const _, gl::STATIC_DRAW);
    b
}

/// Modelo -> mundo, pela formula de 0x438330.
pub fn world_matrix(i: &ModelInstance) -> Mat4 {
    let (sa, ca) = (i.angle / 1024.0 * TAU).sin_cos();
    let (sb, cb) = (i.tilt / 1024.0 * TAU).sin_cos();
    let s = i.scale;
    [
        s * ca, -s * sa, 0.0, 0.0, // coluna x
        s * cb * sa, s * cb * ca, -s * sb, 0.0, // coluna y
        s * sb * sa, s * sb * ca, s * cb, 0.0, // coluna z
        i.pos[0], i.pos[1], i.pos[2], 1.0,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_front_follows_game_angle() {
        let mut i = ModelInstance {
            model: 0,
            skin: 0,
            frame: 0.0,
            pos: [10.0, 20.0, 30.0],
            angle: 0.0,
            tilt: 0.0,
            scale: 1.0,
            color: [1.0; 3],
            lamps: Vec::new(),
        };
        let at = |i: &ModelInstance, p| math::transform_point(&world_matrix(i), p);
        assert_eq!(at(&i, [0.0, 1.0, -5.0])[..3], [10.0, 21.0, 25.0]);
        // 256 = um quarto de volta: a frente vira +x, como a camera.
        i.angle = 256.0;
        let p = at(&i, [0.0, 1.0, 0.0]);
        assert!((p[0] - 11.0).abs() < 1e-5 && (p[1] - 20.0).abs() < 1e-5);
    }
}
