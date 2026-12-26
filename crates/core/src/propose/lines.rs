//! Works out where the lines with a path go.

use std::sync::Arc;

use infinigram_draw::{Pt, pt};

use super::refusal::{ProposeError, Refusal};
use super::work::{PendingPath, Work};
use super::{Edit, Side, Stop};
use crate::model::{EdgeId, EdgePatch, Op, UNIT};
use crate::{ask, convert, steer};

impl Work<'_> {
    /// Works out where the lines go, and notes what still passes behind something.
    pub(super) fn route_lines(&mut self, edits: &[Edit]) -> Result<Vec<String>, ProposeError> {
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
                    self.run(vec![Op::set_edge(Arc::clone(&id), v)])
                })
                .map_err(|why| ProposeError::change(change, edits[change].action(), why))?;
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
    fn stop_at(&self, edge: EdgeId, stop: &Stop) -> Result<Pt, Refusal> {
        let top = self.diagram.edge_top(edge).ok_or(Refusal::ArrowLostAnEnd)?;
        let (beside, side) = match stop {
            Stop::At { x, y } => {
                if !x.is_finite() || !y.is_finite() {
                    return Err(Refusal::BadPoint);
                }
                return Ok(pt(*x, *y));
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
        let away = match side {
            Side::Above => pt(0.0, -1.0),
            Side::Below => pt(0.0, 1.0),
            Side::Left => pt(-1.0, 0.0),
            Side::Right => pt(1.0, 0.0),
            Side::Other(text) => {
                return Err(Refusal::NotASide(text.clone()));
            }
        };
        let of = &diagram[node];
        // Halfway to whatever is next to it on that side, or a little way off.
        let mut room = UNIT * 0.026;
        for &kid in diagram.kids(home) {
            let other = &diagram[kid];
            if kid == node || other.kind.is_leaf() {
                continue;
            }
            let (gap, apart) = if away.x == 0.0 {
                (
                    if away.y > 0.0 {
                        other.y - of.y - of.h
                    } else {
                        of.y - other.y - other.h
                    },
                    other.x >= of.x + of.w || of.x >= other.x + other.w,
                )
            } else {
                (
                    if away.x > 0.0 {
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
        let at = pt(
            of.x + of.w / 2.0 + away.x * (of.w / 2.0 + room),
            of.y + of.h / 2.0 + away.y * (of.h / 2.0 + room),
        );
        let Pt { x, y } = diagram.convert(at, home, top);
        Ok(pt(convert::to_fixed(x, 3), convert::to_fixed(y, 3)))
    }
}
