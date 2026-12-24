//! Parts flying apart and together: the assembly of a model.
//!
//! The assembly belongs to a model (a scene with several models will assemble each on its own): a
//! [`ModelAssembly`] holds the model's [`AssemblySettings`] (the choices) and its [`AssemblyLayout`];
//! the numbers are the model's animated [`AssemblyState`] (`model/assembly/*` on the timeline:
//! progress, spread, start distance, stagger, spin). There is no separate exploded view: it is the
//! disassembled model (progress 0) started from the `explode` position, with no spin and no stagger.
//!
//! Pure data and maths (no GPU, no window). The model is read once into an [`AssemblyLayout`]; every
//! frame, [`part_transforms`] turns the state and the settings into one transform per displaced part.
//! The transforms are in the renderer's Y-up space, applied to the model as built (before the model's
//! own placement); `Scene::set_parts` puts them on the instances.

use glam::{Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use tessera_core::ModelData;
use tessera_timeline::AssemblyState;

/// How the exploded position pushes parts apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExplodeMode {
    /// Each sub-model moves away from the centre of the one it sits in, level by level.
    #[default]
    Assemblies,
    /// Every part moves straight away from the model's centre.
    Radial,
}

/// Where parts wait before they fly in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Scatter {
    /// The exploded position (the model pulled apart by sub-model).
    #[default]
    Explode,
    /// A loose cloud above the model.
    Sky,
    /// Random directions all around.
    Random,
}

/// In what order parts fly in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Order {
    /// The build steps.
    #[default]
    Steps,
    /// From the bottom up.
    Height,
    /// The outside first, the core last.
    OutsideIn,
}

/// The options of a choice as numbers (what the timeline animates): the same order as the panel lists them.
macro_rules! indexed {
    ($t:ident: $($v:ident = $i:expr),+) => {
        impl $t {
            pub const ALL: &'static [$t] = &[$($t::$v),+];
            /// The option a number stands for (rounded, held to the options).
            pub fn from_index(n: f64) -> $t {
                let i = if n.is_finite() { n.round().max(0.0) as usize } else { 0 };
                $t::ALL[i.min($t::ALL.len() - 1)]
            }
            pub fn index(self) -> f64 {
                match self { $($t::$v => $i as f64),+ }
            }
        }
    };
}
indexed!(ExplodeMode: Assemblies = 0, Radial = 1);
indexed!(Scatter: Explode = 0, Sky = 1, Random = 2);
indexed!(Order: Steps = 0, Height = 1, OutsideIn = 2);
indexed!(Unit: Parts = 0, PartsByBlock = 1, Blocks = 2);

/// What flies: a block is a sub-model placed directly in the main file (its parts stay together); a part
/// placed in the main file is a block of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Unit {
    /// Each part flies on its own.
    #[default]
    Parts,
    /// Each part flies on its own, but one block after another: a block is complete before the next starts.
    PartsByBlock,
    /// Whole blocks fly as one piece.
    Blocks,
}

/// The choices of the assembly as options. In the model's state they are numbers (animated, held between
/// keys); this is the same thing named, and what a scene file keeps as the starting choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AssemblySettings {
    pub mode: ExplodeMode,
    pub scatter: Scatter,
    pub order: Order,
    pub unit: Unit,
    /// How the model's surfaces are drawn (`model/look`: 0 colour, 1 clay, 2 BFC, 3 facets). Kept here with the other
    /// starting choices of the model, since they are set from the same panel.
    #[serde(skip_serializing_if = "is_zero")]
    pub look: u8,
    /// The edge lines and conditional lines are hidden (`model/edges` and `model/conditional` at 0).
    #[serde(skip_serializing_if = "is_false")]
    pub hide_edges: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub hide_conditional: bool,
}

fn is_zero(v: &u8) -> bool {
    *v == 0
}

fn is_false(v: &bool) -> bool {
    !*v
}

impl AssemblySettings {
    /// The choices a state holds now.
    pub fn of(state: &AssemblyState) -> AssemblySettings {
        AssemblySettings { mode: ExplodeMode::from_index(state.mode), scatter: Scatter::from_index(state.scatter), order: Order::from_index(state.order), unit: Unit::from_index(state.unit), ..Default::default() }
    }

