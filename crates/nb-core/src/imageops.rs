//! The few image steps the figure finder uses, as Recognition Lab's image_ops.py does them
//! (which gives exactly what OpenCV gives): grey levels, opening with a one-line kernel,
//! dilation with a square, and connected components numbered in OpenCV's order.
//! Black-and-white images are `Mask`s: one bool a pixel, row by row.

#[derive(Clone, Debug, PartialEq)]
pub struct Mask {
    pub w: usize,
    pub h: usize,
    pub on: Vec<bool>,
}

impl Mask {
    pub fn new(w: usize, h: usize) -> Mask {
        Mask { w, h, on: vec![false; w * h] }
    }
    pub fn get(&self, x: usize, y: usize) -> bool {
        self.on[y * self.w + x]
    }
    pub fn or(&self, o: &Mask) -> Mask {
        Mask { w: self.w, h: self.h, on: self.on.iter().zip(&o.on).map(|(a, b)| *a || *b).collect() }
    }
    pub fn and(&self, o: &Mask) -> Mask {
        Mask { w: self.w, h: self.h, on: self.on.iter().zip(&o.on).map(|(a, b)| *a && *b).collect() }
    }
    fn transposed(&self) -> Mask {
        let mut t = Mask::new(self.h, self.w);
        for y in 0..self.h {
            for x in 0..self.w {
                t.on[x * self.h + y] = self.on[y * self.w + x];
            }
        }
        t
    }
    /// The part from (x0, y0) to (x1, y1), not included.
    pub fn crop(&self, x0: usize, y0: usize, x1: usize, y1: usize) -> Mask {
        let mut m = Mask::new(x1 - x0, y1 - y0);
        for y in y0..y1 {
            for x in x0..x1 {
                m.on[(y - y0) * m.w + (x - x0)] = self.on[y * self.w + x];
            }
        }
        m
    }
    pub fn count(&self) -> usize {
        self.on.iter().filter(|b| **b).count()
    }
}

/// cv2.cvtColor(rgb, COLOR_RGB2GRAY), OpenCV's rounded 15-bit weights.
pub fn rgb_to_gray(img: &image::RgbImage) -> Vec<u8> {
    img.pixels().map(|p| {
        let [r, g, b] = p.0;
        ((r as u32 * 9798 + g as u32 * 19235 + b as u32 * 3735 + 16384) >> 15) as u8
    }).collect()
}

/// Pillow's convert('L'): ITU-R 601-2 with its rounding.
pub fn pil_gray(img: &image::RgbImage) -> Vec<u8> {
    img.pixels().map(|p| {
        let [r, g, b] = p.0;
        ((r as u32 * 19595 + g as u32 * 38470 + b as u32 * 7471 + 0x8000) >> 16) as u8
    }).collect()
}

/// Pixels darker than `level`.
pub fn ink(gray: &[u8], w: usize, h: usize, level: u8) -> Mask {
    Mask { w, h, on: gray.iter().map(|&g| g < level).collect() }
}

/// Runs of set pixels along each row: (row, first column, column after the last).
fn runs(m: &Mask) -> Vec<(usize, usize, usize)> {
    let mut out = vec![];
    for y in 0..m.h {
        let row = &m.on[y * m.w..(y + 1) * m.w];
        let mut x = 0;
        while x < m.w {
            if row[x] {
                let s = x;
                while x < m.w && row[x] {
                    x += 1;
                }
                out.push((y, s, x));
            } else {
                x += 1;
            }
        }
    }
    out
}

fn open_rows(m: &Mask, length: usize) -> Mask {
    let mut out = Mask::new(m.w, m.h);
    let w = m.w as i64;
    let (before, after) = ((length / 2) as i64, (length - 1 - length / 2) as i64);
    for (y, start, stop) in runs(m) {
        let (start, last) = (start as i64, stop as i64 - 1);
        let low = if start > 0 { start + before } else { 0 };
        let high = if last < w - 1 { last - after } else { w - 1 };
        if low <= high {
            let (a, b) = ((low - after).max(0), (high + before).min(w - 1));
            for x in a..=b {
                out.on[y * m.w + x as usize] = true;
            }
        }
    }
    out
}

/// cv2.morphologyEx(image, MORPH_OPEN, a one-line kernel of `length`), along rows or columns.
pub fn open_line(m: &Mask, length: usize, horizontal: bool) -> Mask {
    if horizontal { open_rows(m, length) } else { open_rows(&m.transposed(), length).transposed() }
}

