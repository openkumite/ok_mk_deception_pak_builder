//! Leave the middle of the screen clear for the model. In inspection mode only the caption and controls remain.
use crate::{Gallery, Preview, catalog::Item};
use kumite_sdk::{Align, Draw, Row};

type Color = [u8; 4];
const INK: Color = [13, 17, 24, 245];
const PAPER: Color = [244, 243, 235, 255];
const MUTED: Color = [157, 173, 190, 255];
const GOLD: Color = [247, 188, 93, 255];

fn label(name: &str) -> String {
    name.replace('_', " ").to_uppercase()
}

fn short(s: &str, n: usize) -> String {
    if s.chars().count() > n { format!("{}…", s.chars().take(n - 1).collect::<String>()) } else { s.to_owned() }
}

pub fn overlay(g: &Gallery, size: [f32; 2]) -> Vec<Draw> {
    let scale = (size[0] / 960.).min(size[1] / 720.).max(0.01);
    let [w, h] = size.map(|v| v / scale);
    let rect =
        |x, y, width, height, color| Draw::Rect { at: [x, y, width, height].map(|v| v * scale), round: 0., color };
    let text = |x, y, size: f32, color, align, s: &str| Draw::Text {
        text: s.into(),
        at: [x * scale, y * scale],
        size: size * scale,
        align,
        row: Row::Middle,
        mono: false,
        color,
    };
    let mut out = Vec::new();
    let a = g.archive();
    let mut clip = None;
    match &g.preview {
        Preview::Picture([width, height]) => {
            out.push(rect(0., 0., w, h, [19, 24, 32, 255]));
            let left = if g.inspect { 0. } else { 264. };
            let space = if g.hidden { 0. } else { 186. };
            let k = ((w - left) / *width as f32).min((h - space) / *height as f32);
            let (width, height) = (*width as f32 * k, *height as f32 * k);
            out.push(Draw::Image {
                texture: 1,
                at: [(w + left - width) / 2., (h - height) / 2., width, height].map(|v| v * scale),
                from: [0., 0., 1., 1.],
                tint: [255; 4],
            });
        }
        Preview::Model(view) => {
            clip = view.clip().map(|(name, i, total)| {
                let state = if view.paused { "PAUSED" } else { "CLIP" };
                format!("{state}  {:03} / {total:03}     {}", i + 1, short(name, 40))
            });
        }
        Preview::Error(error) => {
            out.push(text(w * 0.60, h * 0.5, 20., PAPER, Align::Center, &short(error, 48)));
        }
    }
    if g.hidden {
        return out;
    }
    let s = g.section();
    let title = label(&a.name);
    let (kind, name) = match a.item(g.at.item) {
        Item::Picture(i) => ("PICTURE", label(&i.name)),
        Item::Model(m) => ("MODEL", label(&m.name)),
        Item::Scene(_) => ("SCENE", "FULL SCENE".into()),
    };
    out.push(rect(0., 0., w, 80., INK));
    out.push(rect(28., 22., 4., 36., GOLD));
    out.push(text(48., 26., 14., GOLD, Align::Left, "OPENKUMITE    /    GALLERY"));
    out.push(text(47., 51., 24., PAPER, Align::Left, "MORTAL KOMBAT: DECEPTION"));
    out.push(text(w - 30., 27., 14., MUTED, Align::Right, &format!("{kind}    {:03} / {:03}", g.at.item + 1, a.len())));
    out.push(text(w - 30., 52., 21., PAPER, Align::Right, &short(&format!("{title}    /    {name}"), 42)));

    if !g.inspect {
        let x = 24.;
        out.push(rect(x, 106., 220., 422., INK));
        out.push(rect(x, 106., 220., 3., GOLD));
        out.push(text(x + 16., 136., 20., GOLD, Align::Left, &s.name.to_uppercase()));
        out.push(text(
            x + 204.,
            136.,
            16.,
            MUTED,
            Align::Right,
            &format!("{} / {}", g.at.section + 1, g.sections.len()),
        ));
        let first = g.at.archive.saturating_sub(4).min(s.archives.len().saturating_sub(9));
        for (row, archive) in s.archives.iter().skip(first).take(9).enumerate() {
            let y = 184. + row as f32 * 34.;
            let selected = first + row == g.at.archive;
            if selected {
                out.push(rect(x, y - 17., 220., 34., GOLD));
            }
            out.push(text(
                x + 16.,
                y,
                16.,
                if selected { INK } else { MUTED },
                Align::Left,
                &short(&label(&archive.name), 18),
            ));
        }
        out.push(text(
            x + 16.,
            502.,
            14.,
            MUTED,
            Align::Left,
            &format!("ARCHIVE    {:02} / {:02}", g.at.archive + 1, s.archives.len()),
        ));
    }
    if !g.inspect && s.name == "Fighters" && !g.arenas().is_empty() {
        out.push(rect(24., 538., 220., 48., INK));
        out.push(text(40., 562., 17., GOLD, Align::Left, "4     QUICK MATCH"));
    }
    let help = if g.inspect {
        if clip.is_some() {
            "Left / Right   Orbit      Up / Down   Zoom      1 / 2   Clip      3   Pause      4   Hide UI      Start   Back"
        } else if matches!(g.preview, Preview::Picture(_)) {
            "1 / 2   Change item      4   Hide UI      Start   Back"
        } else {
            "Left / Right   Orbit      Up / Down   Zoom      1 / 2   Item      4   Hide UI      Start   Back"
        }
    } else {
        "Left / Right   Category      Up / Down   Archive      1 / 2   Item      3   Pictures / Models      Start   Inspect"
    };
    if let Some(clip) = clip {
        out.push(rect(w / 2. - 304., h - 102., 608., 34., INK));
        out.push(text(w / 2., h - 85., 16., GOLD, Align::Center, &clip));
    }
    out.push(rect(0., h - 54., w, 54., INK));
    out.push(text(w / 2., h - 27., 18., PAPER, Align::Center, help));
    out
}
