//! Small drawn things (letters, icons, outlines) packed into the layers of an array texture.
//!
//! The pixels are also kept on the processor side, so that the texture can grow. A layer is only cleared when nothing
//! in it has been used in the frame being recorded, so what a frame refers to is always there.

use std::hash::Hash;
use std::ops::Range;

use rustc_hash::FxHashMap;

/// Empty pixels around every entry, so that scaled drawing does not pick up its neighbours.
const PAD: u32 = 1;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    pub layer: u16,
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
    /// Where the top left corner goes, from the pen position.
    pub left: i16,
    pub top: i16,
}

impl Entry {
    /// An entry with nothing to draw, such as a space.
    pub(crate) const EMPTY: Self = Self {
        layer: u16::MAX,
        x: 0,
        y: 0,
        w: 0,
        h: 0,
        left: 0,
        top: 0,
    };
}

/// Pixels to keep, `width * height` of them row by row.
pub(crate) struct Bitmap {
    pub width: u32,
    pub height: u32,
    /// Where the top left corner goes, from the pen position.
    pub left: i32,
    pub top: i32,
    pub pixels: Vec<u8>,
}

/// The texture on the graphics card, and how many layers it has.
#[derive(Debug)]
struct Texture {
    texture: wgpu::Texture,
    layers: u32,
}

/// An entry that was looked up lately, by the number that stands for its key. Zero stands for none.
#[derive(Clone, Copy, Debug)]
struct Recent {
    short: u64,
    entry: Entry,
}

impl Recent {
    const NONE: Self = Self {
        short: 0,
        entry: Entry::EMPTY,
    };
}

/// Where there is room: a layer, and a position in it.
struct Place {
    layer: usize,
    x: u32,
    y: u32,
}

#[derive(Debug)]
struct Shelf {
    y: u32,
    h: u32,
    x: u32,
}

#[derive(Debug)]
struct Layer<K> {
    pixels: Vec<u8>,
    shelves: Vec<Shelf>,
    next_y: u32,
    used: u64,
    keys: Vec<K>,
    /// Rows that the texture does not have yet.
    dirty: Option<Range<u32>>,
}

/// Places for the last letters looked up, so that most are found without hashing.
const RECENT: usize = 1 << 11;

#[derive(Debug)]
pub(crate) struct Atlas<K> {
    size: u32,
    bytes_per_pixel: u32,
    format: wgpu::TextureFormat,
    /// Above this many layers, old layers are reused before new ones are added.
    soft_max: usize,
    hard_max: usize,
    layers: Vec<Layer<K>>,
    entries: FxHashMap<K, Entry>,
    frame: u64,
    texture: Option<Texture>,
    recent: Box<[Recent; RECENT]>,
}

impl<K: Copy + Eq + Hash> Atlas<K> {
    pub(crate) fn new(
        size: u32,
        format: wgpu::TextureFormat,
        soft_max: usize,
        hard_max: usize,
    ) -> Self {
        let bytes_per_pixel = format
            .block_copy_size(None)
            .expect("an uncompressed format");
        Self {
            size,
            bytes_per_pixel,
            format,
            soft_max,
            hard_max: hard_max.max(2),
            layers: Vec::new(),
            entries: FxHashMap::default(),
            frame: 0,
            texture: None,
            recent: vec![Recent::NONE; RECENT]
                .into_boxed_slice()
                .try_into()
                .expect("as many as there are places"),
        }
    }

    pub(crate) fn begin_frame(&mut self) {
        self.frame += 1;
    }

