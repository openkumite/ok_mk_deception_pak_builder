//! Additional files on the USA DVD, outside MKDA.PAK. Decode the player's
//! recordings locally. Absent source files never trigger substitute assets.
mod msl;
mod sofdec;

use anyhow::{Context, Result, ensure};
use ok_converter_common::{disc::Iso, io::DiscFile};
use ok_pak_common::builder::{Job, Vfs};

pub fn sounds(track: &dyn DiscFile, job: &Job, out: &dyn Vfs) -> Result<()> {
    let mut iso = Iso::open(track)?;
    if let Some((lba, len)) = iso.find("SNDSPS2/MSLASSET.MS2") {
        (job.log)("[media] Reading the announcer, combat effects and stereo music");
        msl::convert(&mut iso, lba, len, out)?;
    }
    Ok(())
}

pub fn movies(track: &dyn DiscFile, job: &Job, out: &dyn Vfs) -> Result<()> {
    let mut iso = Iso::open(track)?;
    for movie in ["LOGOW", "OPENINGW", "TITLEW", "QUADW"] {
        if let Some((lba, len)) = iso.find(&format!("MOVIEPS2/{movie}.SFD")) {
            (job.log)(&format!("[media] Reading {movie}.SFD"));
            sofdec::convert(&mut iso, lba, len, movie, out).with_context(|| format!("{movie}.SFD"))?;
        }
    }
    Ok(())
}

#[derive(Default)]
struct History(i32, i32);
impl History {
    fn push(&mut self, x: i32) -> i16 {
        self.1 = self.0;
        self.0 = x.clamp(-32768, 32767);
        self.0 as i16
    }
}

fn wave(rate: u32, channels: u16, samples: &[i16]) -> Result<Vec<u8>> {
    ensure!(
        (8000..=96000).contains(&rate)
            && (1..=2).contains(&channels)
            && !samples.is_empty()
            && samples.len().is_multiple_of(channels as usize),
        "invalid PCM"
    );
    let bytes = u32::try_from(samples.len() * 2)?;
    let mut wav = Vec::with_capacity(bytes as usize + 44);
    wav.extend(b"RIFF");
    wav.extend((36 + bytes).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0");
    wav.extend(channels.to_le_bytes());
    wav.extend(rate.to_le_bytes());
    wav.extend((rate * u32::from(channels) * 2).to_le_bytes());
    wav.extend((channels * 2).to_le_bytes());
    wav.extend(16u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(bytes.to_le_bytes());
    wav.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    Ok(wav)
}
