//! Quadrados com textura: efeitos no mundo, painel e telas 2D.

use crate::camera::Camera;
use crate::math::{self, Mat4};
use crate::render::{attribute, build_program, uniform, view_projection, GlFlavor, RenderOptions};
use crate::scene::Vertex;
use gl::types::*;
use mortyr_formats::{Bmp8, HalArchive, HalDir};
use std::io::{Read, Seek};

const VERTEX_SHADER: &str = r#"
attribute vec3 a_pos;
attribute vec2 a_uv;
attribute vec4 a_color;
uniform mat4 u_mvp;
varying vec2 v_uv;
varying vec4 v_color;
void main() {
    v_uv = a_uv;
    v_color = a_color;
    gl_Position = u_mvp * vec4(a_pos, 1.0);
}
"#;

const FRAGMENT_SHADER: &str = r#"
uniform sampler2D u_tex;
varying vec2 v_uv;
varying vec4 v_color;
void main() {
    gl_FragColor = texture2D(u_tex, v_uv) * v_color;
}
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blend {
    /// (ONE, ONE), como o jogo mistura efeitos e painel.
    Additive,
    Alpha,
}

/// Textura criada por [`SpriteRenderer::add`]; 0 = branca.
pub type Texture = usize;

pub struct SpriteRenderer {
    program: GLuint,
    a_pos: GLuint,
    a_uv: GLuint,
    a_color: GLuint,
    u_mvp: GLint,
    u_tex: GLint,
    vbo: GLuint,
    textures: Vec<(GLuint, [f32; 2])>,
}

impl SpriteRenderer {
    pub fn new(flavor: GlFlavor) -> Result<Self, String> {
        let mut r = unsafe {
            let p = build_program(flavor, VERTEX_SHADER, FRAGMENT_SHADER)?;
            let mut vbo = 0;
            gl::GenBuffers(1, &mut vbo);
            SpriteRenderer {
                program: p,
                a_pos: attribute(p, "a_pos"),
                a_uv: attribute(p, "a_uv"),
                a_color: attribute(p, "a_color"),
                u_mvp: uniform(p, "u_mvp"),
                u_tex: uniform(p, "u_tex"),
                vbo,
                textures: Vec::new(),
            }
        };
        r.add(1, 1, &[255; 4]);
        Ok(r)
    }

    /// Sem mipmaps e sem repeticao, para aceitar qualquer tamanho em ES 2.0.
    pub fn add(&mut self, width: u32, height: u32, rgba: &[u8]) -> Texture {
        let mut tex = 0;
        unsafe {
            gl::GenTextures(1, &mut tex);
            gl::BindTexture(gl::TEXTURE_2D, tex);
            let (w, h) = (width as GLsizei, height as GLsizei);
            let data = rgba.as_ptr() as *const _;
            gl::TexImage2D(gl::TEXTURE_2D, 0, gl::RGBA as GLint, w, h, 0, gl::RGBA, gl::UNSIGNED_BYTE, data);
            for (k, v) in [
                (gl::TEXTURE_MIN_FILTER, gl::LINEAR),
                (gl::TEXTURE_MAG_FILTER, gl::LINEAR),
                (gl::TEXTURE_WRAP_S, gl::CLAMP_TO_EDGE),
                (gl::TEXTURE_WRAP_T, gl::CLAMP_TO_EDGE),
            ] {
                gl::TexParameteri(gl::TEXTURE_2D, k, v as GLint);
            }
        }
        self.textures.push((tex, [width as f32, height as f32]));
        self.textures.len() - 1
    }

