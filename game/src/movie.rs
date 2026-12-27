//! The original widescreen SFD pictures, decoded in display order. One GOP
//! chunk at a time, with the same decoder retained across chunk boundaries.
use filmcraft_mpeg2v::{Decoder, Picture, access_units};
use kumite_sdk::{self as sdk, Draw};
use std::{collections::VecDeque, ops::Range};

const TEXTURE: u32 = 2;
pub const TITLE: &str = "TITLEW";
pub const LOGO: &str = "LOGOW";
pub const ATTRACT: &str = "QUADW";

pub struct Movie {
    pub name: &'static str,
    decoder: Decoder,
    chunk: u32,
    bytes: Vec<u8>,
    units: VecDeque<Range<usize>>,
    pending: VecDeque<Picture>,
    ended: bool,
    ticks: u64,
    displayed: u64,
    rate: (u32, u32),
    frame: Option<Picture>,
    rgba: Vec<u8>,
}

impl Movie {
    pub fn open(name: &'static str) -> Option<Box<Self>> {
        let mut movie = Box::new(Self {
            name,
            decoder: Decoder::new(),
            chunk: 0,
            bytes: vec![],
            units: VecDeque::new(),
            pending: VecDeque::new(),
            ended: false,
            ticks: 0,
            displayed: 0,
            rate: (30, 1),
            frame: None,
            rgba: Vec::new(),
        });
        movie.advance().then_some(movie)
    }
    pub fn next(&self) -> Option<Box<Self>> {
        Self::open(match self.name {
            LOGO => "OPENINGW",
            "OPENINGW" | ATTRACT => TITLE,
            _ => return None,
        })
    }
    fn picture(&mut self) -> Option<Picture> {
        loop {
            if let Some(p) = self.pending.pop_front() {
                return Some(p);
            }
            if self.ended {
                return None;
            }
            if let Some(range) = self.units.pop_front() {
                self.pending.extend(self.decoder.decode(&self.bytes[range], 0).ok()?);
                if let Some(rate) = self.decoder.sequence()?.frame_rate {
                    if rate.1 == 0 || rate.1 > 1001 || rate.0 > 60 * rate.1 {
                        return None;
                    }
                    self.rate = rate;
                }
                continue;
            }
            let path = format!("movie/{}/{}.m2v", self.name, self.chunk);
            if let Ok(bytes) = crate::read(&path) {
                self.chunk += 1;
                self.units = access_units(&bytes).into();
                if self.units.is_empty() {
                    return None;
                }
                self.bytes = bytes;
            } else {
                self.pending.extend(self.decoder.flush());
                self.ended = true;
            }
        }
    }

    pub fn advance(&mut self) -> bool {
        let (n, d) = self.rate;
        let wanted = self.ticks * u64::from(n) / (60 * u64::from(d)) + 1;
        self.ticks += 1;
        while self.displayed < wanted {
            let Some(p) = self.picture() else { return false };
            if (p.width, p.height, p.chroma_width(), p.chroma_height()) != (640, 448, 320, 224) {
                return false;
            }
            self.displayed += 1;
            self.frame = Some(p);
        }
        true
    }

    pub fn draw(&mut self, [w, h]: [f32; 2]) {
        if let Some(p) = self.frame.take() {
            // The disc uses limited-range 4:2:0 video. Use the PS2 frame's
            // display aspect, independent of the encoded pixel aspect.
            self.rgba.resize(640 * 448 * 4, 255);
            for (y, row) in self.rgba.as_chunks_mut::<{ 640 * 4 }>().0.iter_mut().enumerate() {
                for (x, px) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                    let c = y / 2 * 320 + x / 2;
                    let l = 298 * (i32::from(p.y[y * 640 + x]) - 16);
                    let u = i32::from(p.cb[c]) - 128;
                    let v = i32::from(p.cr[c]) - 128;
                    let sample = |x: i32| ((x + 128) >> 8).clamp(0, 255) as u8;
                    px.copy_from_slice(&[sample(l + 409 * v), sample(l - 100 * u - 208 * v), sample(l + 516 * u), 255]);
                }
            }
            sdk::texture(TEXTURE, [640, 448], true, &self.rgba);
        }
        let x = w.min(h * 16. / 9.);
        let y = x * 9. / 16.;
        sdk::scene::show(None);
        sdk::draw(vec![
            Draw::Rect { at: [0., 0., w, h], round: 0., color: [0, 0, 0, 255] },
            Draw::Image {
                texture: TEXTURE,
                at: [(w - x) * 0.5, (h - y) * 0.5, x, y],
                from: [0., 0., 1., 1.],
                tint: [255; 4],
            },
        ]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::Result;
    use std::{fs::File, io::BufReader};

    #[test]
    fn decode_all_disc_movies_in_display_order() -> Result<()> {
        let Some(path) = std::env::var_os("OK_MKD_PAK") else { return Ok(()) };
        let mut pak = kumite_pak::Pak::open(BufReader::new(File::open(path)?))?;
        sdk::set_handler(move |call| match call {
            sdk::Call::FileSize(path) => postcard::to_allocvec(&pak.size(path)?).ok(),
            sdk::Call::FileRead { path, from, len } => pak.read_part(path, from, len).ok(),
            _ => None,
        });
        for (name, frames, rate) in [
            (LOGO, 152, (30, 1)),
            (TITLE, 900, (30000, 1001)),
            (ATTRACT, 900, (30000, 1001)),
            ("OPENINGW", 9184, (30, 1)),
        ] {
            let mut movie = Movie::open(name).unwrap_or_else(|| panic!("missing movie {name}"));
            while movie.advance() {}
            assert_eq!(movie.displayed, frames, "{name}");
            assert_eq!(movie.rate, rate, "{name}");
            assert_eq!(movie.decoder.errors(), 0, "{name}");
            let size = sdk::file_size(&format!("assets/movie/{name}/audio.wav")).unwrap();
            let audio_ticks = (size - 44) / 3200;
            assert!(movie.ticks.abs_diff(audio_ticks) < 8, "{name} length");
        }
        Ok(())
    }
}