    /// The choices of the whole model state: the assembly and how it is drawn.
    pub fn of_model(model: &tessera_timeline::ModelState) -> AssemblySettings {
        AssemblySettings { look: model.look.round().clamp(0.0, 255.0) as u8, hide_edges: model.edges < 0.5, hide_conditional: model.conditional < 0.5, ..AssemblySettings::of(&model.assembly) }
    }

    /// Puts these choices in a model state: the assembly, and how it is drawn.
    pub fn write_to_model(&self, model: &mut tessera_timeline::ModelState) {
        self.write_to(&mut model.assembly);
        model.look = f64::from(self.look);
        model.edges = f64::from(u8::from(!self.hide_edges));
        model.conditional = f64::from(u8::from(!self.hide_conditional));
    }

    /// Puts these choices in a state.
    pub fn write_to(&self, state: &mut AssemblyState) {
        state.mode = self.mode.index();
        state.scatter = self.scatter.index();
        state.order = self.order.index();
        state.unit = self.unit.index();
    }
}

/// What a model needs to assemble: where its parts are. Everything else (the numbers and the choices,
/// all animated) lives in the model's state (`tessera_timeline::ModelState::assembly`).
#[derive(Default)]
pub struct ModelAssembly {
    /// Set by the viewer when the model (re)loads; without it the model never moves.
    pub layout: Option<AssemblyLayout>,
}

/// One part as the layout needs it.
#[derive(Debug, Clone, Copy)]
pub struct PartPlace {
    /// `PartInstance::id`.
    pub id: u32,
    /// Its origin in the renderer's Y-up space.
    pub origin: Vec3,
    /// 1-based build step.
    pub step: u32,
    /// Innermost sub-model it was placed in (an index into the nodes; the main file is 0).
    pub node: usize,
}

/// Where every part and assembly sits, read once per model.
pub struct AssemblyLayout {
    ids: Vec<u32>,
    centers: Vec<Vec3>,
    steps: Vec<u32>,
    step_count: u32,
    /// Per part, the chain of sub-model nodes from just below the main file down to its own.
    paths: Vec<Vec<usize>>,
    /// The average position of the parts of each node, descendants included.
    node_centers: Vec<Vec3>,
    center: Vec3,
    radius: f32,
    /// Per part: its lowest point (y); the origin's y when the extents are unknown.
    part_min_y: Vec<f32>,
    /// Per part: how far it reaches from its origin; 0 when unknown.
    part_reach: Vec<f32>,
    ground_y: f32,
    min_y: f32,
    max_y: f32,
    /// The blocks: sub-models placed in the main file, and each loose part of it.
    blocks: Vec<Block>,
}

/// A block of parts that can fly as one.
struct Block {
    /// What its random choices (axis of the turn, start) are drawn from.
    key: u32,
    /// The sub-model chain above it, for the exploded position (empty for a loose part).
    path: Vec<usize>,
    center: Vec3,
    min_y: f32,
    /// How far the block reaches from its centre.
    reach: f32,
    /// The parts (their slots in the layout).
    members: Vec<usize>,
}

impl AssemblyLayout {
    /// Reads a model. `extents` is, per instance, (lowest point, reach) as `Renderer::instance_extents` gives them.
    pub fn build(model: &ModelData, extents: Option<&[(f32, f32)]>) -> AssemblyLayout {
        let parts: Vec<PartPlace> = model
            .instances
            .iter()
            .map(|i| PartPlace { id: i.id, origin: Vec3::new(i.matrix[3] as f32, -(i.matrix[7] as f32), -(i.matrix[11] as f32)), step: i.step, node: i.node })
            .collect();
        let parents: Vec<Option<usize>> = model.nodes.iter().map(|n| n.parent).collect();
        AssemblyLayout::new(&parts, &parents, model.step_count, extents)
    }

