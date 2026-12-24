//! Keyframe evaluation by EffectCraft's `effectcraft-keyframe` (After Effects semantics: speed and
//! influence eases, exact `Tick` times), used for the segments whose easing it can express.
//!
//! Our [`Easing::Bezier`] is the CSS cubic `(x1,y1) (x2,y2)`; EffectCraft's eases are a speed and an
//! influence on each side of a key. The two are the same curve: for a move of `dv` over `dur`,
//! the out side has influence `x1` and speed `y1/x1 * dv/dur`, the in side influence `1-x2` and
//! speed `(1-y2)/(1-x2) * dv/dur`.

use crate::{Easing, Key};
use effectcraft_keyframe::{evaluate, Ease, Interp, Keyframe, Value};
use effectcraft_time::{Tick, TICKS_PER_SECOND};

fn tick(seconds: f64) -> Tick {
    Tick((seconds * TICKS_PER_SECOND as f64).round() as i64)
}

/// The value inside the move `a` → `b` at `t` (seconds, `a.t < t < b.t`), or `None` when the easing
/// of `b` is not one EffectCraft expresses (the caller then uses our own curve).
pub(crate) fn segment_value(a: &Key, b: &Key, t: f64) -> Option<f64> {
    let (dv, dur) = (b.value - a.value, b.t - a.t);
    let mut ka = Keyframe::new(tick(a.t), Value::Scalar(a.value));
    let mut kb = Keyframe::new(tick(b.t), Value::Scalar(b.value));
    match b.easing {
        Easing::Linear => {}
        Easing::Bezier { x1, y1, x2, y2 } => {
            // A handle at x = 0 (or 1) has no finite speed: leave those to our own curve.
            if !(x1 > 1e-6 && x2 < 1.0 - 1e-6 && x1 <= 1.0 && x2 >= 0.0) || dur <= 0.0 {
                return None;
            }
            let per_second = dv / dur;
            ka.out_interp = Interp::Bezier;
            ka.out_ease = vec![Ease { speed: y1 / x1 * per_second, influence: x1 }];
            kb.in_interp = Interp::Bezier;
            kb.in_ease = vec![Ease { speed: (1.0 - y2) / (1.0 - x2) * per_second, influence: 1.0 - x2 }];
        }
        _ => return None,
    }
    match evaluate(&[ka, kb], tick(t), false)? {
        Value::Scalar(v) => Some(v),
        _ => None,
    }
}
