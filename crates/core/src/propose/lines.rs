//! Works out where the lines with a path go.

use super::refusal::{self, Refusal};
use super::work::{PendingPath, Work};
use super::{Edit, Side, Stop};
use crate::model::{EdgeId, EdgePatch, Op, UNIT};
use crate::{ask, convert, kinds, steer};
use std::sync::Arc;

impl Work<'_> {
    /// Works out where the lines go, and notes what still passes behind something.
    pub(super) fn route_lines(&mut self, edits: &[Edit]) -> Result<Vec<String>, String> {
        let mut notes = Vec::new();
        for PendingPath {
            edge: id,
            stops,
            change,
        } in std::mem::take(&mut self.paths)
        {
            if self.gone_arrows.has.contains(&id) {
                continue;
            }
            let Some(edge) = self.diagram.find_edge(&id) else {
                continue;
            };
            let Some((start, end)) = self.diagram.ends(edge) else {
                continue;
            };
            let lost = [start, end].iter().any(|&node| {
                self.diagram
                    .ancestors(node)
                    .any(|holder| self.gone.has.contains(&holder))
            });
            if lost {
                continue;
            }
            stops
                .iter()
                .map(|stop| self.stop_at(edge, stop))
                .collect::<Result<Vec<_>, _>>()
                .and_then(|via| {
                    let v = EdgePatch::new().via(Some(via.into()));
                    self.run(vec![Op::eset(Arc::clone(&id), v)])
                })
                .map_err(|why| refusal::refused(change, edits[change].action(), &why))?;
            let over: Vec<String> = steer::behind(&self.diagram, edge)
                .into_iter()
                .filter(|node| !self.gone.has.contains(node))
                .map(|node| ask::tag(&self.diagram, node))
                .collect();
            if !over.is_empty() {
                notes.push(format!(
                    "The arrow from {} to {} still passes behind {}.",
                    ask::tag(&self.diagram, start),
                    ask::tag(&self.diagram, end),
                    over.join(", ")
                ));
            }
        }
        Ok(notes)
    }

    /// A place on the way of an arrow, in the units its points are in.
    fn stop_at(&self, edge: EdgeId, stop: &Stop) -> Result<[f64; 2], Refusal> {
        let top = self.diagram.edge_top(edge).ok_or(Refusal::ArrowLostAnEnd)?;
        let (beside, side) = match stop {
            Stop::At { x, y } => {
                if !x.is_finite() || !y.is_finite() {
                    return Err(Refusal::BadPoint);
                }
                return Ok([*x, *y]);
            }
            Stop::Beside { beside, side } => (beside, side),
        };
        let diagram = &self.diagram;
        let node = self.get(beside)?;
        let Some(home) = diagram
            .up(node)
            .filter(|_| node != top && diagram.inside(node, top))
        else {
            return Err(Refusal::OutsideArrow {
                name: ask::tag(diagram, node),
                top: ask::tag(diagram, top),
            });
        };
        let away: [f64; 2] = match side {
            Side::Above => [0.0, -1.0],
            Side::Below => [0.0, 1.0],
            Side::Left => [-1.0, 0.0],
            Side::Right => [1.0, 0.0],
            Side::Other(text) => {
                return Err(Refusal::NotASide(text.clone()));
            }
        };
        let of = &diagram[node];
        // Halfway to whatever is next to it on that side, or a little way off.
        let mut room = UNIT * 0.026;
        for &kid in diagram.kids(home) {
            let other = &diagram[kid];
            if kid == node || kinds::is_leaf(other.kind) {
                continue;
            }
            let (gap, apart) = if away[0] == 0.0 {
                (
                    if away[1] > 0.0 {
                        other.y - of.y - of.h
                    } else {
                        of.y - other.y - other.h
                    },
                    other.x >= of.x + of.w || of.x >= other.x + other.w,
                )
            } else {
                (
                    if away[0] > 0.0 {
                        other.x - of.x - of.w
                    } else {
                        of.x - other.x - other.w
                    },
                    other.y >= of.y + of.h || of.y >= other.y + other.h,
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
        Ok(diagram
            .convert(at, home, top)
            .map(|v| convert::to_fixed(v, 3)))
    }
}
