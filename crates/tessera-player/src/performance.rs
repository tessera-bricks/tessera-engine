//! How fast against how fine a window draws: the three levels every viewer offers, and their details.

use tessera_render::PictureQuality;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Performance {
    pub antialias: bool,
    /// The size of the 3D picture, in percent of the window's (above 100: drawn larger, then shrunk to fit, which smooths edges and noise: super-sampling).
    pub scale: u32,
    /// The most frames per second (`None`: as many as the display shows).
    pub fps: Option<u32>,
    /// Draw a lighter picture while the view moves.
    pub lighten: bool,
}

pub const QUALITY: Performance = Performance { antialias: true, scale: 100, fps: None, lighten: false };
pub const BALANCED: Performance = Performance { antialias: true, scale: 100, fps: Some(60), lighten: true };
pub const ECO: Performance = Performance { antialias: false, scale: 75, fps: Some(30), lighten: true };

/// The levels with the names pages use for them.
pub const LEVELS: [(&str, Performance); 3] = [("quality", QUALITY), ("balanced", BALANCED), ("eco", ECO)];

impl Default for Performance {
    fn default() -> Self {
        QUALITY
    }
}

impl Performance {
    pub fn named(name: &str) -> Option<Performance> {
        LEVELS.iter().find(|l| l.0 == name).map(|l| l.1)
    }

    /// Which of [`LEVELS`] it is, if none of its details was changed.
    pub fn level(self) -> Option<usize> {
        LEVELS.iter().position(|l| l.1 == self)
    }

    pub fn to_text(self) -> String {
        format!("antialias={} scale={} fps={} lighten={}", u8::from(self.antialias), self.scale, self.fps.unwrap_or(0), u8::from(self.lighten))
    }

    /// What [`Performance::to_text`] wrote; what is missing or unreadable stays as in full quality.
    pub fn parse(text: &str) -> Performance {
        let mut p = QUALITY;
        for (key, value) in text.split_whitespace().filter_map(|w| w.split_once('=')) {
            let Ok(n) = value.parse::<u32>() else { continue };
            match key {
                "antialias" => p.antialias = n != 0,
                "scale" => p.scale = n.clamp(25, 200),
                "fps" => p.fps = (n != 0).then(|| n.clamp(10, 240)),
                "lighten" => p.lighten = n != 0,
                _ => {}
            }
        }
        p
    }

    /// What the renderer is told.
    pub fn picture(self) -> PictureQuality {
        PictureQuality { antialias: self.antialias, scale: self.scale as f32 / 100.0, lighten_in_motion: self.lighten }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_is_what_was_chosen() {
        for p in [QUALITY, BALANCED, ECO, Performance { scale: 50, fps: None, ..ECO }] {
            assert_eq!(Performance::parse(&p.to_text()), p);
        }
        assert_eq!(Performance::parse("scale=3 fps=abc colour=2"), Performance { scale: 25, ..QUALITY });
        assert_eq!(Performance::named("eco"), Some(ECO));
        assert_eq!((ECO.level(), Performance { antialias: true, ..ECO }.level()), (Some(2), None), "a change by hand is no level");
    }
}
