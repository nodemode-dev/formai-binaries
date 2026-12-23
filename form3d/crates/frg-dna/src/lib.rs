//! A reader and writer for DNA files (the character rig format of Epic Games' MetaHuman), for bring-your-own
//! MetaHuman: files the user chooses, behind a warning the user accepts each time. Written from the format as
//! Epic's MIT-licensed OpenRigLogic describes it; no MetaHuman data is included, fetched or pointed to. Bytes and
//! values in and out; no I/O.

#![forbid(unsafe_code)]

mod archive;
mod dna;
mod layers;

pub use dna::{export_neutral, Accepted, Dna, Frame, RawLayer, EXPORT_WARNING, WARNING};
pub use layers::{AnimatedMaps, Behavior, BlendShapeChannels, BlendShapeTarget, ConditionalTable, Controls, Definition, Descriptor, DescriptorExt, JointGroup, Joints, LodMapping, Mesh, PsdMatrix, SkinWeights, Vectors};
