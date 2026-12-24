//! Settings a setting declares for itself. A closed room has a ceiling height, a valley has
//! mountains: each scene lists the few numbers worth changing and what each one drives. The panel
//! builds its sliders from the list, and every one is animatable like any other property
//! (`params/<id>`).
//!
//! A parameter writes its targets whenever it is set: `target = offset + scale * value`, where a
//! target is any property path of the scene (`walls/*/height`, `solids/ceiling/position/1`,
//! `ground/style/depth`...). A `*` in the second segment stands for every wall, solid, light or camera.
//! Targets are properties of the setting (sky, ground, walls, solids, lights, platform): a target on the
//! model, the view or a shooting camera is ignored, and a parameter never drives another parameter.

/// One property a parameter drives.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ParamTarget {
    /// The property's path (see `tessera-timeline`'s `props`); `*` may replace an id.
    pub path: String,
    pub scale: f64,
    pub offset: f64,
}

impl Default for ParamTarget {
    fn default() -> Self {
        ParamTarget { path: String::new(), scale: 1.0, offset: 0.0 }
    }
}

impl ParamTarget {
    pub fn new(path: &str) -> ParamTarget {
        ParamTarget { path: path.into(), ..ParamTarget::default() }
    }

    /// The number written to the target when the parameter is `value`.
    pub fn apply(&self, value: f64) -> f64 {
        self.offset + self.scale * value
    }
}

/// A parameter that only matters while another one has certain values (the opening of a "C" only
/// when the layout is a "C").
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ShowWhen {
    /// The id of the other parameter.
    pub param: String,
    /// Shown while that parameter, rounded to a whole number, is one of these.
    pub any_of: Vec<f64>,
}

/// A setting the scene offers: a slider with a range, and what it drives.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ParamSpec {
    pub id: String,
    /// What the panel shows, in English for the scenes of the engine; an interface may translate it.
    pub label: String,
    /// Section of the panel it sits in (`None` = the setting's own list).
    pub group: Option<String>,
    pub min: f64,
    pub max: f64,
    /// Unit shown after the value (`r` = model radii, `°`...), if any.
    pub unit: Option<String>,
    /// Where it starts and what "reset" returns to.
    pub default: f64,
    /// Its current number; `None` = the default (nothing was changed).
    pub value: Option<f64>,
    pub targets: Vec<ParamTarget>,
    /// A choice: the names of the options, the value being the number of the chosen one (0, 1...). The
    /// panel shows them as buttons instead of a slider; `min` and `max` are then ignored.
    pub options: Vec<String>,
    /// Shown only while another parameter has certain values; `None` = always.
    pub show_when: Option<ShowWhen>,
    /// The tab of the unified "Decor" panel it sits in: `sky`, `ground`, `structure` or `render` (`None` = `ground`).
    pub tab: Option<String>,
    /// Fine setting: folded away under "Advanced" in its section.
    pub advanced: bool,
    /// A colour, not a slider: `default` and `value` hold `0xRRGGBB`, and each target is the base path of a colour (`scatter/rocks/tint`), whose
    /// `/r`, `/g` and `/b` it writes. A colour is not a row of the timeline (its channels are, under the object they belong to).
    pub color: bool,
}

impl Default for ParamSpec {
    fn default() -> Self {
        ParamSpec { id: String::new(), label: String::new(), group: None, min: 0.0, max: 1.0, unit: None, default: 0.0, value: None, targets: Vec::new(), options: Vec::new(), show_when: None, tab: None, advanced: false, color: false }
    }
}

impl ParamSpec {
    /// The panel tab this setting belongs to (`sky`, `ground`, `structure`, `render`). One saved before tabs existed (no `tab`) is
    /// placed by what it drives: the sky, the sun and the fog go to the sky tab, walls, solids, platform and cavern to structure,
    /// the exposure to render, anything else to the ground.
    pub fn panel_tab(&self) -> &str {
        if let Some(t) = self.tab.as_deref() {
            return t;
        }
        let path = self.targets.first().map(|t| t.path.as_str()).unwrap_or("");
        match path.split('/').next().unwrap_or("") {
            "sky" => "sky",
            "lights" if path.starts_with("lights/sun") => "sky",
            "ground" if path.starts_with("ground/fog") => "sky",
            "walls" | "solids" | "platform" | "cavern" | "lights" => "structure",
            "stage" => "render",
            _ => "ground",
        }
    }

    pub fn current(&self) -> f64 {
        self.value.unwrap_or(self.default)
    }
}

/// Does the panel (and the timeline) show `p`, given every parameter of the scene? One whose condition
/// names a parameter the scene does not have is shown: better a useless slider than a lost one.
pub fn is_visible(all: &[ParamSpec], p: &ParamSpec) -> bool {
    visible_within(all, p, 8)
}

/// A condition counts only while the parameter it names is itself shown (a chain: the second waterfall's width hides with its switch, which
/// hides with the relief); `depth` stops a loop in a hand-edited scene.
fn visible_within(all: &[ParamSpec], p: &ParamSpec, depth: u32) -> bool {
    let Some(cond) = &p.show_when else { return true };
    match all.iter().find(|o| o.id == cond.param) {
        Some(other) => {
            let v = other.current().round();
            cond.any_of.iter().any(|w| (w.round() - v).abs() < 0.5) && (depth == 0 || visible_within(all, other, depth - 1))
        }
        None => true,
    }
}

#[cfg(test)]
mod tab_tests {
    use super::*;

    fn with(path: &str) -> ParamSpec {
        ParamSpec { targets: vec![ParamTarget::new(path)], ..ParamSpec::default() }
    }

    #[test]
    fn a_setting_without_a_tab_is_placed_by_what_it_drives() {
        assert_eq!(with("ground/fog/start").panel_tab(), "sky");
        assert_eq!(with("sky/clouds/coverage").panel_tab(), "sky");
        assert_eq!(with("lights/sun/azimuth").panel_tab(), "sky");
        assert_eq!(with("walls/*/height").panel_tab(), "structure");
        assert_eq!(with("ground/size").panel_tab(), "ground");
        assert_eq!(ParamSpec { tab: Some("render".into()), ..with("ground/size") }.panel_tab(), "render");
    }
}
