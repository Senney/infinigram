//! Makes a failing case smaller while it goes on failing in the same way.

use serde_json::Value;

use crate::case::Case;
use crate::check::{self, Failure};

/// How many smaller cases are tried at most.
const TRIES: usize = 600;

/// One place in a JSON value: the keys and positions that lead to it.
type Way = Vec<Key>;

#[derive(Clone)]
enum Key {
    Name(String),
    At(usize),
}

fn reach<'a>(v: &'a mut Value, way: &[Key]) -> Option<&'a mut Value> {
    way.iter().try_fold(v, |v, key| match key {
        Key::Name(k) => v.get_mut(k),
        Key::At(i) => v.get_mut(i),
    })
}

fn ways(v: &Value, here: &mut Way, wanted: &dyn Fn(&Value) -> bool, out: &mut Vec<Way>) {
    if wanted(v) {
        out.push(here.clone());
    }
    match v {
        Value::Array(list) => {
            for (i, v) in list.iter().enumerate() {
                here.push(Key::At(i));
                ways(v, here, wanted, out);
                here.pop();
            }
        }
        Value::Object(map) => {
            for (k, v) in map {
                here.push(Key::Name(k.clone()));
                ways(v, here, wanted, out);
                here.pop();
            }
        }
        _ => {}
    }
}

fn all(v: &Value, wanted: impl Fn(&Value) -> bool) -> Vec<Way> {
    let mut out = Vec::new();
    ways(v, &mut Vec::new(), &wanted, &mut out);
    out
}

struct Shrinker<'test> {
    best: Value,
    left: usize,
    fails: &'test mut dyn FnMut(&Case) -> bool,
}

impl Shrinker<'_> {
    /// Keeps the change if the case still fails.
    fn keep(&mut self, change: impl FnOnce(&mut Value)) -> bool {
        if self.left == 0 {
            return false;
        }
        let mut next = self.best.clone();
        change(&mut next);
        if next == self.best {
            return false;
        }
        let Ok(case) = serde_json::from_value::<Case>(next.clone()) else {
            return false;
        };
        self.left -= 1;
        let still = (self.fails)(&case);
        if still {
            self.best = next;
        }
        still
    }

    /// Takes things out of lists, many at a time first.
    fn lists(&mut self) -> bool {
        let mut any = false;
        for way in all(&self.best, |v| v.as_array().is_some_and(|l| !l.is_empty())) {
            let len = |v: &mut Value| reach(v, &way).and_then(|v| Some(v.as_array()?.len()));
            let Some(mut many) = len(&mut self.best) else {
                continue;
            };
            while many > 0 {
                let mut at = 0;
                while at < len(&mut self.best).unwrap_or(0) {
                    let gone = self.keep(|v| {
                        if let Some(Value::Array(l)) = reach(v, &way) {
                            l.drain(at..(at + many).min(l.len()));
                        }
                    });
                    any |= gone;
                    if !gone {
                        at += many;
                    }
                }
                many /= 2;
            }
            // A box that only holds the one that matters.
            while self.keep(|v| {
                if let Some(Value::Array(l)) = reach(v, &way)
                    && let [only] = l.as_slice()
                    && let Some(kids) = only.get("kids").and_then(Value::as_array)
                    && !kids.is_empty()
                {
                    *l = kids.clone();
                }
            }) {
                any = true;
            }
        }
        any
    }

    /// Leaves out what a box or arrow need not have.
    fn keys(&mut self) -> bool {
        let mut any = false;
        for way in all(&self.best, Value::is_object) {
            let Some(Value::Object(map)) = reach(&mut self.best, &way) else {
                continue;
            };
            let keys: Vec<String> = map.keys().cloned().collect();
            for key in keys {
                any |= self.keep(|v| {
                    if let Some(Value::Object(map)) = reach(v, &way) {
                        map.remove(&key);
                    }
                });
            }
        }
        any
    }

    /// Rounder numbers and shorter texts.
    fn values(&mut self) -> bool {
        let mut any = false;
        for way in all(&self.best, |v| v.is_f64() || v.is_string()) {
            let Some(old) = reach(&mut self.best, &way).cloned() else {
                continue;
            };
            let mut simpler: Vec<Value> = Vec::new();
            if let Some(v) = old.as_f64() {
                let tens = 10f64.powf(v.abs().max(1e-9).log10().floor());
                simpler.extend(
                    [
                        0.0,
                        1.0,
                        (v / tens).round() * tens,
                        v.round(),
                        (v * 10.0).round() / 10.0,
                    ]
                    .map(Value::from),
                );
            } else if let Some(s) = old.as_str().filter(|s| !s.starts_with("data:")) {
                let n = s.chars().count();
                simpler.extend(
                    [1, n / 2, n.saturating_sub(1)]
                        .map(|n| Value::from(s.chars().take(n).collect::<String>())),
                );
            }
            for new in simpler {
                if self.keep(|v| {
                    if let Some(at) = reach(v, &way) {
                        *at = new;
                    }
                }) {
                    any = true;
                    break;
                }
            }
        }
        any
    }
}

/// The smallest case found that breaks the same rule.
///
/// # Panics
/// Not for a case that was made or read: every case is JSON.
#[must_use]
pub fn shrink(case: &Case, failure: &Failure) -> Case {
    smallest(case, &mut |c| {
        check::check(c).is_err_and(|f| f.rule == failure.rule)
    })
}

/// The smallest case found for which `fails` still holds.
fn smallest(case: &Case, fails: &mut dyn FnMut(&Case) -> bool) -> Case {
    let mut shrinker = Shrinker {
        best: serde_json::to_value(case).expect("a case is JSON"),
        left: TRIES,
        fails,
    };
    while shrinker.left > 0 && (shrinker.lists() | shrinker.keys() | shrinker.values()) {}
    serde_json::from_value(shrinker.best).expect("only cases are kept")
}
