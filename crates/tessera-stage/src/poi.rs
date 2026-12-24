//! Points of interest: named points in the scene that a camera can look at. A camera aims at a
//! point, never at "an angle": a point of interest is that point made into an object you can see,
//! move, animate (`pois/<id>/position/0..2`) and aim at, so a shot can say "keep looking at the
//! sun" or "at the front door" while the camera itself travels.

use crate::lights::Space;
use crate::state::ModelContext;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PoiSpec {
    pub id: String,
    /// Name shown in lists and over the point.
    pub name: String,
    /// Model radii from the model's centre, or world units, see `space`.
    pub position: [f64; 3],
    pub space: Space,
    /// Locked: it does not move when dragged in the 3D view (its numbers can still be typed).
    #[serde(default)]
    pub locked: bool,
}

impl PoiSpec {
    pub fn new(id: &str, name: &str, position: [f64; 3]) -> PoiSpec {
        PoiSpec { id: id.into(), name: name.into(), position, space: Space::Model, locked: false }
    }

    /// Where it is in the world.
    pub fn world(&self, ctx: &ModelContext) -> [f64; 3] {
        match self.space {
            Space::World => self.position,
            Space::Model | Space::Attached => [0, 1, 2].map(|k| ctx.center[k] + self.position[k] * ctx.radius),
        }
    }

    /// Puts it at a world point.
    pub fn set_world(&mut self, p: [f64; 3], ctx: &ModelContext) {
        self.position = match self.space {
            Space::World => p,
            Space::Model | Space::Attached => [0, 1, 2].map(|k| (p[k] - ctx.center[k]) / ctx.radius),
        };
    }
}

/// An id no point of interest has yet (`poi1`, `poi2`...).
pub fn next_poi_id(pois: &[PoiSpec]) -> String {
    (1..).map(|n| format!("poi{n}")).find(|id| pois.iter().all(|p| &p.id != id)).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_of_interest_moves_between_model_and_world_units() {
        let ctx = ModelContext { center: [0.0, 100.0, 0.0], radius: 200.0, ground_y: 0.0 };
        let mut p = PoiSpec::new("poi1", "Porte", [1.0, 0.0, -1.0]);
        assert_eq!(p.world(&ctx), [200.0, 100.0, -200.0]);
        p.set_world([0.0, 300.0, 0.0], &ctx);
        assert_eq!(p.position, [0.0, 1.0, 0.0]);
        assert_eq!(next_poi_id(&[PoiSpec::new("poi1", "a", [0.0; 3]), PoiSpec::new("poi3", "b", [0.0; 3])]), "poi2");
    }
}
