//! What would help where a rule wants a row and there is none: each way is worked out before anybody is told to take it.
//! Specification: `docs/specs/element-screws.md`, section 5.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_timber::screw_rows::{Ask, Found, Kept, Lack, ScrewRows, thinner};
use frato_timber::{ElementId, HoldingScrew, JointId};
use frato_wall::{ScrewRule, Situation};

use crate::constructions::Construction;
use crate::doc::Doc;
use crate::element_screws::{Around, PARALLEL, Placed, asked_row, row_rule};
use crate::screw_wants::Want;

/// Another rule with which there is a row at this place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Way {
    pub rule: ScrewRule,
    pub screw: HoldingScrew,
    /// The wall can have it for all such places, and none of them loses its screws.
    pub is_for_all: bool,
}

/// What came of the ways that were tried at one place.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Tried {
    pub is_any: bool,
    /// There are screws at this place, only not everywhere.
    pub is_partly: bool,
    /// The program finds a length where the one that was given does not fit.
    pub is_free: bool,
    /// From the other side, or why not. None if there is no other side or nobody tried.
    pub other: Option<Result<Way, Lack>>,
    /// With a thinner screw. The outer one is None if nobody tried.
    pub thinner: Option<Option<Way>>,
    /// With a thinner screw from the other side, where neither alone is enough. The outer one is None if nobody tried.
    pub both: Option<Option<Way>>,
    /// One of the timbers of the floor runs along the wall.
    pub has_rim: bool,
}

/// All that is needed to try something.
pub(crate) struct Tries<'a, 'm> {
    pub doc: &'m Doc,
    pub around: &'a Around,
    pub wants: &'a [(&'m Construction, &'m Want)],
    pub known: &'a BTreeMap<String, Arc<Kept>>,
    /// What was tried, for the next change.
    pub kept: &'a mut BTreeMap<String, Arc<Kept>>,
    /// The rows that stand already.
    pub rows: &'a BTreeMap<String, Placed<'m>>,
    /// What came of a rule for all places of a wall.
    pub for_all: &'a mut Vec<(u32, Situation, ScrewRule, bool)>,
}

fn is_whole(found: &Found) -> bool {
    !found.rows.is_empty() && found.lacks.is_empty()
}