    /// `parents[n]` is the node `n` was placed in (`None` for the main file).
    pub fn new(parts: &[PartPlace], parents: &[Option<usize>], step_count: u32, extents: Option<&[(f32, f32)]>) -> AssemblyLayout {
        let count = parts.len();
        let mut node_sum = vec![Vec3::ZERO; parents.len().max(1)];
        let mut node_size = vec![0u32; parents.len().max(1)];
        let (mut min_y, mut max_y) = (f32::INFINITY, f32::NEG_INFINITY);
        let mut paths = Vec::with_capacity(count);
        for p in parts {
            min_y = min_y.min(p.origin.y);
            max_y = max_y.max(p.origin.y);
            let mut path = Vec::new();
            let mut n = Some(p.node);
            while let Some(i) = n.filter(|i| *i < node_sum.len()) {
                node_sum[i] += p.origin;
                node_size[i] += 1;
                if i != 0 {
                    path.push(i);
                }
                n = parents.get(i).copied().flatten();
            }
            path.reverse();
            paths.push(path);
        }
        let node_centers: Vec<Vec3> = node_sum.iter().zip(&node_size).map(|(s, n)| *s / (*n).max(1) as f32).collect();
        let center = node_centers.first().copied().unwrap_or(Vec3::ZERO);
        let centers: Vec<Vec3> = parts.iter().map(|p| p.origin).collect();
        let radius = centers.iter().map(|c| (*c - center).length()).fold(0.0, f32::max).max(1.0);
        let part_min_y: Vec<f32> = parts.iter().enumerate().map(|(i, p)| extents.and_then(|e| e.get(i)).map_or(p.origin.y, |e| e.0)).collect();
        let part_reach: Vec<f32> = (0..count).map(|i| extents.and_then(|e| e.get(i)).map_or(0.0, |e| e.1)).collect();
        let ground_y = if count > 0 { part_min_y.iter().copied().fold(f32::INFINITY, f32::min) } else { 0.0 };
        // blocks: the sub-model each part sits in just below the main file; a loose part is its own
        let mut blocks: Vec<Block> = Vec::new();
        let mut of_node: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
        for (i, path) in paths.iter().enumerate() {
            match path.first() {
                Some(&n) => {
                    let b = *of_node.entry(n).or_insert_with(|| {
                        blocks.push(Block { key: 0x4000_0000 + n as u32, path: vec![n], center: node_centers[n], min_y: f32::INFINITY, reach: 0.0, members: Vec::new() });
                        blocks.len() - 1
                    });
                    blocks[b].members.push(i);
                }
                None => blocks.push(Block { key: parts[i].id, path: Vec::new(), center: centers[i], min_y: f32::INFINITY, reach: 0.0, members: vec![i] }),
            }
        }
        for b in &mut blocks {
            for &i in &b.members {
                b.min_y = b.min_y.min(part_min_y[i]);
                b.reach = b.reach.max((centers[i] - b.center).length() + part_reach[i]);
            }
        }
        AssemblyLayout {
            ids: parts.iter().map(|p| p.id).collect(),
            centers,
            steps: parts.iter().map(|p| p.step).collect(),
            step_count,
            paths,
            node_centers,
            center,
            radius,
            part_min_y,
            part_reach,
            ground_y,
            min_y: if count > 0 { min_y } else { 0.0 },
            max_y: if count > 0 { max_y } else { 0.0 },
            blocks,
        }
    }

    /// Pulls the radial explosion from the floor under the model instead of its middle: no part goes
    /// down, so none piles up on the ground.
    pub fn anchor_on_ground(&mut self) {
        self.center.y = self.ground_y;
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }
}

/// Small deterministic pseudo-random numbers in [0, 1) from an integer: the same part always gets the same ones.
pub fn hash01(n: u32, salt: u32) -> f32 {
    let mut h = (n as i64 * 374_761_393 + salt as i64 * 668_265_263) as i32;
    h = (h ^ ((h as u32) >> 13) as i32).wrapping_mul(1_274_126_177);
    h ^= ((h as u32) >> 16) as i32;
    ((h as u32) as f64 / 4_294_967_296.0) as f32
}

fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

/// The numbers of an [`AssemblyState`], held to the ranges the old viewer accepted.
struct Numbers {
    progress: f32,
    spread: f32,
    distance: f32,
    stagger: f32,
    spin: f32,
}

