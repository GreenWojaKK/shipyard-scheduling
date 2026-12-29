// Default optimize parameters from tishii24/ogc2026 (MIT). See LICENSE.
use super::random::Random;

#[derive(Clone, Copy)]
#[repr(usize)]
pub(super) enum InsertAnchor {
    BottomLeft,
    BottomRight,
    TopLeft,
    TopRight,
}

#[derive(Clone, Debug)]
pub(super) struct InsertParams {
    pub(super) y_buffer: usize,
    pub(super) anchor_randomness: f64,
    pub(super) candidate_top_k: usize,
    pub(super) candidate_select_p: f64,
}

pub(super) struct ReconstructNeighborParams {
    pub(super) remove_count: UsizeRangeDistribution,
    pub(super) remove_pool_factor: usize,
    pub(super) remove_blocks_per_seed: UsizeRangeDistribution,
    pub(super) remove_entry_base_interval_weights: [f64; 5],
    pub(super) remove_entry_seed_candidate_count: usize,
    pub(super) remove_seed_method_weights: RemoveSeedMethodWeights,
    pub(super) remove_fluidity_slack_weight_range: (f64, f64),
    pub(super) remove_fluidity_pref_spread_weight_range: (f64, f64),
    pub(super) remove_x_distance_weight_range: (f64, f64),
    pub(super) remove_y_distance_weight_range: (f64, f64),
    pub(super) remove_t_distance_weight_range: (f64, f64),
    pub(super) remove_distance_power_range: (f64, f64),
    pub(super) volume_weight_range: (f64, f64),
    pub(super) pref_spread_weight_range: (f64, f64),
    pub(super) limit_time_urgency_weight_range: (f64, f64),
    pub(super) slack_tightness_weight_range: (f64, f64),
    pub(super) current_penalty_weight_range: (f64, f64),
    pub(super) order_random_weight_range: (f64, f64),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct UsizeRangeDistribution {
    pub(super) range: (usize, usize),
    pub(super) power: f64,
}

impl UsizeRangeDistribution {
    pub(super) fn sample(&self, rng: &mut impl Random) -> usize {
        rng.gen_range_lower(self.range.0, self.range.1 + 1, self.power)
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ShiftNeighborParams {
    pub(super) dy_range: (i64, i64),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct RotateNeighborParams {
    pub(super) dy_range: (i64, i64),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct RemoveSeedMethodWeights {
    pub(super) badness: f64,
    pub(super) fluidity: f64,
    pub(super) random: f64,
}

pub(super) const ANCHORS: [InsertAnchor; 4] = [
    InsertAnchor::BottomLeft,
    InsertAnchor::BottomRight,
    InsertAnchor::TopLeft,
    InsertAnchor::TopRight,
];
pub(super) const INSERT: InsertParams = InsertParams {
    y_buffer: 10,
    anchor_randomness: 0.2,
    candidate_top_k: 4,
    candidate_select_p: 0.7,
};
pub(super) const RECONSTRUCT: ReconstructNeighborParams = ReconstructNeighborParams {
    remove_count: UsizeRangeDistribution {
        range: (7, 13),
        power: 2.,
    },
    remove_blocks_per_seed: UsizeRangeDistribution {
        range: (1, 4),
        power: 1.,
    },
    remove_pool_factor: 1,
    remove_entry_base_interval_weights: [0., 0., 1., 1., 1.],
    remove_entry_seed_candidate_count: 5,
    remove_seed_method_weights: RemoveSeedMethodWeights {
        badness: 1.,
        fluidity: 1.,
        random: 2.,
    },
    remove_fluidity_slack_weight_range: (0.5, 2.),
    remove_fluidity_pref_spread_weight_range: (0.5, 2.),
    remove_x_distance_weight_range: (0.1, 4.),
    remove_y_distance_weight_range: (0.001, 0.002),
    remove_t_distance_weight_range: (0.5, 1.5),
    remove_distance_power_range: (2., 4.),
    volume_weight_range: (0.5, 2.),
    pref_spread_weight_range: (0., 0.3),
    limit_time_urgency_weight_range: (0.5, 2.),
    current_penalty_weight_range: (0., 2.),
    order_random_weight_range: (0., 0.3),
    slack_tightness_weight_range: (0., 0.3),
};