    pub(crate) fn layers(&self) -> usize {
        self.layers.len()
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    /// The largest entry, in either direction.
    pub(crate) fn max_entry(&self) -> u32 {
        self.size - 2 * PAD
    }

    pub(crate) fn get(&mut self, key: &K) -> Option<Entry> {
        let entry = *self.entries.get(key)?;
        if let Some(layer) = self.layers.get_mut(entry.layer as usize) {
            layer.used = self.frame;
        }
        Some(entry)
    }

    /// [`Atlas::get`] for a key that the number `short` (never zero) stands for, much faster when it was asked for
    /// lately.
    #[inline]
    pub(crate) fn get_recent(&mut self, short: u64, key: &K) -> Option<Entry> {
        let slot = (short.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> (64 - 11)) as usize;
        let Recent { short: held, entry } = self.recent[slot];
        if held == short {
            if let Some(layer) = self.layers.get_mut(entry.layer as usize) {
                layer.used = self.frame;
            }
            return Some(entry);
        }
        let entry = self.get(key)?;
        self.recent[slot] = Recent { short, entry };
        Some(entry)
    }

    pub(crate) fn insert_empty(&mut self, key: K) -> Entry {
        self.entries.insert(key, Entry::EMPTY);
        Entry::EMPTY
    }

    /// Stores a bitmap. `None` only if it can never fit.
    pub(crate) fn insert(&mut self, key: K, bitmap: &Bitmap) -> Option<Entry> {
        let (w, h) = (bitmap.width, bitmap.height);
        if w == 0 || h == 0 {
            return Some(self.insert_empty(key));
        }
        if w > self.max_entry() || h > self.max_entry() {
            return None;
        }
        let Place { layer: index, x, y } = self.place(w + 2 * PAD, h + 2 * PAD)?;
        let (x, y) = (x + PAD, y + PAD);
        let (size, bytes_per_pixel) = (self.size, self.bytes_per_pixel);
        let layer = &mut self.layers[index];
        let row = (w * bytes_per_pixel) as usize;
        for (i, src) in bitmap.pixels.chunks_exact(row).take(h as usize).enumerate() {
            let at = (((y + i as u32) * size + x) * bytes_per_pixel) as usize;
            layer.pixels[at..at + row].copy_from_slice(src);
        }
        let (y0, y1) = (y - PAD, y + h + PAD);
        layer.dirty = Some(match &layer.dirty {
            Some(dirty) => dirty.start.min(y0)..dirty.end.max(y1),
            None => y0..y1,
        });
        layer.used = self.frame;
        layer.keys.push(key);
        let entry = Entry {
            layer: index as u16,
            x: x as u16,
            y: y as u16,
            w: w as u16,
            h: h as u16,
            left: bitmap.left as i16,
            top: bitmap.top as i16,
        };
        self.entries.insert(key, entry);
        Some(entry)
    }

    fn place(&mut self, w: u32, h: u32) -> Option<Place> {
        let size = self.size;
        if let Some(found) = self
            .layers
            .iter_mut()
            .enumerate()
            .find_map(|(index, layer)| {
                place_in(layer, size, w, h).map(|(x, y)| Place { layer: index, x, y })
            })
        {
            return Some(found);
        }
        let oldest = self
            .layers
            .iter()
            .enumerate()
            .filter(|(_, layer)| layer.used < self.frame)
            .min_by_key(|(_, layer)| layer.used)
            .map(|(i, _)| i);
        let i = match oldest {
            Some(i) if self.layers.len() >= self.soft_max => self.clear(i),
            _ if self.layers.len() < self.hard_max => {
                self.layers.push(Layer {
                    pixels: vec![0; (size * size * self.bytes_per_pixel) as usize],
                    shelves: Vec::new(),
                    next_y: 0,
                    used: self.frame,
                    keys: Vec::new(),
                    dirty: None,
                });
                self.layers.len() - 1
            }
            Some(i) => self.clear(i),
            None => return None,
        };
        place_in(&mut self.layers[i], size, w, h).map(|(x, y)| Place { layer: i, x, y })
    }

    fn clear(&mut self, i: usize) -> usize {
        self.recent.fill(Recent::NONE);
        let layer = &mut self.layers[i];
        for key in layer.keys.drain(..) {
            self.entries.remove(&key);
        }
        layer.pixels.fill(0);
        layer.shelves.clear();
        layer.next_y = 0;
        layer.used = self.frame;
        layer.dirty = Some(0..self.size);
        i
    }

    /// Brings the texture up to date. True if it is a new one, so that bindings have to be made again.
    pub(crate) fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> bool {
        // Two layers at least: some drivers cannot show a single layer as an array.
        let want = (self.layers.len() as u32).max(2);
        let fresh = !matches!(&self.texture, Some(held) if held.layers >= want);
        if fresh {
            self.texture = None;
            for layer in &mut self.layers {
                layer.dirty = Some(0..self.size);
            }
        }
        let held = self.texture.get_or_insert_with(|| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("atlas"),
                size: wgpu::Extent3d {
                    width: self.size,
                    height: self.size,
                    depth_or_array_layers: want,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            Texture {
                texture,
                layers: want,
            }
        });
        for (i, layer) in self.layers.iter_mut().enumerate() {
            let Some(Range { start: y0, end: y1 }) = layer.dirty.take() else {
                continue;
            };
            let stride = self.size * self.bytes_per_pixel;
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &held.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: y0,
                        z: i as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &layer.pixels[(y0 * stride) as usize..(y1 * stride) as usize],
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: Some(y1 - y0),
                },
                wgpu::Extent3d {
                    width: self.size,
                    height: y1 - y0,
                    depth_or_array_layers: 1,
                },
            );
        }
        fresh
    }

    pub(crate) fn view(&self) -> Option<wgpu::TextureView> {
        self.texture.as_ref().map(|held| {
            held.texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            })
        })
    }
}

