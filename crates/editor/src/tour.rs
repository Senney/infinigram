//! A visit of a few levels, one flight after another.

use infinigram_core::kinds;
use infinigram_core::model::BoxId;

use crate::Editor;

/// A level-by-level visit that is under way.
pub(crate) struct Tour {
    /// Boxes still to visit, the next one last.
    pub stops: Vec<String>,
    /// When to set off again. `None` while flying.
    pub at: Option<f64>,
}

impl Editor {
    pub(crate) fn tour_on(&mut self, now: f64) {
        if self.flight.is_some() {
            return;
        }
        let Some(tour) = &mut self.tour else { return };
        match tour.at {
            None => tour.at = Some(now + 1100.0),
            Some(at) if now >= at => {
                tour.at = None;
                match tour.stops.pop() {
                    Some(id) => match self.store.diagram().find(&id) {
                        Some(n) => self.takeoff(n),
                        None => self.tour = None,
                    },
                    None => self.tour = None,
                }
            }
            Some(_) => {}
        }
    }

    /// Visits a few levels, deepest first where the diagram is fullest.
    pub(crate) fn start_tour(&mut self) {
        const SAMPLE: [&str; 11] = [
            "root",
            "orders",
            "checkout",
            "OrderService",
            "place",
            "st3",
            "root",
            "ordersdb",
            "t_orders",
            "status",
            "root",
        ];
        self.stop();
        self.select(&[], None);
        let d = self.store.diagram();
        let mut stops: Vec<String> = SAMPLE
            .iter()
            .filter(|id| d.find(id).is_some())
            .map(|&id| id.to_owned())
            .collect();
        if stops.len() < SAMPLE.len() {
            let id = |n: BoxId| d[n].id.to_string();
            stops = vec![id(d.root())];
            let mut n = d.root();
            loop {
                let mut busiest: Option<BoxId> = None;
                for &k in d.kids(n) {
                    let wider = busiest.is_none_or(|b| d.kids(k).len() > d.kids(b).len());
                    if !kinds::is_leaf(d[k].kind) && wider {
                        busiest = Some(k);
                    }
                }
                let Some(k) = busiest else { break };
                n = k;
                stops.push(id(n));
            }
            stops.push(id(d.root()));
        }
        stops.reverse();
        let Some(first) = stops.pop().and_then(|id| d.find(&id)) else {
            return;
        };
        self.takeoff(first);
        self.tour = Some(Tour { stops, at: None });
    }
}
