//! The performance line logged at a clean exit, so a problem report from a slower Kindle carries its numbers:
//!
//! `perf: first_frame_ms=812 page_turns=48 turn_median_ms=22.1 turn_p95_ms=35.0 peak_rss_kib=45123 failed_refreshes=0 sleeps=2`
//!
//! A page turn is timed from the finger lifting to the refresh request
//! returning, including a page the worker had to render first. Fields
//! without a measurement read `-`.

use std::time::Duration;

/// Page turns kept; a session longer than this keeps its first ones.
const MAX_TURNS: usize = 20_000;

#[derive(Default)]
pub struct SessionPerf {
    first_frame: Option<Duration>,
    /// Microseconds.
    turns: Vec<u32>,
    sleeps: u32,
    // First 512 immediate tap frames per destination group. No coordinates or content.
    tap_frames: [Vec<[u32; 3]>; 2],
}

impl SessionPerf {
    pub fn first_frame(&mut self, elapsed: Duration) {
        self.first_frame.get_or_insert(elapsed);
    }

    pub fn page_turn(&mut self, elapsed: Duration) {
        if self.turns.len() < MAX_TURNS {
            self.turns.push(elapsed.as_micros().min(u32::MAX as u128) as u32);
        }
    }

    /// Time to the display request returning, not optical completion.
    /// No I/O on the input path. Percentiles are computed only on clean exit.
    pub fn tap_frame(&mut self, screen: &str, before_draw: Duration, draw_us: u128, present_us: u128) {
        let group = match screen {
            "TopDrawer" => 0,
            "Settings" | "Settings search" => 1,
            _ if crate::screens::settings::PageId::ALL.iter().any(|p| p.title() == screen) => 1,
            _ => return,
        };
        let frames = &mut self.tap_frames[group];
        if frames.len() < 512 {
            let total = before_draw.as_micros().saturating_add(draw_us).saturating_add(present_us);
            frames.push([total, draw_us, present_us].map(|us| us.min(u32::MAX as u128) as u32));
        }
    }

    pub fn tap_summaries(&self) -> impl Iterator<Item = String> + '_ {
        ["drawer", "settings"].into_iter().zip(&self.tap_frames).filter_map(|(group, frames)| {
            if frames.is_empty() {
                return None;
            }
            let [total, draw, present] = [0, 1, 2].map(|i| {
                let mut times: Vec<_> = frames.iter().map(|sample| sample[i]).collect();
                times.sort_unstable();
                times
            });
            Some(format!(
                "ui_tap: target={group} frames={} request_median_us={:.0} request_p95_us={} draw_median_us={:.0} present_median_us={:.0}",
                frames.len(), median(&total)?, nearest_rank(&total, 0.95)?, median(&draw)?, median(&present)?
            ))
        })
    }

    pub fn sleep(&mut self) {
        self.sleeps += 1;
    }

    /// The one-line summary; `peak_rss_kib` is `VmHWM`.
    pub fn summary(&self, peak_rss_kib: Option<u64>, failed_refreshes: u32) -> String {
        let mut sorted = self.turns.clone();
        sorted.sort_unstable();
        let ms = |us: Option<f64>| us.map_or_else(|| "-".to_owned(), |us| format!("{:.1}", us / 1000.0));
        format!(
            "perf: first_frame_ms={} page_turns={} turn_median_ms={} turn_p95_ms={} peak_rss_kib={} failed_refreshes={failed_refreshes} sleeps={}",
            self.first_frame.map_or_else(|| "-".to_owned(), |d| d.as_millis().to_string()),
            sorted.len(),
            ms(median(&sorted)),
            ms(nearest_rank(&sorted, 0.95).map(f64::from)),
            peak_rss_kib.map_or_else(|| "-".to_owned(), |k| k.to_string()),
            self.sleeps,
        )
    }
}

fn median(sorted: &[u32]) -> Option<f64> {
    let n = sorted.len();
    match n {
        0 => None,
        _ if n % 2 == 1 => Some(sorted[n / 2].into()),
        _ => Some((f64::from(sorted[n / 2 - 1]) + f64::from(sorted[n / 2])) / 2.0),
    }
}

