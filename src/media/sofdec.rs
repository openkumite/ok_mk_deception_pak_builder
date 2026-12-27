//! USA widescreen Sofdec streams. Preserve the MPEG pictures bit for bit,
//! cutting only before GOP headers, so the VM never holds a whole movie.
use super::{History, wave};
use anyhow::{Context, Result, ensure};
use ok_converter_common::disc::Iso;
use ok_pak_common::builder::Vfs;

fn payload(packet: &[u8]) -> Result<&[u8]> {
    let end = 6 + usize::from(u16::from_be_bytes([packet[4], packet[5]]));
    let mut p = 6;
    while packet.get(p) == Some(&255) {
        p += 1
    }
    if packet.get(p).is_some_and(|n| n >> 6 == 1) {
        p += 2
    }
    p += match packet.get(p).context("missing PES flags")? >> 4 {
        2 => 5,
        3 => 10,
        0 => 1,
        _ => anyhow::bail!("unsupported Sofdec packet"),
    };
    packet.get(p..end).context("invalid PES length")
}

fn adx(data: &[u8]) -> Result<Vec<u8>> {
    let head = data.get(..32).context("missing ADX header")?;
    ensure!(head[..2] == [128, 0] && head[4..8] == [3, 18, 4, 2] && head[18..20] == [4, 0], "expected stereo ADX v4");
    let start = 4 + usize::from(u16::from_be_bytes([head[2], head[3]]));
    ensure!(start >= 38 && data.get(start - 6..start) == Some(b"(c)CRI"), "bad ADX offset");
    let rate = u32::from_be_bytes(head[8..12].try_into()?);
    let frames = u32::from_be_bytes(head[12..16].try_into()?) as usize;
    ensure!(rate == 48000 && head[16..18] == [1, 244] && frames <= 16_000_000, "unexpected movie audio parameters");
    let blocks = data.get(start..start + frames.div_ceil(32) * 36).context("truncated ADX")?;
    let mut pcm = vec![0i16; frames * 2];
    // v4 carries the two initial prediction samples for each channel.
    let hist = |p| i32::from(i16::from_be_bytes([head[p], head[p + 1]]));
    let mut state = [History(hist(24), hist(26)), History(hist(28), hist(30))];
    // 500 Hz high-pass filter at 48 kHz, coefficients in Q12.
    for (i, pair) in blocks.as_chunks::<36>().0.iter().enumerate() {
        for (ch, b) in pair.as_chunks::<18>().0.iter().enumerate() {
            let scale = i32::from(u16::from_be_bytes([b[0], b[1]]));
            ensure!(scale < 32768, "unexpected ADX terminator");
            let h = &mut state[ch];
            for j in 0..32.min(frames - i * 32) {
                let n = b[2 + j / 2];
                let x = if j % 2 == 0 { n } else { n << 4 };
                let d = i32::from((x as i8) >> 4) * scale;
                pcm[(i * 32 + j) * 2 + ch] = h.push(d + ((7400 * h.0 - 3343 * h.1) >> 12));
            }
        }
    }
    wave(rate, 2, &pcm)
}

pub(super) fn convert(iso: &mut Iso, lba: u32, len: u32, name: &str, out: &dyn Vfs) -> Result<()> {
    ensure!(len.is_multiple_of(2048) && len <= 220_000_000, "invalid SFD size");
    let (mut video, mut audio) = (Vec::new(), Vec::new());
    let mut part = 0;
    for i in (0..len / 2048).step_by(512) {
        let bytes = iso.read_file(lba + i, (len - i * 2048).min(512 * 2048))?;
        for sector in bytes.as_chunks::<2048>().0.iter() {
            if !sector.starts_with(&[0, 0, 1, 0xba]) {
                continue;
            }
            let packet = &sector[12..];
            match packet[3] {
                0xc0 => audio.extend_from_slice(payload(packet)?),
                0xe0 => {
                    let before = video.len();
                    video.extend_from_slice(payload(packet)?);
                    if before >= 512 * 1024 {
                        let from = before - 3;
                        if let Some(gop) = video[from..].windows(4).position(|s| s == [0, 0, 1, 0xb8]) {
                            let rest = video.split_off(from + gop);
                            out.write(&format!("movie/{name}/{part}.m2v"), &video)?;
                            part += 1;
                            video = rest;
                        }
                        ensure!(video.len() <= 4_194_304, "no MPEG group header");
                    }
                }
                _ => {}
            }
        }
    }
    ensure!(!video.is_empty(), "no MPEG pictures");
    out.write(&format!("movie/{name}/{part}.m2v"), &video)?;
    out.write(&format!("movie/{name}/audio.wav"), &adx(&audio)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adx_respects_frame_count_and_channels() -> Result<()> {
        let mut data = [0u8; 74];
        data[..20].copy_from_slice(&[128, 0, 0, 34, 3, 18, 4, 2, 0, 0, 187, 128, 0, 0, 0, 1, 1, 244, 4, 0]);
        data[32..38].copy_from_slice(b"(c)CRI");
        data[38..41].copy_from_slice(&[0, 2, 0x70]);
        data[56..59].copy_from_slice(&[0, 3, 0x80]);
        let wave = adx(&data)?;
        assert_eq!(&wave[..4], b"RIFF");
        assert_eq!(&wave[44..], &[14, 0, 232, 255]);
        assert!(adx(&data[..73]).is_err());
        data[19] = 1;
        assert!(adx(&data).is_err());
        Ok(())
    }

    #[test]
    fn pes_truncation_never_becomes_media() -> Result<()> {
        let packet = [0, 0, 1, 224, 0, 9, 255, 0x40, 0, 0x21, 0, 1, 0, 1, 23];
        assert_eq!(payload(&packet)?, &[23]);
        assert!(payload(&packet[..12]).is_err());
        Ok(())
    }
}
