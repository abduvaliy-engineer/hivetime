//! Activity: which seconds of a running timer had keyboard or mouse input, per 10-minute block.

/// Blocks start on the clock every 10 minutes (Unix seconds divisible by 600), like Hubstaff's.
pub const BLOCK: i64 = 600;

/// No input for this long while the timer runs asks the user what to do with the time (Q44).
pub const IDLE_LIMIT: i64 = 5 * 60;

/// What the compositor reports about input, in Unix seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IdleEvent {
    /// No input since this second.
    Idle(i64),
    /// Input came back at this second.
    Resumed(i64),
}

/// The user's choice about time spent away from the keyboard (Q43).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IdleAnswer {
    Keep,
    DropAndContinue,
    DropAndStop,
}

/// Cuts `from..to` into the 10-minute blocks it touches, as (block start, seconds inside).
pub fn split(from: i64, to: i64) -> Vec<(i64, i64)> {
    let mut parts = Vec::new();
    let mut at = from;
    while at < to {
        let block = at - at.rem_euclid(BLOCK);
        let end = to.min(block + BLOCK);
        parts.push((block, end - at));
        at = end;
    }
    parts
}

/// Collects the spans with input between two hand-outs.
#[derive(Debug)]
pub struct Meter {
    /// Start of the current span with input, None while idle.
    active_from: Option<i64>,
    /// When input stopped, while idle.
    idle_since: Option<i64>,
    spans: Vec<(i64, i64)>,
}

impl Meter {
    /// A meter that counts from `now` as active: the user just pressed something.
    pub fn new(now: i64) -> Self {
        Self {
            active_from: Some(now),
            idle_since: None,
            spans: Vec::new(),
        }
    }

    /// Input stopped at `at`.
    pub fn idled(&mut self, at: i64) {
        if let Some(from) = self.active_from.take() {
            self.spans.push((from, at.max(from)));
        }
        self.idle_since.get_or_insert(at);
    }

    /// Input came back at `at`; returns the idle span it ends, if there was one.
    pub fn resumed(&mut self, at: i64) -> Option<(i64, i64)> {
        self.active_from.get_or_insert(at);
        self.idle_since.take().map(|since| (since, at))
    }

    /// Hands out the spans with input up to `now`, each second once.
    pub fn take(&mut self, now: i64) -> Vec<(i64, i64)> {
        if let Some(from) = self.active_from {
            if now > from {
                self.spans.push((from, now));
            }
            self.active_from = Some(now.max(from));
        }
        std::mem::take(&mut self.spans)
    }
}

/// Starts listening for Hyprland's input-idle signal (`ext-idle-notify` v2, 1 s threshold).
///
/// Returns None when the compositor does not offer it (X11, Windows, old compositors):
/// the app then claims no activity at all rather than guessing.
#[cfg(target_os = "linux")]
pub fn watch(
    on_event: impl FnMut(IdleEvent) + Send + 'static,
) -> Option<std::sync::mpsc::Receiver<IdleEvent>> {
    wayland::watch(on_event)
}

#[cfg(not(target_os = "linux"))]
pub fn watch(
    _on_event: impl FnMut(IdleEvent) + Send + 'static,
) -> Option<std::sync::mpsc::Receiver<IdleEvent>> {
    None
}

#[cfg(target_os = "linux")]
mod wayland {
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::thread;

    use wayland_client::protocol::{wl_registry, wl_seat};
    use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
    use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notification_v1::{
        self, ExtIdleNotificationV1,
    };
    use wayland_protocols::ext::idle_notify::v1::client::ext_idle_notifier_v1::ExtIdleNotifierV1;

    use super::IdleEvent;

