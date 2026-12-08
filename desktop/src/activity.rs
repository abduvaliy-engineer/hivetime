//! Activity: which seconds of a running timer had keyboard or mouse input, per 10-minute block.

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
        assert_eq!(split(1_796_727_600 + 450, 1_796_727_600 + 451), vec![(1_796_727_600, 1)]);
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
