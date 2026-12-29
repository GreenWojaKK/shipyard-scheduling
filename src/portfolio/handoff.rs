use crate::worker::{Budget, Handoff};
use std::{sync::mpsc, time::Duration};

#[derive(Clone, Copy)]
enum Payload {
    Plan { after_round: usize },
    Incumbent,
}

pub(super) struct Link {
    from: usize,
    to: usize,
    payload: Payload,
    time_only: bool,
}

impl Link {
    pub const fn plan(from: usize, to: usize, after_round: usize) -> Self {
        Self {
            from,
            to,
            payload: Payload::Plan { after_round },
            time_only: false,
        }
    }

    pub const fn incumbent(from: usize, to: usize) -> Self {
        Self {
            from,
            to,
            payload: Payload::Incumbent,
            time_only: false,
        }
    }

    pub const fn time_only(mut self) -> Self {
        self.time_only = true;
        self
    }
}

#[derive(Default)]
pub(super) struct Channels {
    pub inbox: Option<mpsc::Receiver<Handoff>>,
    pub incumbent: Option<mpsc::Sender<Handoff>>,
    pub plan: Option<crate::worker::PlanSender>,
}

pub(super) fn connect(links: &[Link], timed: bool) -> [Channels; 4] {
    let mut channels: [Channels; 4] = Default::default();
    for to in 0..channels.len() {
        let (tx, rx) = mpsc::channel();
        let mut connected = false;
        for link in links
            .iter()
            .filter(|x| x.to == to && (timed || !x.time_only))
        {
            let source = &mut channels[link.from];
            match link.payload {
                Payload::Plan { after_round } => {
                    source.plan = Some(crate::worker::PlanSender {
                        after_round,
                        tx: tx.clone(),
                    })
                }
                Payload::Incumbent => source.incumbent = Some(tx.clone()),
            }
            connected = true;
        }
        if connected {
            channels[to].inbox = Some(rx);
        }
    }
    channels
}
// A channel exists only for the lifetime of a producer. A failed or timed-out
// producer releases its consumer, which can start from an independent probe.
pub(super) fn receive(rx: mpsc::Receiver<Handoff>, l: Budget, incumbent: bool) -> Option<Handoff> {
    let timeout = l.remaining() * 0.45;
    if !timeout.is_finite() {
        return rx.recv().ok();
    }
    let mut best = rx.recv_timeout(Duration::from_secs_f64(timeout)).ok()?;
    if incumbent {
        let until = std::time::Instant::now() + Duration::from_secs_f64(l.remaining() * 0.45);
        while let Ok(c) =
            rx.recv_timeout(until.saturating_duration_since(std::time::Instant::now()))
        {
            if c.candidate.score.objective < best.candidate.score.objective {
                best = c
            }
        }
    }
    Some(best)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sender_indices_and_budget_mode_come_from_links() {
        let links = [
            Link::plan(3, 0, 2),
            Link::incumbent(1, 2),
            Link::incumbent(3, 2).time_only(),
        ];
        for timed in [true, false] {
            let channels = connect(&links, timed);
            assert!(channels[0].inbox.is_some() && channels[2].inbox.is_some());
            assert!(channels[1].inbox.is_none() && channels[3].inbox.is_none());
            assert_eq!(channels[3].plan.as_ref().unwrap().after_round, 2);
            assert_eq!(channels[3].incumbent.is_some(), timed);
            assert!(channels[1].incumbent.is_some());
        }
    }
}