    struct State {
        seat: Option<wl_seat::WlSeat>,
        notifier: Option<ExtIdleNotifierV1>,
        events: Sender<IdleEvent>,
        wake: Box<dyn FnMut(IdleEvent) + Send>,
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for State {
        fn event(
            state: &mut Self,
            registry: &wl_registry::WlRegistry,
            event: wl_registry::Event,
            _: &(),
            _: &Connection,
            qh: &QueueHandle<Self>,
        ) {
            if let wl_registry::Event::Global {
                name,
                interface,
                version,
            } = event
            {
                if interface == "wl_seat" && state.seat.is_none() {
                    state.seat = Some(registry.bind(name, 1, qh, ()));
                }
                // Version 2 brings the input-only signal, which ignores idle inhibitors such as a playing video.
                if interface == "ext_idle_notifier_v1" && version >= 2 {
                    state.notifier = Some(registry.bind(name, 2, qh, ()));
                }
            }
        }
    }

    impl Dispatch<ExtIdleNotificationV1, ()> for State {
        fn event(
            state: &mut Self,
            _: &ExtIdleNotificationV1,
            event: ext_idle_notification_v1::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            let now = crate::now();
            let event = match event {
                // The signal fires after 1 s without input, so input stopped a second earlier.
                ext_idle_notification_v1::Event::Idled => IdleEvent::Idle(now - 1),
                ext_idle_notification_v1::Event::Resumed => IdleEvent::Resumed(now),
                _ => return,
            };
            let _ = state.events.send(event);
            (state.wake)(event);
        }
    }

    delegate_noop!(State: ignore wl_seat::WlSeat);
    delegate_noop!(State: ExtIdleNotifierV1);

    pub fn watch(wake: impl FnMut(IdleEvent) + Send + 'static) -> Option<Receiver<IdleEvent>> {
        let connection = Connection::connect_to_env().ok()?;
        let mut queue = connection.new_event_queue();
        let qh = queue.handle();
        connection.display().get_registry(&qh, ());
        let (sender, receiver) = mpsc::channel();
        let mut state = State {
            seat: None,
            notifier: None,
            events: sender,
            wake: Box::new(wake),
        };
        queue.roundtrip(&mut state).ok()?;
        let (notifier, seat) = (state.notifier.clone()?, state.seat.clone()?);
        notifier.get_input_idle_notification(1000, &seat, &qh, ());
        // Its own connection and thread, so the window's event loop never waits on it.
        thread::spawn(move || while queue.blocking_dispatch(&mut state).is_ok() {});
        Some(receiver)
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_span_inside_one_block_stays_whole() {
        assert_eq!(split(1_200, 1_500), vec![(1_200, 300)]);
    }

    #[test]
    fn a_span_over_a_block_edge_is_cut_there() {
        assert_eq!(split(1_500, 1_900), vec![(1_200, 300), (1_800, 100)]);
    }

    #[test]
    fn blocks_start_on_the_clock_every_ten_minutes() {
        // 2026-12-08 11:07:30 UTC belongs to the 11:00 block.
        assert_eq!(
            split(1_796_727_600 + 450, 1_796_727_600 + 451),
            vec![(1_796_727_600, 1)]
        );
    }

    #[test]
    fn an_empty_span_has_no_blocks() {
        assert_eq!(split(1_000, 1_000), vec![]);
    }

    #[test]
    fn a_new_meter_counts_from_the_start_as_active() {
        let mut meter = Meter::new(1_000);
        assert_eq!(meter.take(1_060), vec![(1_000, 1_060)]);
    }

    #[test]
    fn idle_time_is_not_active() {
        let mut meter = Meter::new(1_000);
        meter.idled(1_030);
        assert_eq!(meter.take(1_100), vec![(1_000, 1_030)]);
    }

    #[test]
    fn input_after_idle_counts_again_and_reports_the_idle_span() {
        let mut meter = Meter::new(1_000);
        meter.idled(1_030);
        assert_eq!(meter.resumed(1_400), Some((1_030, 1_400)));
        assert_eq!(meter.take(1_450), vec![(1_000, 1_030), (1_400, 1_450)]);
    }

    #[test]
    fn take_hands_each_second_out_once() {
        let mut meter = Meter::new(1_000);
        meter.take(1_060);
        assert_eq!(meter.take(1_090), vec![(1_060, 1_090)]);
    }

    #[test]
    fn resumed_without_idled_reports_no_idle_span() {
        let mut meter = Meter::new(1_000);
        assert_eq!(meter.resumed(1_010), None);
    }
}