impl Numbers {
    fn of(s: &AssemblyState) -> Numbers {
        let c = |v: f64, lo: f64, hi: f64| if v.is_finite() { v.clamp(lo, hi) as f32 } else { lo as f32 };
        Numbers { progress: c(s.progress, 0.0, 1.0), spread: c(s.spread, 0.0, 2.0), distance: c(s.distance, 0.1, 10.0), stagger: c(s.stagger, 0.0, 0.95), spin: c(s.spin, 0.0, 1440.0) }
    }
}

/// Raises the vertical offset `off_y` of part `i` so that its lowest point stays on or above the
/// ground. `reach_weight` (0..1) blends from its exact lowest point to the whole sphere it can sweep
/// when it turns.
pub fn clamp_above_ground(layout: &AssemblyLayout, i: usize, off_y: f32, reach_weight: f32) -> f32 {
    let y = layout.centers[i].y;
    let exact = y - layout.part_min_y[i]; // how far its lowest point is below its origin
    let reach = layout.part_reach[i].max(exact);
    let below = exact + (reach - exact) * reach_weight;
    off_y.max(layout.ground_y - (y - below))
}

/// Offset of part `i` in the exploded position, for an explosion of `amount`.
pub fn explode_offset(layout: &AssemblyLayout, i: usize, mode: ExplodeMode, spread: f32, amount: f32) -> Vec3 {
    explode_at(layout, layout.centers[i], &layout.paths[i], mode, spread, amount)
}

/// The exploded position of something at `c` sitting in the sub-models `path` (a part, or a whole block).
fn explode_at(layout: &AssemblyLayout, c: Vec3, path: &[usize], mode: ExplodeMode, spread: f32, amount: f32) -> Vec3 {
    let off = match mode {
        ExplodeMode::Radial => c - layout.center,
        ExplodeMode::Assemblies => {
            let mut off = Vec3::ZERO;
            let mut parent = layout.center;
            for &n in path {
                let here = layout.node_centers[n];
                off += here - parent;
                parent = here;
            }
            off + (c - parent) * spread
        }
    };
    off * amount + Vec3::ZERO
}

/// Per part, a number in [0, 1] saying when it starts (0 = first). With `Unit::Blocks` the parts of a block
/// start together (when its first part would); with `Unit::PartsByBlock` the blocks follow one another
/// (in the order of their first part) and the parts of a block are spread over the block's turn.
pub fn start_order(layout: &AssemblyLayout, order: Order, unit: Unit) -> Vec<f32> {
    let base: Vec<f32> = (0..layout.len())
        .map(|i| match order {
            Order::Steps => {
                if layout.step_count > 1 {
                    (layout.steps[i] as f32 - 1.0) / (layout.step_count - 1) as f32
                } else {
                    0.0
                }
            }
            Order::Height => {
                let span = layout.max_y - layout.min_y;
                if span > 0.0 {
                    (layout.centers[i].y - layout.min_y) / span // bottom first
                } else {
                    0.0
                }
            }
            Order::OutsideIn => 1.0 - ((layout.centers[i] - layout.center).length() / layout.radius).min(1.0), // the outside first
        })
        .collect();
    if unit == Unit::Parts {
        return base;
    }
    let first = |b: &Block| b.members.iter().map(|&i| base[i]).fold(f32::INFINITY, f32::min);
    let mut out = base.clone();
    if unit == Unit::Blocks {
        for b in &layout.blocks {
            let at = first(b);
            for &i in &b.members {
                out[i] = at;
            }
        }
        return out;
    }
    // parts by block: rank the blocks by their first part, then place each part inside its block's slot
    let mut ranked: Vec<usize> = (0..layout.blocks.len()).collect();
    ranked.sort_by(|&a, &b| first(&layout.blocks[a]).total_cmp(&first(&layout.blocks[b])));
    let slots = layout.blocks.len().max(1) as f32;
    for (rank, &bi) in ranked.iter().enumerate() {
        let b = &layout.blocks[bi];
        let (lo, hi) = b.members.iter().map(|&i| base[i]).fold((f32::INFINITY, f32::NEG_INFINITY), |(l, h), v| (l.min(v), h.max(v)));
        for (k, &i) in b.members.iter().enumerate() {
            let local = if hi > lo { (base[i] - lo) / (hi - lo) } else { k as f32 / b.members.len() as f32 };
            out[i] = (rank as f32 + local * 0.999) / slots;
        }
    }
    out
}

