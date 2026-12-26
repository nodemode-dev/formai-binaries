use crate::Picture;

const TILE: u32 = 64;
const WIDEST: u32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Remembers the last picture and tells which rectangles of the next differ.
#[derive(Default)]
pub struct Changes {
    last: Picture,
}

impl Changes {
    pub fn new() -> Self {
        Self::default()
    }

    /// Forgets the last picture, so that all of the next one is new.
    pub fn forget(&mut self) {
        self.last = Picture::default();
    }

    /// The changed rectangles, at most 512 pixels on a side, none overlapping.
    /// `next` becomes the last picture and gets the old one's memory.
    pub fn take(&mut self, next: &mut Picture) -> Vec<Rect> {
        let same_size = self.last.width == next.width && self.last.height == next.height;
        let mut runs: Vec<Rect> = Vec::new();
        let mut above: Vec<usize> = Vec::new();
        for y in (0..next.height).step_by(TILE as usize) {
            let height = TILE.min(next.height - y);
            let mut current: Vec<usize> = Vec::new();
            let mut x = 0;
            while x < next.width {
                let start = x;
                while x < next.width && x - start < TILE * WIDEST {
                    let tile = Rect { x, y, width: TILE.min(next.width - x), height };
                    if same_size && !self.differs(next, tile) {
                        break;
                    }
                    x += TILE;
                }
                if x == start {
                    x += TILE;
                    continue;
                }
                let width = x.min(next.width) - start;
                let grown = above.iter().copied().find(|at| {
                    let run = runs[*at];
                    run.x == start && run.width == width && run.height + height <= TILE * WIDEST
                });
                match grown {
                    Some(at) => {
                        runs[at].height += height;
                        current.push(at);
                    }
                    None => {
                        runs.push(Rect { x: start, y, width, height });
                        current.push(runs.len() - 1);
                    }
                }
            }
            above = current;
        }
        std::mem::swap(&mut self.last, next);
        runs
    }

    /// The picture [`Changes::take`] looked at last.
    pub fn last(&self) -> &Picture {
        &self.last
    }

    fn differs(&self, next: &Picture, tile: Rect) -> bool {
        (0..tile.height).any(|y| self.last.row(tile, y) != next.row(tile, y))
    }
}
