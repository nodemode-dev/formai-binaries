use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    #[default]
    None,
    Markers,
    Skeleton,
    Bound,
}

impl Stage {
    pub fn as_str(self) -> &'static str {
        match self {
            Stage::None => "none",
            Stage::Markers => "markers",
            Stage::Skeleton => "skeleton",
            Stage::Bound => "bound",
        }
    }

    pub fn parse(text: &str) -> Stage {
        match text {
            "markers" => Stage::Markers,
            "skeleton" => Stage::Skeleton,
            "bound" => Stage::Bound,
            _ => Stage::None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateKind {
    Humanoid,
    Quadruped,
    Bird,
    Multileg,
    Tentacle,
    Prop,
    Mechanical,
}

impl TemplateKind {
    pub const ALL: [TemplateKind; 7] = [
        TemplateKind::Humanoid,
        TemplateKind::Quadruped,
        TemplateKind::Bird,
        TemplateKind::Multileg,
        TemplateKind::Tentacle,
        TemplateKind::Prop,
        TemplateKind::Mechanical,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            TemplateKind::Humanoid => "humanoid",
            TemplateKind::Quadruped => "quadruped",
            TemplateKind::Bird => "bird",
            TemplateKind::Multileg => "multileg",
            TemplateKind::Tentacle => "tentacle",
            TemplateKind::Prop => "prop",
            TemplateKind::Mechanical => "mechanical",
        }
    }

    pub fn parse(text: &str) -> Option<TemplateKind> {
        TemplateKind::ALL.into_iter().find(|k| k.as_str() == text)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Template {
    pub kind: TemplateKind,
    pub fingers: u8,
    pub spine: u8,
    pub neck: u8,
    pub tail: u8,
    pub face: bool,
    pub digitigrade: bool,
    pub legs: u8,
    pub segments: u8,
    pub ears: bool,
    pub jaw: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Center,
    Left,
    Right,
}

impl Side {
    pub fn as_str(self) -> &'static str {
        match self {
            Side::Center => "center",
            Side::Left => "left",
            Side::Right => "right",
        }
    }

    pub fn parse(text: &str) -> Side {
        match text {
            "left" => Side::Left,
            "right" => Side::Right,
            _ => Side::Center,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Guess,
    User,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Marker {
    pub id: String,
    pub label: String,
    pub side: Side,
    pub mirror: Option<String>,
    pub required: bool,
    pub position: Option<[f32; 3]>,
    pub source: Source,
    pub skip: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rig {
    pub template: Option<Template>,
    pub markers: Vec<Marker>,
    pub stage: Stage,
    pub provisional_skin: bool,
}

impl Rig {
    pub fn marker(&self, id: &str) -> Option<&Marker> {
        self.markers.iter().find(|m| m.id == id)
    }

    pub fn position(&self, id: &str) -> Option<[f32; 3]> {
        self.marker(id).and_then(|m| m.position)
    }

    pub fn state(&self) -> Value {
        let template = self.template.map(|t| json!({"kind": t.kind.as_str(), "fingers": t.fingers, "spine": t.spine, "neck": t.neck, "tail": t.tail, "face": t.face, "digitigrade": t.digitigrade, "legs": t.legs, "segments": t.segments, "ears": t.ears, "jaw": t.jaw}));
        let markers: Vec<Value> = self
            .markers
            .iter()
            .map(|m| {
                json!({
                    "id": m.id,
                    "label": m.label,
                    "side": m.side.as_str(),
                    "mirror": m.mirror,
                    "required": m.required,
                    "position": m.position,
                    "source": if m.source == Source::User { "user" } else { "guess" },
                    "skip": m.skip,
                })
            })
            .collect();
        json!({"template": template, "stage": self.stage.as_str(), "markers": markers, "provisional_skin": self.provisional_skin})
    }

    pub fn from_state(value: &Value) -> Rig {
        let mut rig = Rig::default();
        if let Some(t) = value.get("template").filter(|t| t.is_object()) {
            if let Some(kind) = t.get("kind").and_then(Value::as_str).and_then(TemplateKind::parse) {
                let n = |key: &str, fallback: u64| t.get(key).and_then(Value::as_u64).unwrap_or(fallback).min(255) as u8;
                let b = |key: &str| t.get(key).and_then(Value::as_bool).unwrap_or(false);
                rig.template = Some(Template {
                    kind,
                    fingers: n("fingers", 0),
                    spine: n("spine", 3),
                    neck: n("neck", 1),
                    tail: n("tail", 0),
                    face: b("face"),
                    digitigrade: t.get("digitigrade").and_then(Value::as_bool).unwrap_or(kind == TemplateKind::Quadruped),
                    legs: n("legs", 0),
                    segments: n("segments", 0),
                    ears: b("ears"),
                    jaw: b("jaw"),
                });
            }
        }
        if let Some(list) = value.get("markers").and_then(Value::as_array) {
            for m in list {
                let Some(id) = m.get("id").and_then(Value::as_str) else { continue };
                let position = m.get("position").and_then(Value::as_array).and_then(|p| {
                    let v: Vec<f32> = p.iter().filter_map(|x| x.as_f64()).map(|x| x as f32).collect();
                    (v.len() == 3 && v.iter().all(|x| x.is_finite())).then(|| [v[0], v[1], v[2]])
                });
                rig.markers.push(Marker {
                    id: id.to_string(),
                    label: m.get("label").and_then(Value::as_str).unwrap_or(id).to_string(),
                    side: Side::parse(m.get("side").and_then(Value::as_str).unwrap_or("center")),
                    mirror: m.get("mirror").and_then(Value::as_str).map(str::to_string),
                    required: m.get("required").and_then(Value::as_bool).unwrap_or(false),
                    position,
                    source: if m.get("source").and_then(Value::as_str) == Some("user") { Source::User } else { Source::Guess },
                    skip: m.get("skip").and_then(Value::as_bool).unwrap_or(false),
                });
            }
        }
        rig.stage = Stage::parse(value.get("stage").and_then(Value::as_str).unwrap_or("none"));
        rig.provisional_skin = value.get("provisional_skin").and_then(Value::as_bool).unwrap_or(false);
        rig
    }
}