impl<'m> Tries<'_, 'm> {
    fn ask(
        &self,
        (construction, want): (&'m Construction, &'m Want),
        rule: ScrewRule,
    ) -> Option<Ask> {
        let want = Want {
            rule,
            ..want.clone()
        };
        asked_row(self.doc, construction, &want, self.around)
    }

    /// What this rule gives at one place.
    fn look(
        &mut self,
        finder: &ScrewRows<'_>,
        place: (&'m Construction, &'m Want),
        rule: ScrewRule,
    ) -> Option<Arc<Kept>> {
        let ask = self.ask(place, rule)?;
        let side = if rule.is_from_other { "other" } else { "usual" };
        let length = rule.length.map_or(String::new(), |own| format!("x{own}"));
        let key = format!("{}?{side} {}{length}", place.1.key, rule.diameter);
        let known = self.kept.get(&key).or_else(|| self.known.get(&key));
        let own = finder.look_again(ask, row_rule(&rule), known);
        self.kept.insert(key, Arc::clone(&own));
        Some(own)
    }

    /// Whether a wall can have the rule wherever it has this one now, without a loss.
    fn is_for_all(
        &mut self,
        finder: &mut ScrewRows<'_>,
        want: &Want,
        change: impl Fn(&ScrewRule) -> ScrewRule,
    ) -> bool {
        let rule = change(&want.rule);
        let mut known = self.for_all.iter();
        let known = known.find(|own| (own.0, own.1, own.2) == (want.by, want.situation, rule));
        if let Some(own) = known {
            return own.3;
        }
        let of_wall = |own: &&(&'m Construction, &'m Want)| {
            (own.1.by, own.1.situation, own.1.rule) == (want.by, want.situation, want.rule)
        };
        let all: Vec<_> = self.wants.iter().filter(of_wall).copied().collect();
        let mut is_all = true;
        for place in all {
            let new = self.look(finder, place, rule);
            let is_there = new.as_ref().is_some_and(|own| is_whole(&own.found));
            if !is_there {
                let now = self.look(finder, place, want.rule);
                if now.is_some_and(|own| is_whole(&own.found)) {
                    is_all = false;
                    break;
                }
            }
            for row in new.iter().flat_map(|own| &own.found.rows) {
                finder.place(row);
            }
        }
        self.for_all.push((want.by, want.situation, rule, is_all));
        is_all
    }

    /// The thickest screw below the one of this rule that fits here, best one that fits at all such places of the wall.
    fn with_thinner(
        &mut self,
        finder: &mut ScrewRows<'_>,
        place: (&'m Construction, &'m Want),
        from: ScrewRule,
    ) -> Option<Way> {
        let mut best: Option<Way> = None;
        for diameter in thinner(from.diameter) {
            let rule = ScrewRule {
                diameter,
                length: None,
                ..from
            };
            let Some(own) = self.look(finder, place, rule) else {
                continue;
            };
            let Some(row) = own.found.rows.first().filter(|_| is_whole(&own.found)) else {
                continue;
            };
            let way = Way {
                rule,
                screw: HoldingScrew {
                    diameter,
                    length: row.length,
                },
                is_for_all: self.is_for_all(finder, place.1, |_| rule),
            };
            if way.is_for_all {
                return Some(way);
            }
            best = best.or(Some(way));
        }
        best
    }

    /// Tries what could help at a place where these are missing. The finder is afterwards as it was.
    pub fn of(
        &mut self,
        finder: &mut ScrewRows<'_>,
        place: (&'m Construction, &'m Want),
        found: &Found,
        is_partly: bool,
    ) -> Tried {
        let (construction, want) = place;
        let is_batten = Situation::BATTENS.contains(&want.situation);
        let is = |lack: fn(&Lack) -> bool| found.lacks.iter().any(lack);
        let is_any = is(|lack| {
            !matches!(
                lack,
                Lack::NoSecond | Lack::Apart(_) | Lack::Thick(_) | Lack::TooMany
            )
        });
        let mut tried = Tried {
            is_any,
            is_partly,
            has_rim: self.has_rim(construction, want),
            ..Tried::default()
        };
        if !is_any {
            return tried;
        }
        let before = finder.placed();
        // Those of the same wall go with it.
        let own = self
            .rows
            .values()
            .filter(|own| (own.want.by, own.want.situation) == (want.by, want.situation));
        for own in own {
            finder.lift(&own.row);
        }
        let free = |rule: &ScrewRule| ScrewRule {
            length: None,
            ..*rule
        };
        if want.rule.length.is_some() {
            let own = self.look(finder, place, free(&want.rule));
            tried.is_free = own.is_some_and(|own| is_whole(&own.found));
        }
        let is_level = matches!(want.situation, Situation::Foot | Situation::Head);
        if !is_batten && (!is_level || is(|lack| matches!(lack, Lack::Blocked(_)))) {
            let turned = |rule: &ScrewRule| ScrewRule {
                is_from_other: !rule.is_from_other,
                ..*rule
            };
            let rule = free(&turned(&want.rule));
            tried.other = self.look(finder, place, rule).and_then(|own| {
                let row = own.found.rows.first().filter(|_| is_whole(&own.found));
                match (row, own.found.lacks.first()) {
                    (Some(row), _) => Some(Ok(Way {
                        rule,
                        screw: HoldingScrew {
                            diameter: rule.diameter,
                            length: row.length,
                        },
                        is_for_all: false,
                    })),
                    (None, lack) => Some(Err(*lack?)),
                }
            });
            if let Some(Ok(way)) = &mut tried.other {
                way.is_for_all = self.is_for_all(finder, want, turned);
            }
        }
        // At an angle no other screw helps.
        if !is_batten && !is(|lack| matches!(lack, Lack::Slant(_))) {
            let best = self.with_thinner(finder, place, want.rule);
            let is_open = |way: Option<&Way>| way.is_none_or(|way| !way.is_for_all);
            let has_side = match &tried.other {
                Some(Ok(way)) => !way.is_for_all,
                Some(Err(lack)) => !matches!(lack, Lack::Slant(_)),
                None => false,
            };
            if has_side && is_open(best.as_ref()) {
                let turned = ScrewRule {
                    is_from_other: !want.rule.is_from_other,
                    ..want.rule
                };
                tried.both = Some(self.with_thinner(finder, place, turned));
            }
            tried.thinner = Some(best);
        }
        finder.put_back(before);
        tried
    }

    /// Whether a timber of the floor runs along below or above the plate.
    fn has_rim(&self, construction: &Construction, want: &Want) -> bool {
        if !matches!(want.situation, Situation::Foot | Situation::Head) {
            return false;
        }
        let Some(ask) = asked_row(self.doc, construction, want, self.around) else {
            return false;
        };
        let keys = want.first.iter().chain(&want.second);
        let own: BTreeSet<ElementId> = keys.filter_map(|key| construction.part(key)).collect();
        let along = want.along.normalize_or_zero();
        let mut others = ask.first.iter().chain(&ask.second);
        others.any(|id| {
            let element = self.doc.model.element(*id);
            !own.contains(id)
                && element.is_some_and(|own| own.frame.x().dot(along).abs() > PARALLEL)
        })
    }
}

/// The timbers that are held together by screws, brackets or other steel parts which no rule set.
pub(crate) struct HeldByHand(Vec<BTreeSet<ElementId>>);

impl HeldByHand {
    pub fn of(doc: &Doc, by_rule: &BTreeSet<JointId>) -> Self {
        let joints = doc.model.joints();
        let own = joints.filter(|joint| {
            joint.enabled && joint.params.is_hardware() && !by_rule.contains(&joint.id)
        });
        Self(
            own.map(|own| own.elements().into_iter().collect())
                .collect(),
        )
    }

    /// Whether one of them goes through a timber of both.
    pub fn is_between(
        &self,
        one: impl Fn(ElementId) -> bool,
        other: impl Fn(ElementId) -> bool,
    ) -> bool {
        let mut all = self.0.iter();
        all.any(|own| own.iter().any(|id| one(*id)) && own.iter().any(|id| other(*id)))
    }
}