fn dilate_axis(m: &Mask, size: usize, along_rows: bool) -> Mask {
    let (before, after) = ((size / 2) as i64, (size - 1 - size / 2) as i64);
    let mut out = m.clone();
    let n = if along_rows { m.w } else { m.h } as i64;
    for d in -before..=after {
        if d == 0 || d.abs() >= n {
            continue;
        }
        for y in 0..m.h as i64 {
            for x in 0..m.w as i64 {
                let (sx, sy) = if along_rows { (x + d, y) } else { (x, y + d) };
                if sx < 0 || sy < 0 || sx >= m.w as i64 || sy >= m.h as i64 {
                    continue;
                }
                if m.on[sy as usize * m.w + sx as usize] {
                    out.on[y as usize * m.w + x as usize] = true;
                }
            }
        }
    }
    out
}

/// cv2.dilate(image, a square of ones `size` wide).
pub fn dilate_square(m: &Mask, size: usize) -> Mask {
    dilate_axis(&dilate_axis(m, size, true), size, false)
}

/// A connected component (8-connectivity): OpenCV's stats and its runs.
#[derive(Clone, Debug)]
pub struct Component {
    pub left: usize,
    pub top: usize,
    pub width: usize,
    pub height: usize,
    pub area: usize,
    pub runs: Vec<(usize, usize, usize)>,
}

/// cv2.connectedComponentsWithStats: the components in OpenCV's order (label 1 first).
pub fn components(m: &Mask) -> Vec<Component> {
    let rs = runs(m);
    if rs.is_empty() {
        return vec![];
    }
    let mut parent: Vec<usize> = (0..rs.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    // Runs on neighbouring rows touch (diagonals too) when they overlap widened by one.
    let mut row_start = vec![usize::MAX; m.h + 1];
    for (i, r) in rs.iter().enumerate().rev() {
        row_start[r.0] = i;
    }
    for i in 0..rs.len() {
        let (y, s, e) = rs[i];
        if y == 0 || row_start[y - 1] == usize::MAX {
            continue;
        }
        let mut j = row_start[y - 1];
        while j < rs.len() && rs[j].0 == y - 1 {
            let (_, s2, e2) = rs[j];
            if s2 <= e && s <= e2 {
                let (a, b) = (root(&mut parent, i), root(&mut parent, j));
                if a != b {
                    parent[a.max(b)] = a.min(b);
                }
            }
            j += 1;
        }
    }
    let roots: Vec<usize> = (0..rs.len()).map(|i| root(&mut parent, i)).collect();
    let mut ids: Vec<usize> = roots.clone();
    ids.sort();
    ids.dedup();
    let index_of = |r: usize| ids.binary_search(&r).unwrap();
    // OpenCV numbers components in the order its scan of 2x2 blocks first meets them.
    let mut first_block = vec![i64::MAX; ids.len()];
    for (i, r) in rs.iter().enumerate() {
        let c = index_of(roots[i]);
        let block = (r.0 / 2) as i64 * m.w as i64 + (r.1 / 2) as i64;
        first_block[c] = first_block[c].min(block);
    }
    let mut order: Vec<usize> = (0..ids.len()).collect();
    order.sort_by_key(|&c| first_block[c]);
    let mut comps: Vec<Component> = (0..ids.len()).map(|_| Component { left: m.w, top: m.h, width: 0, height: 0, area: 0, runs: vec![] }).collect();
    let mut right = vec![0usize; ids.len()];
    let mut bottom = vec![0usize; ids.len()];
    for (i, r) in rs.iter().enumerate() {
        let c = index_of(roots[i]);
        let k = &mut comps[c];
        k.left = k.left.min(r.1);
        k.top = k.top.min(r.0);
        right[c] = right[c].max(r.2);
        bottom[c] = bottom[c].max(r.0 + 1);
        k.area += r.2 - r.1;
        k.runs.push(*r);
    }
    for c in 0..ids.len() {
        comps[c].width = right[c] - comps[c].left;
        comps[c].height = bottom[c] - comps[c].top;
    }
    order.into_iter().map(|c| comps[c].clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mask(rows: &[&str]) -> Mask {
        let h = rows.len();
        let w = rows[0].len();
        Mask { w, h, on: rows.iter().flat_map(|r| r.chars().map(|c| c == '#')).collect() }
    }

    #[test]
    fn opening_keeps_long_runs_only() {
        let m = mask(&["#####.##.", ".........", "...######"]);
        let o = open_line(&m, 4, true);
        // An even-length kernel shifts a run by one, as in OpenCV (erosion and dilation share
        // the anchor): worked through image_ops.py's rule by hand.
        assert_eq!(o, mask(&["######...", ".........", "....#####"]));
    }

    #[test]
    fn components_and_their_order() {
        let m = mask(&["#...#", ".#..#", "....."]);
        let c = components(&m);
        assert_eq!(c.len(), 2);
        assert_eq!((c[0].left, c[0].top, c[0].width, c[0].height, c[0].area), (0, 0, 2, 2, 2));
        assert_eq!((c[1].left, c[1].width, c[1].height), (4, 1, 2));
    }
}
