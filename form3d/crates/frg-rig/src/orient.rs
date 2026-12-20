use glam::{Mat3, Quat, Vec3};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RollMode {
    Auto,
    WorldUp,
    Plane,
}

#[derive(Clone, Copy, PartialEq)]
enum Hint {
    Arm,
    Leg,
    Other,
}

fn hint(name: &str) -> Hint {
    let n = name.to_lowercase();
    let arm = ["arm", "hand", "shoulder", "thumb", "index", "middle", "ring", "little", "wing", "clavicle"];
    let leg = ["leg", "foot", "toe", "hock", "stifle"];
    if leg.iter().any(|k| n.contains(k)) {
        Hint::Leg
    } else if arm.iter().any(|k| n.contains(k)) {
        Hint::Arm
    } else {
        Hint::Other
    }
}

fn perp(n: Vec3, y: Vec3) -> Option<Vec3> {
    (n - y * n.dot(y)).try_normalize()
}

pub fn world_rotations(pos: &[Vec3], parent: &[Option<usize>], names: &[String], mode: RollMode) -> Vec<Quat> {
    let n = pos.len();
    let mut first_child: Vec<Option<usize>> = vec![None; n];
    for (i, p) in parent.iter().enumerate() {
        if let Some(p) = p {
            first_child[*p].get_or_insert(i);
        }
    }
    let mut dir: Vec<Option<Vec3>> = vec![None; n];
    for i in 0..n {
        if let Some(c) = first_child[i] {
            dir[i] = (pos[c] - pos[i]).try_normalize();
        }
    }
    let order = topo(parent);
    for &i in &order {
        if dir[i].is_none() {
            dir[i] = parent[i].and_then(|p| dir[p]).or(Some(Vec3::Y));
        }
    }
    let mut normal: Vec<Option<Vec3>> = vec![None; n];
    let mut out = vec![Quat::IDENTITY; n];
    for &i in &order {
        let y = dir[i].unwrap_or(Vec3::Y);
        let h = hint(&names[i]);
        let limb = h != Hint::Other;
        let use_plane = match mode {
            RollMode::WorldUp => false,
            RollMode::Plane => true,
            RollMode::Auto => limb,
        };
        let mut x = None;
        if use_plane {
            if let (Some(p), Some(c)) = (parent[i], first_child[i]) {
                let a = pos[i] - pos[p];
                let b = pos[c] - pos[i];
                let cr = a.cross(b);
                if cr.length() > 0.03 * a.length() * b.length() && a.length() > 1e-6 {
                    normal[i] = Some(cr.normalize());
                }
            }
            if normal[i].is_none() {
                normal[i] = parent[i].and_then(|p| normal[p]);
            }
            x = normal[i].and_then(|nv| perp(nv, y));
            if x.is_none() && limb {
                let fallback = if h == Hint::Arm { Vec3::Y } else { Vec3::X };
                x = perp(fallback, y);
            }
        }
        let lateral = Vec3::Y.cross(y);
        let x = x.or_else(|| if lateral.length() > 0.3 { perp(lateral, y) } else { None }).or_else(|| perp(Vec3::X, y)).unwrap_or(Vec3::X);
        let z = x.cross(y).normalize();
        out[i] = Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize();
    }
    out
}

pub fn topo(parent: &[Option<usize>]) -> Vec<usize> {
    let n = parent.len();
    let mut done = vec![false; n];
    let mut order = Vec::with_capacity(n);
    for start in 0..n {
        let mut chain = Vec::new();
        let mut at = Some(start);
        while let Some(i) = at {
            if done[i] || chain.len() > n {
                break;
            }
            chain.push(i);
            at = parent[i];
        }
        for i in chain.into_iter().rev() {
            if !done[i] {
                done[i] = true;
                order.push(i);
            }
        }
    }
    order
}