    /// Filtro "nearest" (fontes em atlas: o linear mistura com a celula vizinha).
    pub fn set_nearest(&self, t: Texture) {
        let Some(&(tex, _)) = self.textures.get(t) else { return };
        unsafe {
            gl::BindTexture(gl::TEXTURE_2D, tex);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MIN_FILTER, gl::NEAREST as GLint);
            gl::TexParameteri(gl::TEXTURE_2D, gl::TEXTURE_MAG_FILTER, gl::NEAREST as GLint);
        }
    }

    /// Troca a imagem de uma textura do mesmo tamanho (quadros de video).
    pub fn update(&mut self, t: Texture, rgba: &[u8]) {
        let Some(&(tex, [w, h])) = self.textures.get(t) else { return };
        if rgba.len() < (w * h * 4.0) as usize {
            return;
        }
        unsafe {
            gl::BindTexture(gl::TEXTURE_2D, tex);
            let data = rgba.as_ptr() as *const _;
            gl::TexSubImage2D(gl::TEXTURE_2D, 0, 0, 0, w as GLsizei, h as GLsizei, gl::RGBA, gl::UNSIGNED_BYTE, data);
        }
    }

    /// Le um BMP de 8 bits do pacote; `None` se ele nao existe.
    pub fn load<R: Read + Seek>(
        &mut self,
        hal: &mut HalArchive<R>,
        dir: HalDir,
        name: &str,
    ) -> Result<Option<Texture>, String> {
        let Some(e) = hal.find_in(dir, name).cloned() else { return Ok(None) };
        let data = hal.read(&e).map_err(|e| e.to_string())?;
        let bmp = Bmp8::parse(&data).map_err(|e| format!("{name}: {e}"))?;
        let rgba: Vec<u8> = bmp.to_rgb(None).chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect();
        Ok(Some(self.add(bmp.width, bmp.height, &rgba)))
    }

    /// Descarta a textura mais nova (telas que abrem e fecham).
    pub fn pop(&mut self) {
        if self.textures.len() > 1 {
            if let Some((t, _)) = self.textures.pop() {
                unsafe { gl::DeleteTextures(1, &t) };
            }
        }
    }

    pub fn size(&self, t: Texture) -> [f32; 2] {
        self.textures.get(t).map_or([1.0; 2], |t| t.1)
    }

    /// Desenha no mundo, com teste de profundidade e sem escrever nela.
    pub fn draw_world(&self, camera: &Camera, viewport: (i32, i32), opt: &RenderOptions, t: Texture, b: Blend, v: &[Vertex]) {
        self.draw(&view_projection(camera, viewport, opt), true, t, b, v);
    }

    /// Desenha em pixels, com (0, 0) no canto superior esquerdo.
    pub fn draw_screen(&self, viewport: (i32, i32), t: Texture, b: Blend, v: &[Vertex]) {
        let mut m = math::identity();
        m[0] = 2.0 / viewport.0.max(1) as f32;
        m[5] = -2.0 / viewport.1.max(1) as f32;
        (m[12], m[13]) = (-1.0, 1.0);
        self.draw(&m, false, t, b, v);
    }

    fn draw(&self, mvp: &Mat4, depth: bool, t: Texture, b: Blend, v: &[Vertex]) {
        if v.is_empty() {
            return;
        }
        let stride = std::mem::size_of::<Vertex>() as GLsizei;
        unsafe {
            gl::UseProgram(self.program);
            if depth {
                gl::Enable(gl::DEPTH_TEST);
                gl::DepthFunc(gl::LEQUAL);
            } else {
                gl::Disable(gl::DEPTH_TEST);
            }
            gl::DepthMask(gl::FALSE);
            gl::Disable(gl::CULL_FACE);
            gl::Enable(gl::BLEND);
            match b {
                Blend::Additive => gl::BlendFunc(gl::ONE, gl::ONE),
                Blend::Alpha => gl::BlendFunc(gl::SRC_ALPHA, gl::ONE_MINUS_SRC_ALPHA),
            }
            gl::UniformMatrix4fv(self.u_mvp, 1, gl::FALSE, mvp.as_ptr());
            gl::ActiveTexture(gl::TEXTURE0);
            gl::Uniform1i(self.u_tex, 0);
            gl::BindTexture(gl::TEXTURE_2D, self.textures.get(t).map_or(0, |t| t.0));
            gl::BindBuffer(gl::ARRAY_BUFFER, self.vbo);
            let size = std::mem::size_of_val(v) as GLsizeiptr;
            gl::BufferData(gl::ARRAY_BUFFER, size, v.as_ptr() as *const _, gl::STREAM_DRAW);
            for a in [self.a_pos, self.a_uv, self.a_color] {
                gl::EnableVertexAttribArray(a);
            }
            gl::VertexAttribPointer(self.a_pos, 3, gl::FLOAT, gl::FALSE, stride, std::ptr::null());
            gl::VertexAttribPointer(self.a_uv, 2, gl::FLOAT, gl::FALSE, stride, 12 as *const _);
            gl::VertexAttribPointer(self.a_color, 4, gl::UNSIGNED_BYTE, gl::TRUE, stride, 20 as *const _);
            gl::DrawArrays(gl::TRIANGLES, 0, v.len() as GLsizei);
            for a in [self.a_pos, self.a_uv, self.a_color] {
                gl::DisableVertexAttribArray(a);
            }
            gl::BindBuffer(gl::ARRAY_BUFFER, 0);
            gl::DepthMask(gl::TRUE);
            gl::Disable(gl::BLEND);
            gl::Enable(gl::DEPTH_TEST);
        }
    }
}

impl Drop for SpriteRenderer {
    fn drop(&mut self) {
        unsafe {
            for (t, _) in &self.textures {
                gl::DeleteTextures(1, t);
            }
            gl::DeleteBuffers(1, &self.vbo);
            gl::DeleteProgram(self.program);
        }
    }
}

/// Quadrado de centro `c` e meios lados `u` e `v`; `uv` = x0, y0, x1, y1.
pub fn quad(out: &mut Vec<Vertex>, c: [f32; 3], u: [f32; 3], v: [f32; 3], uv: [f32; 4], color: [u8; 4]) {
    let at = |a: f32, b: f32| Vertex {
        pos: std::array::from_fn(|k| c[k] + u[k] * a + v[k] * b),
        uv: [if a < 0.0 { uv[0] } else { uv[2] }, if b < 0.0 { uv[1] } else { uv[3] }],
        color,
    };
    let (a, b, c, d) = (at(-1.0, -1.0), at(1.0, -1.0), at(1.0, 1.0), at(-1.0, 1.0));
    out.extend([a, b, c, a, c, d]);
}

/// Retangulo da tela: canto, tamanho e UV.
pub fn rect(out: &mut Vec<Vertex>, x: f32, y: f32, w: f32, h: f32, uv: [f32; 4], color: [u8; 4]) {
    quad(out, [x + w / 2.0, y + h / 2.0, 0.0], [w / 2.0, 0.0, 0.0], [0.0, h / 2.0, 0.0], uv, color);
}
