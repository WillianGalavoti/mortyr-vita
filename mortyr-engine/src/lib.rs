//! Motor do port do Mortyr: camera, montagem da cena e renderizador
//! OpenGL ES 2.0 (o mesmo codigo deve rodar no PS Vita via vitaGL).
//!
//! Nao contem dados do jogo; tudo vem do MAIN.HAL do jogador.

pub mod actors;
pub mod camera;
pub mod effects;
pub mod entities;
pub mod game;
pub mod hud;
pub mod math;
pub mod mixer;
pub mod model;
pub mod movers;
pub mod player;
pub mod render;
pub mod scene;
pub mod sprite;
pub mod text;
pub mod weather;
pub mod zoom;

pub use actors::ActorModels;
pub use camera::Camera;
pub use effects::Effects;
pub use game::{Game, GameEvent, GameInput};
pub use hud::{Crosshair, GameFont, Hud, MessageLog};
pub use mixer::{Clip, Mixer};
pub use movers::{Mover, MoverEvent, MoverSound, Movers};
pub use model::{ModelInstance, ModelRenderer};
pub use player::{CollisionWorld, Player, PlayerInput};
pub use render::{DynLight, GlFlavor, Fog, FogVolume, Pass, RenderOptions, Renderer, Sight, MAX_LIGHTS, MAX_VOLUMES};
pub use scene::LevelScene;
pub use sprite::SpriteRenderer;
pub use text::TextRenderer;
pub use weather::Weather;
pub use zoom::{Zoom, ZoomMode};
