use std::collections::BTreeMap;

use serde::Deserialize;

use crate::pack::FORMAT;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Body,
    Head,
    Skull,
    Skeleton,
    Jaw,
    Eye,
    Hand,
    Foot,
}

impl Category {
    pub const ALL: [Category; 8] = [Category::Body, Category::Head, Category::Hand, Category::Foot, Category::Eye, Category::Jaw, Category::Skull, Category::Skeleton];

    pub fn as_str(self) -> &'static str {
        match self {
            Category::Body => "body",
            Category::Head => "head",
            Category::Skull => "skull",
            Category::Skeleton => "skeleton",
            Category::Jaw => "jaw",
            Category::Eye => "eye",
            Category::Hand => "hand",
            Category::Foot => "foot",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    Realistic,
    Stylized,
    Primitive,
    Planar,
}

impl Style {
    pub fn as_str(self) -> &'static str {
        match self {
            Style::Realistic => "realistic",
            Style::Stylized => "stylized",
            Style::Primitive => "primitive",
            Style::Planar => "planar",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sex {
    Female,
    Male,
}

/// One row of the pack's `index.json`. Paths are relative to the pack's folder; counts are summed over the parts,
/// `faces` and `vertices` on the cage and `detail_*` at the finest level; lengths are metres.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub category: Category,
    pub style: Style,
    pub sex: Option<Sex>,
    pub description: String,
    pub authors: Vec<String>,
    pub file: String,
    pub glb: String,
    pub obj: String,
    pub thumbnail: String,
    pub height: f32,
    pub min: [f32; 3],
    pub max: [f32; 3],
    pub parts: usize,
    pub levels: u32,
    pub vertices: usize,
    pub faces: usize,
    pub detail_vertices: usize,
    pub detail_faces: usize,
    pub keys: Vec<String>,
    /// Whom a body or head depicts: `adult`.
    pub depicts: Option<String>,
    /// The shape keys that depict someone else, by name: `child` on the two kid keys of the generic head. Such a head
    /// stands on its own; an app does not join it to a body.
    #[serde(default)]
    pub key_depicts: BTreeMap<String, String>,
    pub joints: usize,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Index {
    pub format: u32,
    pub version: String,
    /// The id of the entry an app starts a new character from.
    pub default: String,
    pub entries: Vec<Entry>,
}

impl Index {
    /// Reads the pack's `index.json`.
    pub fn from_bytes(bytes: &[u8]) -> Result<Index, String> {
        let index: Index = serde_json::from_slice(bytes).map_err(|e| format!("the base mesh index does not read: {e}"))?;
        if index.format != FORMAT {
            return Err(format!("the base mesh index is format {}, this reader knows {FORMAT}", index.format));
        }
        if index.entry(&index.default).is_none() {
            return Err(format!("the base mesh index has no entry {}", index.default));
        }
        Ok(index)
    }

    pub fn entry(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// The entries that match every filter given, in the pack's order.
    pub fn find(&self, category: Option<Category>, style: Option<Style>, sex: Option<Sex>) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(move |e| category.is_none_or(|c| e.category == c) && style.is_none_or(|s| e.style == s) && sex.is_none_or(|s| e.sex == Some(s)))
    }

    /// The bodies with joints, which can be rigged and are the default character bases.
    pub fn characters(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| e.category == Category::Body && e.joints > 0)
    }
}
