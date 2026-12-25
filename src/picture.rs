//! Pictures in memory, and places in them.

/// A rectangle. Its right and bottom edge do not belong to it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Area {
    pub fn new(left: i32, top: i32, width: i32, height: i32) -> Area {
        Area {
            left,
            top,
            right: left + width,
            bottom: top + height,
        }
    }

    /// The area between two corners, whichever of them is which.
    pub fn between(a: (i32, i32), b: (i32, i32)) -> Area {
        Area {
            left: a.0.min(b.0),
            top: a.1.min(b.1),
            right: a.0.max(b.0),
            bottom: a.1.max(b.1),
        }
    }

    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }

    pub fn center(&self) -> (i32, i32) {
        ((self.left + self.right) / 2, (self.top + self.bottom) / 2)
    }

    pub fn contains(&self, (x, y): (i32, i32)) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }

    pub fn shift(&self, x: i32, y: i32) -> Area {
        Area {
            left: self.left + x,
            top: self.top + y,
            right: self.right + x,
            bottom: self.bottom + y,
        }
    }

    /// The part that both have. Its size is not positive if there is none.
    pub fn cut_to(&self, other: Area) -> Area {
        Area {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }

    /// The smallest area that holds both.
    pub fn join(&self, other: Area) -> Area {
        Area {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }

    /// How far a point is away from the area, or 0 if it is inside.
    pub fn distance(&self, (x, y): (i32, i32)) -> f32 {
        let dx = (self.left - x).max(x - self.right + 1).max(0) as f32;
        let dy = (self.top - y).max(y - self.bottom + 1).max(0) as f32;
        dx.hypot(dy)
    }
}

/// Every dot is blue, green, red and a byte without meaning, the way Windows likes it.
#[derive(Clone, PartialEq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub dots: Vec<[u8; 4]>,
}

impl Picture {
    pub fn new(width: usize, height: usize, dots: Vec<[u8; 4]>) -> Picture {
        assert!(width > 0 && height > 0 && dots.len() == width * height);
        Picture {
            width,
            height,
            dots,
        }
    }

    pub fn area(&self) -> Area {
        Area::new(0, 0, self.width as i32, self.height as i32)
    }

    pub fn row(&self, y: usize) -> &[[u8; 4]] {
        &self.dots[y * self.width..][..self.width]
    }

    /// Copies a part of it, which has to be inside.
    pub fn cut(&self, area: Area) -> Picture {
        let (left, right) = (area.left as usize, area.right as usize);
        let rows = area.top as usize..area.bottom as usize;
        let dots: Vec<_> = rows
            .flat_map(|y| &self.row(y)[left..right])
            .copied()
            .collect();
        Picture::new(right - left, area.height() as usize, dots)
    }

    /// Turns it by a quarter, so that the top is on the left.
    pub fn turn_left(&self) -> Picture {
        let mut dots = Vec::with_capacity(self.dots.len());
        for x in (0..self.width).rev() {
            dots.extend((0..self.height).map(|y| self.row(y)[x]));
        }
        Picture::new(self.height, self.width, dots)
    }

    /// Changes the size. When it gets smaller, every new dot is the average of the old ones.
    pub fn scale(&self, width: usize, height: usize) -> Picture {
        let across = weights(self.width, width);
        let down = weights(self.height, height);
        // First every row, then every column.
        let mut rows = Vec::with_capacity(width * self.height);
        for y in 0..self.height {
            let row = self.row(y);
            rows.extend(across.iter().map(|(first, weights)| {
                let mut sum = [0.0f32; 4];
                for (dot, weight) in row[*first..].iter().zip(weights) {
                    for (sum, value) in sum.iter_mut().zip(dot) {
                        *sum += *value as f32 * weight;
                    }
                }
                sum
            }));
        }
        let mut dots = Vec::with_capacity(width * height);
        for (first, weights) in &down {
            for x in 0..width {
                let mut sum = [0.5f32; 4];
                for (i, weight) in weights.iter().enumerate() {
                    let dot = rows[(first + i) * width + x];
                    for (sum, value) in sum.iter_mut().zip(dot) {
                        *sum += value * weight;
                    }
                }
                dots.push(sum.map(|value| value as u8));
            }
        }
        Picture::new(width, height, dots)
    }
}

/// For every new dot: the first old dot it is made of, and how much each one counts.
fn weights(old: usize, new: usize) -> Vec<(usize, Vec<f32>)> {
    let step = old as f32 / new as f32;
    let reach = step.max(1.0);
    (0..new)
        .map(|i| {
            let center = (i as f32 + 0.5) * step - 0.5;
            let first = (center - reach).ceil().max(0.0) as usize;
            let last = ((center + reach).floor() as usize).min(old - 1);
            let weight = |j: usize| (1.0 - (j as f32 - center).abs() / reach).max(0.0);
            let mut weights: Vec<f32> = (first..=last).map(weight).collect();
            let sum: f32 = weights.iter().sum();
            weights.iter_mut().for_each(|weight| *weight /= sum);
            (first, weights)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbered(width: usize, height: usize) -> Picture {
        let dots = (0..width * height).map(|i| [i as u8; 4]).collect();
        Picture::new(width, height, dots)
    }

    fn first_bytes(picture: &Picture) -> Vec<u8> {
        picture.dots.iter().map(|dot| dot[0]).collect()
    }

    #[test]
    fn cutting_and_turning() {
        let picture = numbered(3, 2);
        let part = picture.cut(Area::new(1, 0, 2, 2));
        assert_eq!(first_bytes(&part), [1, 2, 4, 5]);
        let turned = picture.turn_left();
        assert_eq!((turned.width, turned.height), (2, 3));
        assert_eq!(first_bytes(&turned), [2, 5, 1, 4, 0, 3]);
    }

    #[test]
    fn scaling_keeps_the_brightness() {
        let picture = Picture::new(4, 1, [0, 0, 200, 200].map(|v| [v; 4]).to_vec());
        assert_eq!(first_bytes(&picture.scale(4, 1)), [0, 0, 200, 200]);
        let half = first_bytes(&picture.scale(2, 1));
        assert!(half[0] < 50 && half[1] > 150, "{half:?}");
        let gray = Picture::new(5, 5, vec![[90; 4]; 25]);
        assert!(gray.scale(13, 3).dots.iter().all(|dot| *dot == [90; 4]));
    }

    #[test]
    fn distances() {
        let area = Area::new(10, 10, 10, 10);
        assert_eq!(area.distance((15, 19)), 0.0);
        assert_eq!(area.distance((15, 20)), 1.0);
        assert_eq!(area.distance((6, 7)), 5.0);
    }
}
