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
                        Some(node) => self.takeoff(node),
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
        let diagram = self.store.diagram();
        let mut stops: Vec<String> = SAMPLE
            .iter()
            .filter(|id| diagram.find(id).is_some())
            .map(|&id| id.to_owned())
            .collect();
        if stops.len() < SAMPLE.len() {
            let id = |node: BoxId| diagram[node].id.to_string();
            stops = vec![id(diagram.root())];
            let mut node = diagram.root();
            loop {
                let mut busiest: Option<BoxId> = None;
                for &k in diagram.kids(node) {
                    let wider =
                        busiest.is_none_or(|b| diagram.kids(k).len() > diagram.kids(b).len());
                    if !kinds::is_leaf(diagram[k].kind) && wider {
                        busiest = Some(k);
                    }
                }
                let Some(k) = busiest else { break };
                node = k;
                stops.push(id(node));
            }
            stops.push(id(diagram.root()));
        }
        stops.reverse();
        let Some(first) = stops.pop().and_then(|id| diagram.find(&id)) else {
            return;
        };
        self.takeoff(first);
        self.tour = Some(Tour { stops, at: None });
    }
}
