//! Works out where the lines with a path go.

use super::refusal::{self, Refusal};
use super::work::{PendingPath, Work};
use super::{Edit, Side, Stop};
use crate::model::{EdgeId, EdgePatch, Op, UNIT};
use crate::{ask, convert, kinds, steer};

impl Work<'_> {
    /// Works out where the lines go, and notes what still passes behind something.
    pub(super) fn route_lines(&mut self, edits: &[Edit]) -> Result<Vec<String>, String> {
        let mut notes = Vec::new();
        for PendingPath {
            edge,
            stops,
            change,
        } in std::mem::take(&mut self.paths)
        {
            if self.gone_arrows.has.contains(&edge) {
                continue;
            }
            let Some(e) = self.d.find_edge(&edge) else {
                continue;
            };
            let Some((a, b)) = self.d.ends(e) else {
                continue;
            };
            let lost = [a, b]
                .iter()
                .any(|&n| self.d.ancestors(n).any(|q| self.gone.has.contains(&q)));
            if lost {
                continue;
            }
            stops
                .iter()
                .map(|s| self.stop_at(e, s))
                .collect::<Result<Vec<_>, _>>()
                .and_then(|via| {
                    let v = EdgePatch::new().via(Some(via.into()));
                    self.run(vec![Op::eset(edge.clone(), v)])
                })
                .map_err(|why| refusal::refused(change, edits[change].action(), &why))?;
            let over: Vec<String> = steer::behind(&self.d, e)
                .into_iter()
                .filter(|n| !self.gone.has.contains(n))
                .map(|n| ask::tag(&self.d, n))
                .collect();
            if !over.is_empty() {
                notes.push(format!(
                    "The arrow from {} to {} still passes behind {}.",
                    ask::tag(&self.d, a),
                    ask::tag(&self.d, b),
                    over.join(", ")
                ));
            }
        }
        Ok(notes)
    }

    /// A place on the way of an arrow, in the units its points are in.
    fn stop_at(&self, e: EdgeId, s: &Stop) -> Result<[f64; 2], Refusal> {
        let top = self.d.edge_top(e).ok_or(Refusal::ArrowLostAnEnd)?;
        let (beside, side) = match s {
            Stop::At { x, y } => {
                if !x.is_finite() || !y.is_finite() {
                    return Err(Refusal::BadPoint);
                }
                return Ok([*x, *y]);
            }
            Stop::Beside { beside, side } => (beside, side),
        };
        let d = &self.d;
        let n = self.get(beside)?;
        let Some(p) = d.up(n).filter(|_| n != top && d.inside(n, top)) else {
            return Err(Refusal::OutsideArrow {
                name: ask::tag(d, n),
                top: ask::tag(d, top),
            });
        };
        let away: [f64; 2] = match side {
            Side::Above => [0.0, -1.0],
            Side::Below => [0.0, 1.0],
            Side::Left => [-1.0, 0.0],
            Side::Right => [1.0, 0.0],
            Side::Other(s) => {
                return Err(Refusal::NotASide(s.clone()));
            }
        };
        let of = &d[n];
        // Halfway to whatever is next to it on that side, or a little way off.
        let mut room = UNIT * 0.026;
        for &k in d.kids(p) {
            let other = &d[k];
            if k == n || kinds::is_leaf(other.kind) {
                continue;
            }
            let (gap, apart) = if away[0] != 0.0 {
                (
                    if away[0] > 0.0 {
                        other.x - of.x - of.w
                    } else {
                        of.x - other.x - other.w
                    },
                    other.y >= of.y + of.h || of.y >= other.y + other.h,
                )
            } else {
                (
                    if away[1] > 0.0 {
                        other.y - of.y - of.h
                    } else {
                        of.y - other.y - other.h
                    },
                    other.x >= of.x + of.w || of.x >= other.x + other.w,
                )
            };
            if !apart && gap > 0.0 {
                room = f64::min(room, gap / 2.0);
            }
        }
        let at = [
            of.x + of.w / 2.0 + away[0] * (of.w / 2.0 + room),
            of.y + of.h / 2.0 + away[1] * (of.h / 2.0 + room),
        ];
        Ok(d.convert(at, p, top).map(|v| convert::to_fixed(v, 3)))
    }
}
