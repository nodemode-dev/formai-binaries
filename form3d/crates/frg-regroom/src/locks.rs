use crate::flow::Shell;
use crate::mesh::find;
use crate::space::Space;

const SHALLOW: f32 = 0.045;
const END_ON: f32 = 0.16;

/// The lock of every point of the shell: the outside is flooded from its ridges down to its grooves, and two locks
/// become one when the groove between them is shallow or when they only meet end to end.
pub(crate) fn locks(shell: &Shell, space: &Space) -> (Vec<u32>, usize) {
    let n = shell.len();
    let (x, xy) = (space.dims[0] as isize, (space.dims[0] * space.dims[1]) as isize);
    let mut order: Vec<u32> = (0..n as u32).collect();
    order.sort_by(|a, b| shell.relief[*a as usize].total_cmp(&shell.relief[*b as usize]).then(a.cmp(b)));
    let mut of = vec![u32::MAX; n];
    let mut parent: Vec<u32> = Vec::new();
    let mut ridge: Vec<f32> = Vec::new();
    let mut size: Vec<u32> = Vec::new();
    for i in order {
        let i = i as usize;
        let c = shell.at[i] as isize;
        let mut best: Option<(u32, usize)> = None;
        let mut met: Vec<(u32, usize)> = Vec::new();
        for dz in -1..=1isize {
            for dy in -1..=1isize {
                for dx in -1..=1isize {
                    let j = shell.node[(c + dz * xy + dy * x + dx) as usize];
                    if j == u32::MAX || of[j as usize] == u32::MAX || shell.normal[i].dot(shell.normal[j as usize]) < 0.0 {
                        continue;
                    }
                    let l = find(&mut parent, of[j as usize]);
                    if !met.iter().any(|m| m.0 == l) {
                        met.push((l, j as usize));
                    }
                    if best.is_none_or(|b| shell.relief[j as usize] < shell.relief[b.1]) {
                        best = Some((l, j as usize));
                    }
                }
            }
        }
        let Some((home, _)) = best else {
            of[i] = parent.len() as u32;
            parent.push(of[i]);
            ridge.push(shell.relief[i]);
            size.push(1);
            continue;
        };
        of[i] = home;
        size[home as usize] += 1;
        for a in 0..met.len() {
            for b in a + 1..met.len() {
                let (la, lb) = (find(&mut parent, met[a].0), find(&mut parent, met[b].0));
                if la == lb {
                    continue;
                }
                let deep = shell.relief[i] - ridge[la as usize].max(ridge[lb as usize]);
                let across = (shell.place[met[a].1] - shell.place[met[b].1]).normalize_or_zero();
                let along = across.dot(shell.axis[i]).abs() * shell.sure[i].min(1.0);
                let few = size[la as usize].min(size[lb as usize]) < 30;
                if deep < SHALLOW + (END_ON - SHALLOW) * ((along - 0.6) / 0.3).clamp(0.0, 1.0) || few {
                    let (keep, drop) = (la.min(lb), la.max(lb));
                    parent[drop as usize] = keep;
                    ridge[keep as usize] = ridge[keep as usize].min(ridge[drop as usize]);
                    size[keep as usize] += size[drop as usize];
                }
            }
        }
    }
    let mut name = vec![u32::MAX; parent.len()];
    let mut count = 0;
    for l in of.iter_mut() {
        let r = find(&mut parent, *l) as usize;
        if name[r] == u32::MAX {
            name[r] = count;
            count += 1;
        }
        *l = name[r];
    }
    (of, count as usize)
}
