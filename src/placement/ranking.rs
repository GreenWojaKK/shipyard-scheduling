use super::insertion::Insertion;
use crate::geometry::Pose;

// Insertion compares the changed bay with its peers. The final objective
// compares all bays and rounds down the spread.
impl Insertion<'_> {
    fn imbalance(&self, bay: usize) -> f64 {
        let p = self.problem;
        let new_load = self.loads[bay] + p.blocks[self.id].workload;
        self.loads
            .iter()
            .enumerate()
            .filter(|&(i, _)| i != bay)
            .map(|(i, load)| (p.scale[bay] * new_load - p.scale[i] * load).abs())
            .fold(0., f64::max)
    }
    pub(super) fn base_score(&self, bay: usize) -> f64 {
        let p = self.problem;
        p.weights.w2 * self.imbalance(bay) + p.weights.w3 * p.blocks[self.id].penalty(bay)
    }

    fn deviation(&self, entry: i64) -> f64 {
        self.target.map_or(0., |t| {
            0.3 * self.problem.weights.w1.max(0.) * (entry - t).abs() as f64
        })
    }
    pub(super) fn exact_score(&self, bay: usize, pose: Pose, entry: i64, exit: i64) -> f64 {
        let p = self.problem;
        let block = &p.blocks[self.id];
        p.weights.w1 * (exit - block.due_date).max(0) as f64
            + p.weights.w2 * self.imbalance(bay)
            + p.weights.w3 * block.penalty(bay)
            + 1e-4 * p.shapes.bounds(pose)[3]
            + 1e-6 * entry as f64
            + self.deviation(entry)
    }

    pub(super) fn estimates(
        &self,
        base: f64,
        bottom: f64,
        intervals: &mut [(i64, i64)],
        nesting: bool,
    ) -> (f64, f64) {
        let p = self.problem;
        let block = &p.blocks[self.id];
        intervals.sort_unstable();
        let score = |skip_covering: bool| {
            let mut t = self.release;
            for &(s, f) in intervals.iter() {
                if skip_covering && s <= self.release && self.release + block.processing_time <= f {
                    continue;
                }
                if t + block.processing_time <= s {
                    break;
                }
                t = t.max(f);
            }
            base + p.weights.w1 * (t + block.processing_time - block.due_date).max(0) as f64
                + 1e-4 * bottom
                + 1e-6 * t as f64
                + self.deviation(t)
        };
        let normal = score(false);
        (
            normal,
            if nesting && !intervals.is_empty() {
                score(true)
            } else {
                normal
            },
        )
    }
}

pub(super) fn select(
    scores: &[f64],
    optimistic: &[f64],
    top_k: usize,
    nesting_top_k: usize,
) -> Vec<usize> {
    let mut result = topk_scores(scores, top_k);
    if nesting_top_k > 0 {
        for i in topk_nest(scores, optimistic, nesting_top_k) {
            if !result.contains(&i) {
                result.push(i)
            }
        }
    }
    result
}

/// Top-k score indices ordered by `(score, index)` without sorting the whole grid.
/// `top_k` and `nesting_top_k` are small (normally 8 and 4), so a sorted prefix
/// costs O(n*k).
fn topk_scores(vals: &[f64], k: usize) -> Vec<usize> {
    let k = k.min(vals.len());
    let mut best: Vec<usize> = Vec::with_capacity(k);
    for i in 0..vals.len() {
        let mut lo = 0usize;
        let mut hi = best.len();
        while lo < hi {
            let mid = (lo + hi) / 2;
            let j = best[mid];
            if vals[j] < vals[i] || (vals[j] == vals[i] && j < i) {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        if lo < k {
            best.insert(lo, i);
            if best.len() > k {
                best.pop();
            }
        }
    }
    best
}

/// Top-k nesting candidates whose optimistic score beats the normal score,
/// ordered by `(optimistic_score, normal_score, index)`.
fn topk_nest(scores: &[f64], optimistic: &[f64], k: usize) -> Vec<usize> {
    let mut best: Vec<usize> = Vec::with_capacity(k.min(scores.len()));
    for i in 0..scores.len() {
        if optimistic[i] >= scores[i] - 1e-9 {
            continue;
        }
        let mut lo = 0usize;
        let mut hi = best.len();
        while lo < hi {
            let mid = (lo + hi) / 2;
            let j = best[mid];
            let before = optimistic[j] < optimistic[i]
                || (optimistic[j] == optimistic[i]
                    && (scores[j] < scores[i] || (scores[j] == scores[i] && j < i)));
            if before {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        if lo < k {
            best.insert(lo, i);
            if best.len() > k {
                best.pop();
            }
        }
    }
    best
}
