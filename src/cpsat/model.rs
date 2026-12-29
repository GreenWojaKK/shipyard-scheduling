use super::proto::*;

type Terms = Vec<(i32, i64)>;
pub(crate) const INF: i64 = i64::MAX;

impl Model {
    pub(crate) fn var(&mut self, l: i64, h: i64) -> i32 {
        let k = self.vars.len() as i32;
        self.vars.push(Variable { domain: vec![l, h] });
        k
    }
    pub(crate) fn bit(&mut self) -> i32 {
        self.var(0, 1)
    }
    pub(crate) fn hint(&mut self, x: i32, value: i64) {
        let h = self.hint.get_or_insert_default();
        h.vars.push(x);
        h.values.push(value);
    }
    pub(crate) fn constraint(&mut self, terms: Terms, lo: i64, hi: i64, when: &[i32]) {
        let (vars, coeffs) = terms.into_iter().unzip();
        self.constraints.push(Constraint {
            enforcement: when.to_vec(),
            linear: Some(Linear {
                vars,
                coeffs,
                domain: vec![lo, hi],
            }),
        })
    }
    pub(crate) fn exactly_one(&mut self, terms: &[i32]) {
        self.constraint(terms.iter().map(|&v| (v, 1)).collect(), 1, 1, &[])
    }
    pub(crate) fn minimize(&mut self, terms: Terms) {
        let (vars, coeffs) = terms.into_iter().filter(|t| t.1 != 0).unzip();
        self.objective = Some(Objective { vars, coeffs })
    }
    pub(crate) fn balance(
        &mut self,
        loads: Vec<Terms>,
        fixed: &[i64],
        w: i64,
        objective: &mut Terms,
    ) {
        let bound =
            loads.iter().flatten().map(|t| t.1.abs()).sum::<i64>() + fixed.iter().sum::<i64>() + 1;
        let vars = loads
            .into_iter()
            .enumerate()
            .map(|(i, mut row)| {
                let x = self.var(0, bound);
                row.push((x, -1));
                self.constraint(row, -fixed[i], -fixed[i], &[]);
                x
            })
            .collect::<Vec<_>>();
        let z = self.var(0, bound);
        for &a in &vars {
            for &b in &vars {
                if a != b {
                    self.constraint(vec![(z, 1), (a, -1), (b, 1)], 0, INF, &[]);
                }
            }
        }
        objective.push((z, w));
    }
}