/// The nearest-rank percentile: the smallest value at least `p` of the
/// values are at or below.
fn nearest_rank(sorted: &[u32], p: f64) -> Option<u32> {
    let rank = (p * sorted.len() as f64).ceil() as usize;
    sorted.get(rank.max(1) - 1).copied()
}

/// The CPU time this thread has used: next to the wall time, it tells slow
/// work from waiting for storage or a busy processor.
pub fn thread_cpu() -> Duration {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: fills the timespec we pass; a failure leaves it zero.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) };
    Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
}

/// The process's peak resident memory (`VmHWM` in /proc/self/status), KiB.
pub fn peak_rss_kib() -> Option<u64> {
    parse_vm_hwm(&std::fs::read_to_string("/proc/self/status").ok()?)
}

fn parse_vm_hwm(status: &str) -> Option<u64> {
    let line = status.lines().find(|l| l.starts_with("VmHWM:"))?;
    line["VmHWM:".len()..].trim().trim_end_matches("kB").trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_has_first_frame_turn_median_p95_and_peak_rss() {
        let mut perf = SessionPerf::default();
        perf.first_frame(Duration::from_millis(812));
        perf.first_frame(Duration::from_millis(5000)); // only the first counts
        for ms in [30, 10, 20, 40, 100, 25, 15, 22, 18, 21] {
            perf.page_turn(Duration::from_millis(ms));
        }
        perf.sleep();
        assert_eq!(
            perf.summary(Some(45123), 3),
            "perf: first_frame_ms=812 page_turns=10 turn_median_ms=21.5 turn_p95_ms=100.0 peak_rss_kib=45123 failed_refreshes=3 sleeps=1"
        );
    }

    #[test]
    fn missing_measurements_read_as_dashes() {
        assert_eq!(
            SessionPerf::default().summary(None, 0),
            "perf: first_frame_ms=- page_turns=0 turn_median_ms=- turn_p95_ms=- peak_rss_kib=- failed_refreshes=0 sleeps=0"
        );
        let mut one = SessionPerf::default();
        one.page_turn(Duration::from_micros(22_070));
        assert!(one.summary(None, 0).contains("page_turns=1 turn_median_ms=22.1 turn_p95_ms=22.1"));
    }

    #[test]
    fn tap_frames_are_bounded_and_separate_draw_from_display_submission() {
        let mut p = SessionPerf::default();
        p.tap_frame("Reader", Duration::ZERO, 3, 5);
        assert_eq!(p.tap_summaries().count(), 0);
        p.tap_frame("TopDrawer", Duration::from_micros(100), 20, 4);
        for _ in 0..550 {
            p.tap_frame("Reading", Duration::ZERO, 12, 10);
        }
        let lines: Vec<_> = p.tap_summaries().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains(
            "target=drawer frames=1 request_median_us=124 request_p95_us=124 draw_median_us=20 present_median_us=4"
        ));
        assert!(lines[1].contains("target=settings frames=512 request_median_us=22"));
    }

    #[test]
    fn percentiles_use_nearest_rank() {
        let v: Vec<u32> = (1..=100).collect();
        assert_eq!(nearest_rank(&v, 0.95), Some(95));
        assert_eq!(nearest_rank(&v[..20], 0.95), Some(19));
        assert_eq!(nearest_rank(&[], 0.95), None);
        assert_eq!(median(&v), Some(50.5));
    }

    #[test]
    fn reads_vm_hwm() {
        let status = "Name:\tverso\nVmPeak:\t  90000 kB\nVmHWM:\t   45123 kB\nVmRSS:\t   40000 kB\n";
        assert_eq!(parse_vm_hwm(status), Some(45123));
        assert_eq!(parse_vm_hwm("Name:\tverso\n"), None);
        #[cfg(target_os = "linux")]
        assert!(peak_rss_kib().is_some_and(|k| k > 0), "this process has a VmHWM on Linux");
        #[cfg(not(target_os = "linux"))]
        assert_eq!(peak_rss_kib(), None, "VmHWM is unavailable without procfs");
    }
}
