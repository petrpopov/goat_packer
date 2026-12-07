//! Starting layouts for insertion. A high initial count is useful, but a layout one copy
//! behind can have room at a seam that a slightly denser lattice cannot recover.

use super::FULL_EFFORT;
use crate::pack::select::{Candidate, Member};
use std::collections::BTreeSet;

/// Starts in the original, count-first round robin.
const TOP_LAYOUTS: usize = 20;
/// A layout this many copies below the best count is not worth improving.
const SOURCE_SLACK: usize = 3;
/// Extra starts per member at full effort. These try a few different arrangements at the
/// runner-up count without paying for all the phases ahead of them in the usual ranking.
const EXTRA_PER_MEMBER: usize = 4;

/// The layouts to improve: the best of each member in turn (round robin over the members'
/// own rankings), so one member's near-identical phases do not crowd the others out. A
/// layout further than `SOURCE_SLACK` copies below the best count never gets there, and
/// `TOP_LAYOUTS` of these form the unchanged prefix. At higher effort a small, diverse
/// sample from one copy behind the leader follows it.
pub(super) fn top_sources(candidates: &[Candidate], effort: usize, cap: usize) -> Vec<&Candidate> {
    let mut order: Vec<&Candidate> = candidates.iter().collect();
    order.sort_by(|a, b| a.key.cmp(&b.key));
    let Some(best) = order.first().map(|c| c.key.count) else {
        return Vec::new();
    };
    let mut members: Vec<Member> = Vec::new();
    for c in &order {
        if !members.contains(&c.key.tie.member) {
            members.push(c.key.tie.member);
        }
    }
    let mut ranked: Vec<std::vec::IntoIter<&Candidate>> = members
        .iter()
        .map(|&m| {
            let own: Vec<&Candidate> = order
                .iter()
                .copied()
                .filter(|c| c.key.tie.member == m && c.key.count + SOURCE_SLACK >= best)
                .collect();
            own.into_iter()
        })
        .collect();
    let mut taken: Vec<&Candidate> = Vec::new();
    while taken.len() < TOP_LAYOUTS {
        let before = taken.len();
        for list in &mut ranked {
            taken.extend(list.next());
        }
        if taken.len() == before {
            break;
        }
    }
    taken.truncate(TOP_LAYOUTS);
    // Do not displace a baseline start: a near-identical phase can still grow differently.
    let extra = EXTRA_PER_MEMBER * effort.min(FULL_EFFORT) / FULL_EFFORT;
    if best > 1 && (cap == 0 || best < cap) && extra > 0 && taken.len() == TOP_LAYOUTS {
        add_runners_up(&mut taken, &order, &members, best - 1, extra);
    }
    taken
}

/// For the extra starts only, group similar phases: the same anchor and the same number of
/// copies of each rotation in each quarter of the layout. Adjacent pixel phases often move
/// no copies between quarters. This is a diversity heuristic, never
/// a test of layout equality or legality. First in rank order represents each group.
fn distribution(c: &Candidate) -> (Option<usize>, Vec<[usize; 4]>) {
    let (xmin, ymin, xmax, ymax) = c.placements.iter().fold(
        (i32::MAX, i32::MAX, i32::MIN, i32::MIN),
        |(x0, y0, x1, y1), p| (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y)),
    );
    let mut counts = vec![[0; 4]; c.placements.iter().map(|p| p.class + 1).max().unwrap_or(0)];
    for p in &c.placements {
        let right = i64::from(p.x) * 2 > i64::from(xmin) + i64::from(xmax);
        let top = i64::from(p.y) * 2 > i64::from(ymin) + i64::from(ymax);
        counts[p.class][usize::from(right) + 2 * usize::from(top)] += 1;
    }
    (c.anchor, counts)
}

fn add_runners_up<'a>(
    taken: &mut Vec<&'a Candidate>,
    ranked: &[&'a Candidate],
    members: &[Member],
    count: usize,
    extra: usize,
) {
    let mut rounds = vec![Vec::new(); extra];
    for &member in members {
        let eligible = |c: &&Candidate| c.key.count == count && c.key.tie.member == member;
        let mut seen: BTreeSet<_> = taken
            .iter()
            .copied()
            .filter(eligible)
            .map(distribution)
            .collect();
        let new = ranked
            .iter()
            .copied()
            .filter(eligible)
            .filter(|c| seen.insert(distribution(c)));
        for (round, c) in rounds.iter_mut().zip(new) {
            round.push(c);
        }
    }
    // One representative of each member before its second: more effort extends the prefix.
    taken.extend(rounds.into_iter().flatten());
}
