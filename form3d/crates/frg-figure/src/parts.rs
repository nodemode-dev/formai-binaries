use glam::Vec3;
use serde::Serialize;

use crate::joints::match_joints;
use crate::region::{Frame, Region, REGIONS};
use crate::words::{latin, tokens};
use crate::{topo, Alpha, FigMesh, Figure, Picture};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    Body,
    Head,
    Eye,
    Teeth,
    Tongue,
    Lashes,
    Brows,
    Hair,
    Garment,
    Accessory,
    Other,
}

const PARTS: [Part; 11] = [Part::Body, Part::Head, Part::Eye, Part::Teeth, Part::Tongue, Part::Lashes, Part::Brows, Part::Hair, Part::Garment, Part::Accessory, Part::Other];

impl Part {
    pub fn word(self) -> &'static str {
        match self {
            Part::Body => "body",
            Part::Head => "head",
            Part::Eye => "eye",
            Part::Teeth => "teeth",
            Part::Tongue => "tongue",
            Part::Lashes => "lashes",
            Part::Brows => "brows",
            Part::Hair => "hair",
            Part::Garment => "clothes",
            Part::Accessory => "accessory",
            Part::Other => "other",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Guess {
    pub mesh: usize,
    pub part: Part,
    pub sure: f32,
    pub why: String,
}

const STRONG: [(Part, &str); 10] = [
    (Part::Body, "body torso nude körper koerper haut corps peau cuerpo piel corpo pele pelle тело кожа 体 身体 素体 肌 皮肤 身體 皮膚 몸 피부"),
    (Part::Head, "head face kopf gesicht tête tete visage cabeza cara rostro cabeça cabeca viso faccia голова лицо 頭 顔 头 脸 臉 얼굴"),
    (Part::Eye, "eye eyeball iris pupil cornea sclera eyewhite auge augen oeil œil yeux ojo olho occhio occhi глаз глаза tearline tear 目 眼 瞳 白目 眼睛 眼球 눈 눈동자"),
    (Part::Teeth, "teeth tooth gum denture zahn zähne zaehne dent diente dente denti зубы 歯 牙 牙齿 이빨 치아"),
    (Part::Tongue, "tongue zunge langue lengua língua lingua язык 舌 舌头 혀"),
    (Part::Lashes, "lash lashe eyelash eyelashe wimper wimpern cil pestaña pestana cílio cilio ciglia ресницы まつげ まつ毛 睫毛 睫 속눈썹"),
    (Part::Brows, "brow eyebrow braue brauen augenbraue augenbrauen sourcil ceja sobrancelha sopracciglia брови まゆ 眉 眉毛 まゆげ 눈썹"),
    (
        Part::Hair,
        "hair hairstyle hairdo ponytail bang braid beard moustache mustache sideburn stubble wig haar haare bart barbe barba cheveux pelo cabello cabelo capelli волосы борода 髪 前髪 後髪 後ろ髪 髪の毛 头发 頭髮 发 髮 辫子 머리카락 헤어 앞머리",
    ),
    (
        Part::Garment,
        "shirt tshirt tee blouse sweater jumper hoodie jacket coat vest dress gown skirt pant trouser jean legging sock stocking shoe boot sneaker sandal slipper glove scarf hat beret beanie helmet hood belt bra underwear panty pantie boxer bikini swimsuit uniform robe cloak cape cloth clothe clothing garment outfit costume onepiece apron sash sleeve cuff kimono corset overall jumpsuit bodysuit armor armour pantyhose lingerie underpant undershirt cardigan blazer poncho leotard necktie lace hemd hose jacke mantel kleid rock schuh schuhe stiefel socke socken hut mütze muetze gürtel guertel schal handschuh handschuhe kleidung unterwäsche chemise pantalon veste manteau jupe chaussure botte chaussette chapeau ceinture écharpe echarpe gant vêtement vetement camisa camiseta pantalones pantalón chaqueta abrigo vestido falda zapato zapatos bota calcetin calcetín sombrero cinturon cinturón bufanda guante ropa calça calca casaco saia sapato meia chapéu cinto luva roupa camicia pantaloni giacca gonna scarpa scarpe stivali cappello cintura sciarpa guanti vestiti maglia рубашка штаны брюки юбка куртка пальто платье ботинки обувь туфли носки шапка шляпа ремень перчатки одежда шарф 服 衣装 衣 衣服 シャツ ズボン パンツ スカート 靴 ブーツ 靴下 帽子 帽 ベルト 手袋 上着 コート 裤 裤子 裙 裙子 鞋 袜 腰带 手套 外套 衬衫 围巾 옷 셔츠 바지 치마 신발 양말 모자 장갑 코트",
    ),
    (
        Part::Accessory,
        "bag handbag backpack purse buckle hardware zipper glasses glasse sunglasses sunglasse goggle eyeglasses spectacle earring necklace bracelet watch jewel jewelry jewellery pendant brooch headphone headset earphone mask sword weapon gun shield accessory accessorie ornament ribbon hairband headband hairpin hairclip hairtie scrunchie tiara strap chain prop phone brille tasche schmuck kette sac bijou lunette bolso bolsa borsa gafas occhiali óculos oculos joya очки сумка украшение 眼鏡 メガネ アクセサリー リボン 飾り 髪飾り 鞄 バッグ 包 首饰 眼镜 饰品 안경 가방 리본 액세서리",
    ),
];

const WEAK: [(Part, f32, &str); 8] = [
    (Part::Body, 0.55, "skin base figure character human man woman"),
    (Part::Body, 0.8, "arm leg hand foot feet neck finger thumb toe shoulder pelvis hip chest abdomen waist knee elbow wrist ankle thigh calf palm breast back nail"),
    (Part::Head, 0.8, "nose ear chin lip jaw cheek forehead nostril eyelid"),
    (Part::Eye, 0.6, "occlusion highlight"),
    (Part::Teeth, 0.6, "mouth oral mund boca bouche bocca рот 口 口の中 입"),
    (Part::Hair, 0.6, "bun fringe scalp strand lock curl"),
    (Part::Garment, 0.55, "top bottom short suit tie cap heel collar under brief wear tight"),
    (Part::Accessory, 0.55, "ring bow pin button crown horn wing tail band clip stud metal"),
];

fn meaning(word: &str) -> Option<(Part, f32)> {
    let single = word.strip_suffix('s').filter(|w| w.len() > 2).unwrap_or(word);
    let has = |list: &str| list.split(' ').any(|w| w == word || w == single);
    STRONG.iter().find(|(_, l)| has(l)).map(|(p, _)| (*p, 1.0)).or_else(|| WEAK.iter().find(|(_, _, l)| has(l)).map(|(p, s, _)| (*p, *s)))
}

fn foreign(word: &str) -> Option<(Part, f32)> {
    let lists = STRONG.iter().map(|(p, l)| (*p, 1.0, *l)).chain(WEAK.iter().map(|(p, s, l)| (*p, *s, *l)));
    lists
        .flat_map(|(p, s, l)| l.split(' ').filter(|w| w.chars().all(|c| !latin(c))).map(move |w| (p, s, w)))
        .filter(|(_, _, w)| word.contains(w))
        .max_by_key(|(_, _, w)| (w.chars().count(), word.find(w)))
        .map(|(p, s, _)| (p, s))
}

fn read_name(name: &str) -> Option<(Part, f32)> {
    let list = tokens(name);
    let mut found: Vec<(Part, f32, &str)> = Vec::new();
    for t in &list {
        let hit = if t.chars().any(|c| !latin(c)) { foreign(t).or_else(|| meaning(t)) } else { meaning(t) };
        if let Some((p, s)) = hit {
            found.push((p, s, t));
        }
    }
    let has = |w: &str| list.iter().any(|t| t == w);
    if has("hair") && ["band", "tie", "clip", "pin"].iter().any(|w| has(w)) {
        return Some((Part::Accessory, 0.9));
    }
    if found.iter().any(|f| f.0 == Part::Hair && f.1 >= 1.0) && has("crown") {
        return Some((Part::Hair, 1.0));
    }
    let strong = found.iter().rev().find(|f| f.1 >= 1.0).or(found.last())?;
    let rival = found.iter().any(|f| f.0 != strong.0 && f.1 >= 1.0);
    Some((strong.0, if rival { strong.1 * 0.85 } else { strong.1 }))
}

struct Look {
    colour: Option<[f32; 3]>,
    shares: [f32; 7],
    centre: Vec3,
    size: Vec3,
    pieces: usize,
    one_joint: Option<usize>,
}

fn srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

fn mean_colour(figure: &Figure, m: &FigMesh, pictures: &dyn Fn(usize) -> Option<Picture>) -> Option<[f32; 3]> {
    let mat = m.material.map(|i| &figure.materials[i]);
    let base = mat.map_or([1.0; 4], |m| m.base);
    let mut out = [srgb(base[0]), srgb(base[1]), srgb(base[2])];
    if !m.colours.is_empty() {
        let n = m.colours.len() as f32;
        for (k, v) in out.iter_mut().enumerate() {
            *v = srgb(base[k] * m.colours.iter().map(|c| c[k]).sum::<f32>() / n);
        }
    }
    if let Some(t) = mat.and_then(|m| m.base_texture) {
        let pic = pictures(t.image)?;
        let step = (m.uvs.len() / 4000).max(1);
        let (mut sum, mut n) = ([0.0f32; 3], 0.0);
        for uv in m.uvs.iter().step_by(step) {
            let c = pic.at(t.place(*uv));
            (0..3).for_each(|k| sum[k] += c[k] as f32 / 255.0);
            n += 1.0;
        }
        if n == 0.0 {
            return None;
        }
        (0..3).for_each(|k| out[k] *= sum[k] / n);
    }
    Some(out)
}

pub(crate) fn skin_like(c: [f32; 3]) -> bool {
    let (hi, lo) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    if hi < 0.18 || c[0] < hi || c[2] > c[1] + 0.03 {
        return false;
    }
    let chroma = hi - lo;
    let hue = 60.0 * (c[1] - c[2]) / chroma.max(1e-4);
    (0.1..0.7).contains(&(chroma / hi)) && (-4.0..45.0).contains(&hue)
}

fn look(figure: &Figure, frame: &Frame, m: &FigMesh, pictures: &dyn Fn(usize) -> Option<Picture>) -> Option<Look> {
    let (c, s) = m.centre_and_size()?;
    let mut one = None;
    if m.skinned() {
        let step = (m.positions.len() / 3000).max(1);
        let mut all_same = true;
        for v in (0..m.positions.len()).step_by(step) {
            if let Some((j, w)) = m.influences(v).max_by(|a, b| a.1.total_cmp(&b.1)) {
                all_same &= w > 0.98 && *one.get_or_insert(j) == j;
            }
        }
        if !all_same {
            one = None;
        }
    }
    let pieces = if m.triangles.len() < 400_000 { topo::shell(&m.positions, &m.triangles).pieces } else { 0 };
    Some(Look { colour: mean_colour(figure, m, pictures), shares: frame.shares(m), centre: Vec3::from(c), size: Vec3::from(s), pieces, one_joint: one })
}

type Score = Vec<(Part, f32, String)>;

fn by_shape(figure: &Figure, frame: &Frame, m: &FigMesh, l: &Look, alone: bool, headed: bool, out: &mut Score) {
    let t = frame.tall;
    let s = l.size / t;
    let (top, low) = (frame.high(l.centre.y + l.size.y * 0.5), frame.high(l.centre.y - l.size.y * 0.5));
    let share = |r: Region| l.shares[r as usize];
    let skin = l.colour.map(skin_like);
    let widest = s.max_element();
    let mut say = |p: Part, v: f32, w: &str| out.push((p, v, w.to_string()));
    let reach = s.y > 0.6 && low < 0.2 && top > 0.7;
    if alone {
        say(Part::Body, 1.0, "It is the only mesh, so it holds the whole character.");
    }
    if reach && (share(Region::Hand) > 0.02 || top > 0.9) {
        say(Part::Body, if skin == Some(false) && !alone { 0.45 } else { 0.75 }, "It reaches from the head or neck to the feet.");
    } else if share(Region::Hand) > 0.15 && skin == Some(true) {
        say(Part::Body, 0.5, "It is skin and covers the hands.");
    }
    if skin == Some(true) && share(Region::Head) < 0.9 && widest > 0.15 {
        say(Part::Body, 0.15, "It has the colour of skin.");
    }
    let head = share(Region::Head) + share(Region::Neck);
    if head > 0.9 && share(Region::Head) < 0.5 {
        say(Part::Garment, 0.45, "It lies around the neck.");
    } else if head > 0.9 {
        in_head(figure, frame, m, l, skin, headed, &mut say);
    } else if !alone && !reach {
        let (r, v) = REGIONS.iter().map(|r| (*r, share(*r))).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((Region::Torso, 0.0));
        if widest > 0.07 || r == Region::Foot {
            say(Part::Garment, if r == Region::Foot && v > 0.7 { 0.6 } else { 0.45 }, &format!("It lies around the {}.", r.word()));
        }
    }
    let metal = m.material.is_some_and(|i| figure.materials[i].metallic > 0.5 && figure.materials[i].metal_rough_texture.is_none());
    if metal && widest < 0.15 {
        say(Part::Accessory, 0.6, "It is small and made of metal.");
    } else if widest < 0.1 && l.one_joint.is_some() && head < 0.5 {
        say(Part::Accessory, 0.3, "It is small and fixed to one joint.");
    }
}

fn in_head(figure: &Figure, frame: &Frame, m: &FigMesh, l: &Look, skin: Option<bool>, headed: bool, say: &mut dyn FnMut(Part, f32, &str)) {
    let t = frame.tall;
    let s = l.size / t;
    let round = s.min_element() / s.max_element().max(1e-9);
    let held_by_eye = l.one_joint.is_some_and(|j| frame.eye_joints.contains(&Some(j)));
    let near_eye = frame.eyes.map(|e| e.iter().map(|p| (*p - l.centre).length() / t).fold(f32::INFINITY, f32::min));
    if held_by_eye || (round > 0.7 && s.max_element() < 0.06 && near_eye.is_none_or(|d| d < 0.02)) {
        say(Part::Eye, if held_by_eye { 0.9 } else { 0.7 }, if held_by_eye { "An eye joint moves it." } else { "It is a small ball where an eye sits." });
        return;
    }
    if l.pieces == 2 && s.x > 1.6 * s.y && (s.y / s.z.max(1e-9) - 1.0).abs() < 0.4 && s.y < 0.06 && near_eye.is_none_or(|d| d < 0.04) {
        say(Part::Eye, 0.55, "It is a pair of small balls where the eyes sit.");
    }
    let eye_y = frame.eyes.map_or(frame.floor + 0.93 * t, |e| (e[0].y + e[1].y) * 0.5);
    let up = (l.centre.y - eye_y) / t;
    if s.y < 0.035 && s.x < 0.055 && up < -0.02 && up > -0.11 {
        let red = l.colour.is_some_and(|c| c[0] > 1.5 * c[1] && c[0] > 1.5 * c[2]);
        if red || (l.colour.is_none() && s.z > 1.3 * s.x) {
            say(Part::Tongue, 0.65, "It is small, red and inside the mouth.");
        } else {
            say(Part::Teeth, 0.6, "It is a small curved strip inside the mouth.");
        }
        return;
    }
    if s.y < 0.045 && s.x > 0.03 && s.x < 0.16 && s.z < 0.06 {
        let eye_half = 0.012;
        if up > eye_half {
            say(Part::Brows, 0.6, "It is a thin strip above the eyes.");
        } else if up > -0.02 {
            say(Part::Lashes, 0.6, "It is a thin strip along the eyes.");
        }
        return;
    }
    let crown = frame.high(l.centre.y + l.size.y * 0.5);
    let face = m.morphs.len() >= 8 || skin == Some(true) || l.shares[Region::Neck as usize] > 0.1 && l.pieces < 6;
    if s.y > 0.08 && s.x > 0.06 && face && !headed {
        say(Part::Head, 0.6, if m.morphs.len() >= 8 { "It is the head and carries face shapes." } else { "It has the size and colour of a head." });
    }
    if crown > 0.93 && s.max_element() > 0.07 {
        let soft = m.material.is_some_and(|i| figure.materials[i].alpha != Alpha::Solid || figure.materials[i].double_sided);
        let v = 0.3 + if l.pieces > 5 { 0.25 } else { 0.0 } + if soft { 0.15 } else { 0.0 } - if skin == Some(true) && !headed { 0.25 } else { 0.0 };
        say(Part::Hair, v, "It covers the top of the head.");
        if l.one_joint.is_some() && l.pieces <= 3 {
            say(Part::Garment, 0.42, "It is one smooth piece fixed on top of the head, like a hat.");
        }
    } else if s.max_element() > 0.05 {
        say(Part::Hair, 0.2, "It hangs from the head.");
        say(Part::Accessory, 0.2, "It sits on the head.");
    }
}

fn by_tag(tag: &str, out: &mut Score) {
    let say = |p: Part, v: f32| (p, v, format!("The file marks it \"{tag}\"."));
    match tag {
        "body" => out.push(say(Part::Body, 0.9)),
        "head" => out.push(say(Part::Head, 0.9)),
        "eye" => out.push(say(Part::Eye, 0.8)),
        "hairpiece" | "hair" => out.push(say(Part::Hair, 0.8)),
        "worn" => {
            out.push(say(Part::Garment, 0.45));
            out.push(say(Part::Accessory, 0.35));
        }
        "mouth" => {
            out.push(say(Part::Teeth, 0.3));
            out.push(say(Part::Tongue, 0.3));
        }
        _ => {}
    }
}

pub fn guess_parts(figure: &Figure) -> Vec<Guess> {
    guess_parts_with_pictures(figure, &|_| None)
}

pub fn guess_parts_with_pictures(figure: &Figure, pictures: &dyn Fn(usize) -> Option<Picture>) -> Vec<Guess> {
    let joints = match_joints(figure);
    let frame = Frame::of(figure, &joints);
    let alone = figure.meshes.len() == 1;
    let headed = figure.meshes.iter().position(|m| {
        let tall = m.centre_and_size().is_some_and(|(c, s)| frame.high(c[1] - s[1] * 0.5) < 0.2 && frame.high(c[1] + s[1] * 0.5) > 0.9);
        tall && frame.shares(m)[Region::Head as usize] > 0.04
    });
    let mut out: Vec<Guess> = Vec::with_capacity(figure.meshes.len());
    let mut body_score = Vec::new();
    for (i, m) in figure.meshes.iter().enumerate() {
        let mut score: Score = Vec::new();
        let material = m.material.map(|k| &figure.materials[k]);
        let image = material.and_then(|x| x.base_texture).and_then(|t| figure.images.get(t.image)).map_or("", |im| im.name.as_str());
        let sources = [(m.name.as_str(), 1.0), (m.node.as_str(), 0.9), (m.group.as_str(), 0.8), (material.map_or("", |x| x.name.as_str()), 0.8), (image, 0.3)];
        let mut named: Vec<(Part, f32, &str)> = Vec::new();
        for (text, weight) in sources {
            if let Some((part, s)) = read_name(text) {
                match named.iter_mut().find(|n| n.0 == part) {
                    Some(n) => n.1 = n.1.max(s * weight) + 0.05,
                    None => named.push((part, s * weight, text)),
                }
            }
        }
        score.extend(named.into_iter().map(|(p, s, t)| (p, s, format!("It is named \"{t}\"."))));
        if let Some(tag) = &m.tag {
            by_tag(tag, &mut score);
        }
        if let Some(l) = look(figure, &frame, m, pictures) {
            by_shape(figure, &frame, m, &l, alone, headed.is_some_and(|h| h != i), &mut score);
        }
        let mut total: Vec<(Part, f32)> = PARTS.iter().map(|p| (*p, score.iter().filter(|s| s.0 == *p).map(|s| s.1).sum())).collect();
        body_score.push(total[0].1 + 0.3 * total[1].1);
        total.sort_by(|a, b| b.1.total_cmp(&a.1));
        let (part, top, second) = (total[0].0, total[0].1, total[1].1);
        if top < 0.15 {
            out.push(Guess { mesh: i, part: Part::Other, sure: 0.1, why: "Nothing says what it is.".into() });
            continue;
        }
        let sure = (top / (top + 0.7 * second + 0.08) * (0.5 + 0.5 * top.min(1.0))).clamp(0.05, 0.99);
        let mut why: Vec<(f32, &str)> = score.iter().filter(|s| s.0 == part && s.1 > 0.1).map(|s| (s.1, s.2.as_str())).collect();
        why.sort_by(|a, b| b.0.total_cmp(&a.0));
        out.push(Guess { mesh: i, part, sure, why: why.iter().take(2).map(|w| w.1).collect::<Vec<_>>().join(" ") });
    }
    if !out.iter().any(|g| matches!(g.part, Part::Body | Part::Head)) {
        if let Some((i, s)) = body_score.iter().enumerate().filter(|b| *b.1 > 0.4 && out[b.0].sure < 0.6).max_by(|a, b| a.1.total_cmp(b.1)) {
            out[i] = Guess { mesh: i, part: Part::Body, sure: (s * 0.5).min(0.5), why: "No mesh is clearly the body. This one is the closest.".into() };
        }
    }
    out
}
