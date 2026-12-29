use crate::worker::*;

pub fn run(w: &mut Worker, l: Budget) {
    let mut ids: Vec<_> = (0..w.problem.blocks.len()).collect();
    ids.sort_by_key(|&i| std::cmp::Reverse(w.best.layout[i].exit - w.problem.blocks[i].due_date));
    for i in ids {
        if !w.available(l) {
            break;
        }
        let a = w.best.layout.clone();
        if a[i].exit <= w.problem.blocks[i].due_date && w.problem.blocks[i].penalty(a[i].bay) == 0.
        {
            continue;
        }
        if let Some(next) = w.reinsert(l, &[i], &a, &[]) {
            w.offer(&next, "reinsertion_sweep");
        }
    }
    w.progress("reinsertion_sweep")
}
