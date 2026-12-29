use crate::model::*;
use crate::prepare::Prepared;
pub(crate) fn ranked_moves(p: &Prepared, a: &[Assignment], seed: u64) -> Vec<(usize, usize)> {
    let mut cur = a.to_vec();
    let mut options = vec![];
    for (i, x) in a.iter().enumerate() {
        for &j in &p.fits[i] {
            if x.bay == j {
                continue;
            }
            cur[i].bay = j;
            let gain = p.blocks[i].bay_preferences[j] - p.blocks[i].bay_preferences[x.bay];
            let tie = (i * 37 + j * 17 + (seed as usize % a.len()) * 13) % a.len();
            options.push((p.score(&cur).objective, -gain, tie, i, j));
        }
        cur[i] = *x;
    }
    options.sort_by(|a, b| a.partial_cmp(b).unwrap());
    options.into_iter().map(|t| (t.3, t.4)).collect()
}