/// How far along its flight a part is at overall progress `t`: 0 = still at its start, 1 = in place.
pub fn flight_progress(order01: f32, t: f32, stagger: f32) -> f32 {
    let flight = (1.0 - stagger).max(1e-6);
    ((t - order01 * stagger) / flight).clamp(0.0, 1.0)
}

/// Where something starts from, relative to its place: `id` draws its random choices, `c` is where it is, `path`
/// the sub-models above it.
fn scatter_at(layout: &AssemblyLayout, id: u32, c: Vec3, path: &[usize], settings: &AssemblySettings, n: &Numbers) -> Vec3 {
    match settings.scatter {
        Scatter::Explode => explode_at(layout, c, path, settings.mode, n.spread, n.distance),
        Scatter::Sky => {
            // a loose cloud above the model
            let r = layout.radius * n.distance;
            Vec3::new((hash01(id, 1) - 0.5) * layout.radius * 1.2, r * (0.8 + hash01(id, 2) * 0.6), (hash01(id, 3) - 0.5) * layout.radius * 1.2)
        }
        Scatter::Random => {
            // a random direction on a sphere
            let r = layout.radius * n.distance;
            let u = hash01(id, 4) * 2.0 - 1.0;
            let a = hash01(id, 5) * std::f32::consts::TAU;
            let s = (1.0 - u * u).max(0.0).sqrt();
            let d = r * (0.6 + hash01(id, 6) * 0.4);
            Vec3::new(a.cos() * s * d, u * d, a.sin() * s * d)
        }
    }
}

/// What flies as one: a part, or a block (centre, lowest point, reach, and the sub-models above it).
struct Flyer<'a> {
    id: u32,
    c: Vec3,
    path: &'a [usize],
    min_y: f32,
    reach: f32,
    order01: f32,
}

/// The transform of one flyer at the progress in `n`, or `None` when it is home.
fn flyer_transform(layout: &AssemblyLayout, settings: &AssemblySettings, n: &Numbers, f: &Flyer) -> Option<Mat4> {
    let p = flight_progress(f.order01, n.progress, n.stagger);
    if p >= 1.0 {
        return None;
    }
    let e = 1.0 - ease_out(p); // 1 at the start, 0 in place
    let off = scatter_at(layout, f.id, f.c, f.path, settings, n);
    // never through the ground: a straight one by its lowest point, a turning one by what it sweeps
    let sweep = if n.spin > 0.0 { (n.spin * e * std::f32::consts::PI / 180.0).min(std::f32::consts::FRAC_PI_2).sin() } else { 0.0 };
    let exact = f.c.y - f.min_y; // how far its lowest point is below its centre
    let reach = f.reach.max(exact);
    let below = exact + (reach - exact) * sweep;
    let y = (off.y * e).max(layout.ground_y - (f.c.y - below));
    let away = Mat4::from_translation(Vec3::new(off.x * e, y, off.z * e));
    Some(if n.spin != 0.0 {
        let mut axis = Vec3::new(hash01(f.id, 7) - 0.5, hash01(f.id, 8) - 0.5, hash01(f.id, 9) - 0.5);
        if axis.length_squared() < 1e-6 {
            axis = Vec3::Y;
        }
        let turn = Mat4::from_quat(Quat::from_axis_angle(axis.normalize(), n.spin * e * std::f32::consts::PI / 180.0));
        // turn about its own centre, then move
        away * Mat4::from_translation(f.c) * turn * Mat4::from_translation(-f.c)
    } else {
        away
    })
}

