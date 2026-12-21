//! Exports of a form3d character as bytes: rigged GLB with full and reduced skin palettes, sparse morph targets,
//! materials from look records and the mouth. No I/O: every writer returns the file's bytes.

#![forbid(unsafe_code)]

pub mod alembic;
pub mod anim;
pub mod character;
pub mod curves;
pub mod game;
pub mod glb;
pub mod hair;
pub mod mouth;
pub mod png;
pub mod rigged;
pub mod surface;
pub mod text;

pub use alembic::{alembic, alembic_groom, GroomUnits, GROOM_VERSION};
pub use curves::{Curve, Curves};
pub use anim::{animation, sample_clip, ClipFrames};
pub use character::{rigid, Character, Joint, Part};
pub use game::{game, game_character, GameJoint, GameMap, GameTable};
pub use hair::{add_hair, card_texture, curves_from_fibres, curves_from_guides, lock_cards};
pub use mouth::{add_mouth, add_mouth_morphs, mouth_surfaces, MouthSurfaces};
pub use rigged::{rigged, GlbOptions, Palette};
pub use surface::{Surface, Texture};
pub use text::{csv, mtl, obj, ObjMesh};
