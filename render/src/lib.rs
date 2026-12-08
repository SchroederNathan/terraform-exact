//! Terraform Exact's render hooks: implement exact_game_render::Hooks stages here.

/// The reflected shader registry of render/shaders.
pub mod shaders {
    include!(concat!(env!("OUT_DIR"), "/shaders.rs"));
}

/// The game's passes; every stage defaults to drawing nothing.
#[derive(Default)]
pub struct Passes;
impl exact_game_render::Hooks for Passes {}