/// The transform of every displaced part for `state` (parts that do not move are left out); the kind of
/// assembly is in the state too. While `progress` is under 1 the parts (or the blocks, with `Unit::Blocks`)
/// fly in from their start, in order; at 1 the model is built and nothing moves. Whatever turns never sinks
/// under the ground: it is held up by what it sweeps.
pub fn part_transforms(layout: &AssemblyLayout, state: &AssemblyState) -> Vec<(u32, Mat4)> {
    let settings = &AssemblySettings::of(state);
    let n = Numbers::of(state);
    let mut out = Vec::new();
    if n.progress >= 1.0 {
        return out;
    }
    let order = start_order(layout, settings.order, settings.unit);
    if settings.unit == Unit::Blocks {
        for b in &layout.blocks {
            let f = Flyer { id: b.key, c: b.center, path: &b.path, min_y: b.min_y, reach: b.reach, order01: order[b.members[0]] };
            if let Some(m) = flyer_transform(layout, settings, &n, &f) {
                out.extend(b.members.iter().map(|&i| (layout.ids[i], m)));
            }
        }
        return out;
    }
    for i in 0..layout.len() {
        let f = Flyer { id: layout.ids[i], c: layout.centers[i], path: &layout.paths[i], min_y: layout.part_min_y[i], reach: layout.part_reach[i], order01: order[i] };
        if let Some(m) = flyer_transform(layout, settings, &n, &f) {
            out.push((layout.ids[i], m));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two sub-models of two parts each (nodes: 0 main, 1 left, 2 right), on the ground, three steps.
    fn layout() -> AssemblyLayout {
        let part = |id, x: f32, y: f32, step, node| PartPlace { id, origin: Vec3::new(x, y, 0.0), step, node };
        let parts = [part(0, -20.0, 0.0, 1, 1), part(1, -10.0, 8.0, 2, 1), part(2, 10.0, 0.0, 2, 2), part(3, 20.0, 8.0, 3, 2)];
        let extents = [(0.0, 10.0), (8.0, 10.0), (0.0, 10.0), (8.0, 10.0)];
        AssemblyLayout::new(&parts, &[None, Some(0), Some(0)], 3, Some(&extents))
    }

    fn state(progress: f64) -> AssemblyState {
        AssemblyState { progress, ..Default::default() }
    }

    /// A state with these choices.
    fn with(settings: AssemblySettings, mut state: AssemblyState) -> AssemblyState {
        settings.write_to(&mut state);
        state
    }

    /// The exploded view: disassembled, started from the explode position, nothing turning or staggered.
    fn exploded(distance: f64) -> AssemblyState {
        AssemblyState { progress: 0.0, distance, spin: 0.0, stagger: 0.0, ..Default::default() }
    }

    #[test]
    fn the_layout_places_parts_where_the_renderer_draws_them() {
        // LDraw is Y down: the renderer turns half a turn about X, which also flips Z
        let matrix = [1.0, 0.0, 0.0, 10.0, 0.0, 1.0, 0.0, -20.0, 0.0, 0.0, 1.0, 30.0];
        let instances = vec![tessera_core::PartInstance { id: 0, part: "3001.dat".into(), color: 4, matrix, step: 1, mirrored: false, node: 0 }];
        let model = ModelData { name: "m".into(), groups: Vec::new(), instances, nodes: Vec::new(), step_count: 1, missing: Vec::new(), primitives: Default::default() };
        assert_eq!(AssemblyLayout::build(&model, None).centers, vec![Vec3::new(10.0, 20.0, -30.0)]);
    }

    #[test]
    fn anchored_on_the_ground_the_radial_explosion_sends_nothing_down() {
        let mut layout = layout();
        let down = |l: &AssemblyLayout| (0..l.len()).any(|i| explode_offset(l, i, ExplodeMode::Radial, 0.0, 1.0).y < 0.0);
        assert!(down(&layout));
        layout.anchor_on_ground();
        assert!(!down(&layout));
    }

    #[test]
    fn a_built_model_moves_nothing() {
        assert!(part_transforms(&layout(), &state(1.0)).is_empty());
        assert!(ModelAssembly::default().layout.is_none());
    }

    #[test]
    fn hashes_are_stable_and_spread_in_the_unit_range() {
        assert_eq!(hash01(5, 1), hash01(5, 1));
        assert_ne!(hash01(5, 1), hash01(5, 2));
        for id in 0..200 {
            let h = hash01(id, 3);
            assert!((0.0..1.0).contains(&h), "{h}");
        }
    }

    #[test]
    fn a_flight_waits_for_its_start_and_ends_in_place() {
        assert_eq!(flight_progress(0.0, 0.0, 0.75), 0.0);
        assert_eq!(flight_progress(1.0, 0.5, 0.75), 0.0); // the last part has not started
        assert_eq!(flight_progress(0.0, 1.0, 0.75), 1.0);
        assert_eq!(flight_progress(1.0, 1.0, 0.75), 1.0);
        // no stagger: everything flies at once
        assert!((flight_progress(1.0, 0.5, 0.0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn the_orders_run_from_first_to_last() {
        let l = layout();
        let steps = start_order(&l, Order::Steps, Unit::Parts);
        assert_eq!(steps, vec![0.0, 0.5, 0.5, 1.0]);
        let height = start_order(&l, Order::Height, Unit::Parts);
        assert_eq!(height, vec![0.0, 1.0, 0.0, 1.0]);
        let outside = start_order(&l, Order::OutsideIn, Unit::Parts);
        assert!(outside[0] < outside[1] || outside[0] == 0.0, "{outside:?}");
        assert!(outside.iter().all(|o| (0.0..=1.0).contains(o)));
    }

    #[test]
    fn at_the_start_parts_are_scattered_and_at_the_end_they_are_home() {
        let l = layout();
        let s = AssemblySettings { scatter: Scatter::Sky, ..Default::default() };
        let start = part_transforms(&l, &with(s, state(0.0)));
        assert_eq!(start.len(), 4, "every part waits away from its place");
        let (_, m) = start[0];
        assert!(m.w_axis.truncate().length() > 1.0);
        // almost at the end, only the last starters are still flying (the first are home)
        let late = part_transforms(&l, &with(s, state(0.99)));
        assert!(late.len() < 4, "{}", late.len());
        assert!(part_transforms(&l, &with(s, state(1.0))).is_empty());
    }

    #[test]
    fn the_exploded_view_is_the_disassembled_model_and_pushes_each_sub_model_away_from_the_centre() {
        let l = layout();
        let parts = part_transforms(&l, &exploded(1.0));
        let at = |id: u32| parts.iter().find(|(i, _)| *i == id).map(|(_, m)| m.w_axis.truncate());
        let left = at(0).unwrap();
        let right = at(2).unwrap();
        assert!(left.x < 0.0 && right.x > 0.0, "left {left:?} right {right:?}");
        // twice the amount, twice the offset
        let twice = part_transforms(&l, &exploded(2.0));
        let left2 = twice.iter().find(|(i, _)| *i == 0).unwrap().1.w_axis.truncate();
        assert!((left2.x - 2.0 * left.x).abs() < 1e-3);
    }

    #[test]
    fn radial_goes_straight_away_from_the_centre() {
        let l = layout();
        let s = AssemblySettings { mode: ExplodeMode::Radial, ..Default::default() };
        let parts = part_transforms(&l, &with(s, exploded(1.0)));
        let m = parts.iter().find(|(i, _)| *i == 3).unwrap().1.w_axis.truncate();
        assert!(m.x > 0.0);
    }

    #[test]
    fn a_straight_part_never_goes_under_the_ground() {
        let l = layout();
        for scatter in [Scatter::Explode, Scatter::Sky, Scatter::Random] {
            for progress in [0.0, 0.2, 0.5, 0.8] {
                let s = AssemblySettings { scatter, ..Default::default() };
                let st = AssemblyState { progress, spin: 0.0, ..Default::default() };
                for (id, m) in part_transforms(&l, &with(s, st)) {
                    let lowest = l.part_min_y[id as usize] + m.w_axis.y;
                    assert!(lowest >= l.ground_y - 1e-3, "part {id} {scatter:?} at {progress}: {lowest} under {}", l.ground_y);
                }
            }
        }
    }

    #[test]
    fn values_outside_the_range_are_held_to_it() {
        let l = layout();
        let wild = AssemblyState { progress: f64::NAN, spread: 99.0, distance: 0.0, stagger: 5.0, spin: -3.0, mode: f64::NAN, scatter: 99.0, order: -4.0, unit: 9.0 };
        // does not panic or produce NaN
        for (_, m) in part_transforms(&l, &wild) {
            assert!(m.to_cols_array().iter().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn the_settings_round_trip_and_old_files_get_the_defaults() {
        let s = AssemblySettings { mode: ExplodeMode::Radial, scatter: Scatter::Sky, order: Order::OutsideIn, unit: Unit::PartsByBlock, ..Default::default() };
        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains("outside-in"), "{json}");
        assert_eq!(serde_json::from_str::<AssemblySettings>(&json).unwrap(), s);
        assert_eq!(serde_json::from_str::<AssemblySettings>("{}").unwrap(), AssemblySettings::default());
    }

    #[test]
    fn the_choices_are_numbers_in_the_state_and_come_back_named() {
        let s = AssemblySettings { mode: ExplodeMode::Radial, scatter: Scatter::Random, order: Order::Height, unit: Unit::Blocks, ..Default::default() };
        let mut state = AssemblyState::default();
        s.write_to(&mut state);
        assert_eq!((state.mode, state.scatter, state.order, state.unit), (1.0, 2.0, 1.0, 2.0));
        assert_eq!(AssemblySettings::of(&state), s);
        // numbers between or outside the options are rounded and held to them
        assert_eq!(Scatter::from_index(0.4), Scatter::Explode);
        assert_eq!(Scatter::from_index(1.6), Scatter::Random);
        assert_eq!(Scatter::from_index(99.0), Scatter::Random);
        assert_eq!(Scatter::from_index(-3.0), Scatter::Explode);
        assert_eq!(Order::from_index(f64::NAN), Order::Steps);
        assert_eq!(Scatter::ALL.len(), 3);
    }

    #[test]
    fn the_kind_of_assembly_can_change_during_the_animation() {
        let l = layout();
        let sky = part_transforms(&l, &with(AssemblySettings { scatter: Scatter::Sky, ..Default::default() }, state(0.0)));
        let around = part_transforms(&l, &with(AssemblySettings { scatter: Scatter::Random, ..Default::default() }, state(0.0)));
        assert_ne!(sky[0].1, around[0].1, "another scatter, another start");
    }

    #[test]
    fn whole_blocks_fly_as_one_piece() {
        let l = layout();
        let by = |unit| with(AssemblySettings { scatter: Scatter::Sky, unit, ..Default::default() }, state(0.3));
        let blocks = part_transforms(&l, &by(Unit::Blocks));
        let m = |v: &[(u32, Mat4)], id: u32| v.iter().find(|(i, _)| *i == id).map(|(_, m)| *m);
        // the two parts of a block share one transform, the two blocks differ
        assert_eq!(m(&blocks, 0), m(&blocks, 1));
        assert_eq!(m(&blocks, 2), m(&blocks, 3));
        assert_ne!(m(&blocks, 0), m(&blocks, 2));
        // parts on their own do not
        let parts = part_transforms(&l, &by(Unit::Parts));
        assert_ne!(m(&parts, 0), m(&parts, 1));
    }

    #[test]
    fn parts_by_block_finish_a_block_before_the_next_starts() {
        let l = layout();
        let order = start_order(&l, Order::Steps, Unit::PartsByBlock);
        let (first, second) = ([order[0], order[1]], [order[2], order[3]]);
        assert!(first[0].max(first[1]) < second[0].min(second[1]), "{order:?}");
        assert!(order.iter().all(|o| (0.0..1.0).contains(o)), "{order:?}");
        // blocks start with their first part
        let blocks = start_order(&l, Order::Steps, Unit::Blocks);
        assert_eq!(blocks[0], blocks[1]);
        assert_eq!(blocks[2], blocks[3]);
    }

    #[test]
    fn a_loose_part_of_the_main_file_is_a_block_of_its_own() {
        let part = |id, x: f32, node| PartPlace { id, origin: Vec3::new(x, 0.0, 0.0), step: 1, node };
        // part 0 is in the main file (node 0), parts 1 and 2 in a sub-model
        let l = AssemblyLayout::new(&[part(0, -10.0, 0), part(1, 10.0, 1), part(2, 14.0, 1)], &[None, Some(0)], 1, None);
        assert_eq!(l.blocks.len(), 2);
        assert_eq!(l.blocks.iter().map(|b| b.members.len()).sum::<usize>(), 3);
        let sky = with(AssemblySettings { scatter: Scatter::Sky, unit: Unit::Blocks, ..Default::default() }, state(0.2));
        assert_eq!(part_transforms(&l, &sky).len(), 3);
    }
}