/// Shelf packing: rows of entries of about the same height.
fn place_in<K>(layer: &mut Layer<K>, size: u32, w: u32, h: u32) -> Option<(u32, u32)> {
    let best = layer
        .shelves
        .iter_mut()
        .filter(|s| s.h >= h && s.h <= h + h / 4 + 2 && s.x + w <= size)
        .min_by_key(|s| s.h);
    if let Some(s) = best {
        let at = (s.x, s.y);
        s.x += w;
        return Some(at);
    }
    // Rounded up, so that entries a pixel taller or shorter share a row.
    let tall = h.next_multiple_of(4).min(size);
    if layer.next_y + tall <= size {
        let y = layer.next_y;
        layer.next_y += tall;
        layer.shelves.push(Shelf { y, h: tall, x: w });
        return Some((0, y));
    }
    // Out of rows: any row that is tall enough.
    let s = layer
        .shelves
        .iter_mut()
        .filter(|s| s.h >= h && s.x + w <= size)
        .min_by_key(|s| s.h)?;
    let at = (s.x, s.y);
    s.x += w;
    Some(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(side: u32) -> Bitmap {
        sized(side, side)
    }

    fn sized(width: u32, height: u32) -> Bitmap {
        Bitmap {
            width,
            height,
            left: 0,
            top: 0,
            pixels: vec![255; (width * height) as usize],
        }
    }

    fn atlas() -> Atlas<u32> {
        Atlas::new(64, wgpu::TextureFormat::R8Unorm, 2, 8)
    }

    #[test]
    fn a_frame_never_loses_what_it_uses() {
        let mut a = atlas();
        a.begin_frame();
        let px = square(30);
        // Four fit in a layer, so this needs many more layers than the soft limit.
        for k in 0..20 {
            assert!(a.insert(k, &px).is_some());
        }
        for k in 0..20 {
            assert!(a.get(&k).is_some());
        }
        assert_eq!(a.layers(), 5);
    }

    #[test]
    fn old_layers_are_reused() {
        let mut a = atlas();
        let px = square(30);
        for k in 0..100 {
            a.begin_frame();
            assert!(a.insert(k, &px).is_some());
        }
        assert_eq!(a.layers(), 2);
        assert!(a.len() <= 8);
        assert!(a.get(&99).is_some());
        assert!(a.get(&0).is_none());
    }

    #[test]
    fn too_large_is_refused() {
        let mut a = atlas();
        assert!(a.insert(1, &sized(63, 2)).is_none());
        assert!(a.insert(2, &square(62)).is_some());
    }
}
