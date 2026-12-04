//! Animation playback clock (Roadmap §2). The displayed frame advances on a
//! deadline derived from each frame's delay; the canvas redraws only when that
//! deadline arrives, so a still image costs nothing and a paused animation
//! stops scheduling repaints entirely.

use crate::app::PhotonApp;
use crate::image_loader::LoopCount;
use eframe::egui;
use std::time::{Duration, Instant};

/// A zero (or missing) delay means "as fast as possible"; treat it as 100 ms
/// like browsers do, so a 0-delay GIF is not a spin loop.
const ZERO_DELAY: Duration = Duration::from_millis(100);
const MIN_DELAY: Duration = Duration::from_millis(10);
const MAX_DELAY: Duration = Duration::from_secs(10);

/// The playback delay for one frame, clamped to a sane range.
pub(crate) fn effective_delay(raw: Option<Duration>) -> Duration {
    match raw {
        None => ZERO_DELAY,
        Some(delay) if delay.is_zero() => ZERO_DELAY,
        Some(delay) => delay.clamp(MIN_DELAY, MAX_DELAY),
    }
}

/// Frames decoded ahead of the playhead at most. The working value is
/// adaptive: it follows the measured per-frame decode time, so a slow decoder
/// or a high frame rate grows the pipeline and a fast one keeps it short.
const ANIMATION_LOOKAHEAD_MAX: usize = 16;

impl PhotonApp {
    /// Stop playback and show frame 0. Called when the displayed target
    /// changes; also drops every buffered piece of the previous animation.
    pub(crate) fn reset_animation(&mut self) {
        self.current_frame = 0;
        self.current_layer = 0;
        self.animation_playing = false;
        self.animation_frame_started = None;
        self.animation_loops_done = 0;
        self.animation_in_flight.clear();
        self.animation_requested_through = 0;
        self.animation_ready.clear();
        self.animation_decode_ewma = None;
        self.animation_lookahead = 1;
        self.animation_generation = self.animation_generation.wrapping_add(1);
        self.animation_pending_seek = None;
        self.animation_pending_wrap = false;
        self.animation_upgrade = false;
        self.animation_total = None;
    }

    /// Lookahead for a frame of `delay`: one frame of margin plus enough to
    /// cover the smoothed decode time at that frame rate.
    fn animation_lookahead_for(&self, delay: Duration) -> usize {
        let Some(decode) = self.animation_decode_ewma else {
            return 2;
        };
        let ratio = decode.as_secs_f64() / delay.as_secs_f64().max(0.001);
        ((ratio.ceil() as usize) + 1).clamp(1, ANIMATION_LOOKAHEAD_MAX)
    }

    /// Auto-start the displayed animation per the setting.
    pub(crate) fn start_animation_if_enabled(&mut self) {
        let playable = self
            .displayed_image
            .as_ref()
            .is_some_and(|image| image.is_animation() && !image.animation_incomplete());
        if playable && self.settings.animate_images {
            self.current_frame = 0;
            self.animation_loops_done = 0;
            self.animation_playing = true;
            self.animation_frame_started = Some(Instant::now());
        } else {
            self.animation_playing = false;
            self.animation_frame_started = None;
        }
    }

    /// Play/pause the displayed animation. Restarts from frame 0 when a finite
    /// pass already ended on the last frame.
    pub(crate) fn toggle_animation(&mut self) {
        if !self.is_animation() {
            return;
        }
        if self.animation_playing {
            self.animation_playing = false;
            self.animation_frame_started = None;
            return;
        }
        let at_true_end = self
            .animation_total
            .is_some_and(|total| self.current_frame + 1 >= total);
        if at_true_end {
            self.animation_loops_done = 0;
            self.request_animation_frame(0, true, true);
        }
        self.animation_playing = true;
        self.animation_frame_started = Some(Instant::now());
        self.top_up_animation_requests(self.animation_lookahead.max(1));
    }

    /// Step one frame and pause. The ends clamp when the total is known;
    /// while the total is unknown the step may target a frame not yet
    /// decoded, and the playhead clamps when it arrives.
    pub(crate) fn step_frame(&mut self, delta: isize) {
        if !self.is_animation() {
            return;
        }
        let next = match self.animation_total {
            Some(total) => (self.current_frame as isize + delta)
                .clamp(0, total.saturating_sub(1) as isize) as usize,
            None => (self.current_frame as isize + delta).max(0) as usize,
        };
        self.animation_playing = false;
        self.animation_frame_started = None;
        if next == self.current_frame {
            return;
        }
        self.request_animation_frame(next, false, true);
    }

    /// Advance the clock, swap in decoded successors at their deadlines, and
    /// keep the pipeline filled to the adaptive lookahead. A frame that has
    /// not arrived holds playback; a known end wraps through a frame-0 seek.
    pub(crate) fn tick_animation(&mut self, ctx: &egui::Context) {
        let Some(image) = self.displayed_image.clone() else {
            return;
        };
        if !image.is_animation() || image.animation_incomplete() || !self.animation_playing {
            return;
        }
        let Some(local) = image.frame_abs_in_window(self.current_frame) else {
            return;
        };
        // Drop buffered frames the playhead has already passed (a seek
        // backwards leaves later frames stale).
        let current = self.current_frame;
        self.animation_ready.retain(|frame| frame.index > current);

        let now = Instant::now();
        if ctx.input(|i| i.viewport().minimized.unwrap_or(false)) {
            self.animation_frame_started = Some(now);
            return;
        }

        let delay = effective_delay(image.frames[local].delay);
        let lookahead = self.animation_lookahead_for(delay);
        self.animation_lookahead = lookahead;
        self.top_up_animation_requests(lookahead);

        let started = self.animation_frame_started.unwrap_or(now);
        let elapsed = now.saturating_duration_since(started);
        if elapsed < delay {
            ctx.request_repaint_after(delay - elapsed);
            return;
        }

        let successor = self.current_frame + 1;
        if let Some(ready) = self
            .animation_ready
            .pop_front_if(|frame| frame.index == successor)
        {
            self.displayed_image = Some(ready.image);
            self.active_rgba = ready.rgba;
            self.current_frame = ready.index;
            self.animation_frame_started = Some(now);
            self.top_up_animation_requests(lookahead);
            if let Some(image) = self.displayed_image.as_ref() {
                ctx.request_repaint_after(effective_delay(image.frames[0].delay));
            }
            return;
        }

        // Nothing decoded ahead: wrap, stop, or wait for the outstanding
        // requests (their arrival repaints).
        let next = self.current_frame + 1;
        let at_end = self.animation_total.is_some_and(|total| next >= total);
        if !at_end {
            if self.animation_in_flight.is_empty() {
                self.request_animation_frame(next, false, true);
            }
            return;
        }

        if self.animation_pending_seek.is_some() {
            return;
        }
        let loop_count = image
            .animation
            .as_ref()
            .map_or(LoopCount::Infinite, |animation| animation.loop_count);
        let truncated = image
            .animation
            .as_ref()
            .is_some_and(|animation| animation.truncated);
        let wrap = !truncated
            && match loop_count {
                LoopCount::Infinite => true,
                LoopCount::Finite(n) => self.animation_loops_done + 1 < n,
            };
        if wrap {
            self.request_animation_frame(0, true, true);
        } else {
            self.animation_playing = false;
            self.animation_frame_started = None;
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::WorkerMessage;
    use std::path::{Path, PathBuf};

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn frame_image(
        index: usize,
        total: Option<usize>,
    ) -> std::sync::Arc<crate::render::RenderImage> {
        use crate::render::{Layer, RenderFrame};
        std::sync::Arc::new(crate::render::RenderImage {
            width: 1,
            height: 1,
            is_cubemap: false,
            color_space: crate::image_loader::ColorSpace::Srgb,
            hdr: false,
            has_profile: false,
            icc_lut: None,
            frames: vec![std::sync::Arc::new(RenderFrame {
                layers: vec![Layer { tiles: Vec::new() }],
                delay: Some(ms(10)),
            })],
            animation: Some(crate::image_loader::AnimationInfo {
                loop_count: LoopCount::Infinite,
                truncated: false,
                incomplete: false,
                streaming: total.is_none(),
                total_frames: total,
            }),
            window_start: index,
        })
    }

    fn tick(app: &mut PhotonApp) {
        let ctx = egui::Context::default();
        ctx.begin_pass(egui::RawInput::default());
        app.tick_animation(&ctx);
        let mut output = ctx.end_pass();
        output.textures_delta.clear();
    }

    #[test]
    fn zero_delay_is_treated_as_100ms() {
        assert_eq!(effective_delay(Some(Duration::ZERO)), ZERO_DELAY);
        assert_eq!(effective_delay(None), ZERO_DELAY);
        assert_eq!(effective_delay(Some(ms(1))), MIN_DELAY);
        assert_eq!(effective_delay(Some(ms(60_000))), MAX_DELAY);
    }

    fn animation_app(total: Option<usize>) -> PhotonApp {
        let mut app = PhotonApp::new();
        app.images = vec![PathBuf::from("a.gif")];
        app.target_path = Some(PathBuf::from("a.gif"));
        app.latest_req_id
            .store(7, std::sync::atomic::Ordering::SeqCst);
        app.displayed_image = Some(frame_image(0, total));
        app.animation_total = total;
        app.current_frame = 0;
        app.animation_playing = true;
        app.animation_frame_started = Some(Instant::now());
        app
    }

    #[test]
    fn playback_starts_on_an_unknown_length_animation() {
        let mut app = animation_app(None);
        app.settings.animate_images = true;
        app.start_animation_if_enabled();
        assert!(app.animation_playing);
    }

    #[test]
    fn the_pipeline_fills_to_the_lookahead() {
        let mut app = animation_app(None);
        let (tx, rx) = std::sync::mpsc::channel();
        app.animation_sender = Some(tx);

        // No decode sample yet: the warm-start lookahead is two frames.
        tick(&mut app);
        assert_eq!(app.animation_lookahead, 2);
        assert_eq!(app.animation_in_flight.len(), 2);
        assert_eq!(app.animation_pending_seek, None);
        let mut targets = Vec::new();
        while let Ok(WorkerMessage::AnimationFetch { target, .. }) = rx.try_recv() {
            targets.push(target);
        }
        assert_eq!(targets, vec![1, 2]);

        // Full pipeline: nothing further is requested.
        tick(&mut app);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn the_lookahead_grows_with_the_measured_decode_time() {
        let mut app = animation_app(None);
        app.animation_decode_ewma = Some(ms(40));
        let (tx, rx) = std::sync::mpsc::channel();
        app.animation_sender = Some(tx);

        // 40 ms of decode against 10 ms frames needs five frames of margin.
        tick(&mut app);

        assert_eq!(app.animation_lookahead, 5);
        assert_eq!(app.animation_in_flight.len(), 5);
        let mut count = 0;
        while rx.try_recv().is_ok() {
            count += 1;
        }
        assert_eq!(count, 5);
    }

    #[test]
    fn a_decoded_successor_stashes_until_its_deadline() {
        let mut app = animation_app(None);
        app.animation_in_flight.push_back((1, Instant::now()));
        app.animation_requested_through = 1;
        // `tick` builds an egui context, which can exceed the frame's 10 ms
        // delay on a loaded or debug build. Keep the deadline in the future so
        // the test measures the stash, not the machine's speed.
        app.animation_frame_started = Some(Instant::now() + ms(1_000));
        assert!(app.apply_animation_frame(
            Path::new("a.gif"),
            7,
            1,
            frame_image(1, None),
            Some(vec![vec![vec![1, 2, 3, 4]]]),
            None,
        ));

        // arrives before the deadline: buffered, playhead holds
        tick(&mut app);
        assert_eq!(
            app.animation_ready.front().map(|frame| frame.index),
            Some(1)
        );
        assert_eq!(app.current_frame, 0);
        assert!(
            app.animation_decode_ewma.is_some(),
            "the arrival is a decode-latency sample"
        );

        // due: the buffered frame swaps in and the pipeline refills
        app.animation_frame_started = Some(Instant::now() - ms(35));
        let (tx, rx) = std::sync::mpsc::channel();
        app.animation_sender = Some(tx);
        tick(&mut app);
        assert_eq!(app.current_frame, 1);
        assert_eq!(
            app.displayed_image.as_ref().unwrap().window_start,
            1,
            "absolute window_start follows the frame"
        );
        assert!(app.animation_ready.is_empty());
        match rx.try_recv() {
            Ok(WorkerMessage::AnimationFetch { target, .. }) => assert_eq!(target, 2),
            _ => panic!("expected the following frame to decode"),
        }
    }

    #[test]
    fn a_late_frame_holds_playback() {
        let mut app = animation_app(None);
        app.animation_frame_started = Some(Instant::now() - ms(600));
        app.animation_in_flight.push_back((1, Instant::now()));

        tick(&mut app);

        assert_eq!(app.current_frame, 0, "the playhead holds for decode");
        assert!(app.animation_playing);
        assert!(app.animation_ready.is_empty());
    }

    #[test]
    fn the_true_end_wraps_through_a_frame_zero_request() {
        let mut app = animation_app(Some(2));
        app.displayed_image = Some(frame_image(1, Some(2)));
        app.current_frame = 1;
        app.animation_frame_started = Some(Instant::now() - ms(600));
        let (tx, rx) = std::sync::mpsc::channel();
        app.animation_sender = Some(tx);

        tick(&mut app);

        assert_eq!(
            app.current_frame, 1,
            "the last frame keeps displaying until frame 0 arrives"
        );
        assert!(app.animation_playing);
        assert!(app.animation_pending_wrap);
        assert_eq!(app.animation_pending_seek, Some(0));
        assert_eq!(app.animation_loops_done, 0, "counted when frame 0 arrives");
        // The pipeline top-up may have queued lookahead requests first; the
        // wrap's frame-0 request is the one that matters, and the generation
        // bump makes the worker skip the others.
        let mut last = None;
        while let Ok(WorkerMessage::AnimationFetch { target, .. }) = rx.try_recv() {
            last = Some(target);
        }
        assert_eq!(last, Some(0), "the wrap requests frame 0");
    }

    #[test]
    fn an_unknown_end_discovers_the_total() {
        let mut app = animation_app(None);
        app.animation_frame_started = Some(Instant::now() - ms(600));
        let (tx, rx) = std::sync::mpsc::channel();
        app.animation_sender = Some(tx);

        tick(&mut app);
        let mut targets = Vec::new();
        while let Ok(WorkerMessage::AnimationFetch { target, .. }) = rx.try_recv() {
            targets.push(target);
        }
        assert_eq!(
            targets.first(),
            Some(&1),
            "the undiscovered frame is requested"
        );

        // The decode frontier was the end: the frame arrives with the total.
        assert!(app.apply_animation_frame(
            Path::new("a.gif"),
            7,
            1,
            frame_image(1, Some(2)),
            None,
            Some(2),
        ));
        assert_eq!(app.animation_total, Some(2));
        assert_eq!(app.current_frame, 0, "buffered until its deadline");

        app.animation_frame_started = Some(Instant::now() - ms(600));
        tick(&mut app);
        assert_eq!(app.current_frame, 1);

        // The next deadline sees the end and starts the wrap.
        app.animation_frame_started = Some(Instant::now() - ms(600));
        tick(&mut app);
        assert_eq!(app.animation_pending_seek, Some(0), "then the wrap starts");
    }

    fn frame_image_finite(
        index: usize,
        total: usize,
        loops: u32,
    ) -> std::sync::Arc<crate::render::RenderImage> {
        use crate::render::{Layer, RenderFrame};
        std::sync::Arc::new(crate::render::RenderImage {
            width: 1,
            height: 1,
            is_cubemap: false,
            color_space: crate::image_loader::ColorSpace::Srgb,
            hdr: false,
            has_profile: false,
            icc_lut: None,
            frames: vec![std::sync::Arc::new(RenderFrame {
                layers: vec![Layer { tiles: Vec::new() }],
                delay: Some(ms(10)),
            })],
            animation: Some(crate::image_loader::AnimationInfo {
                loop_count: LoopCount::Finite(loops),
                truncated: false,
                incomplete: false,
                streaming: false,
                total_frames: Some(total),
            }),
            window_start: index,
        })
    }

    fn frame_image_truncated(
        index: usize,
        total: usize,
    ) -> std::sync::Arc<crate::render::RenderImage> {
        use crate::render::{Layer, RenderFrame};
        std::sync::Arc::new(crate::render::RenderImage {
            width: 1,
            height: 1,
            is_cubemap: false,
            color_space: crate::image_loader::ColorSpace::Srgb,
            hdr: false,
            has_profile: false,
            icc_lut: None,
            frames: vec![std::sync::Arc::new(RenderFrame {
                layers: vec![Layer { tiles: Vec::new() }],
                delay: Some(ms(10)),
            })],
            animation: Some(crate::image_loader::AnimationInfo {
                loop_count: LoopCount::Infinite,
                truncated: true,
                incomplete: false,
                streaming: false,
                total_frames: Some(total),
            }),
            window_start: index,
        })
    }

    #[test]
    fn finite_loop_stops_after_requested_loops() {
        let mut app = animation_app(Some(2));
        app.displayed_image = Some(frame_image_finite(1, 2, 2));
        app.current_frame = 1;
        app.animation_loops_done = 1;
        app.animation_playing = true;
        app.animation_frame_started = Some(Instant::now() - ms(600));
        // The pipeline is already topped up to the end, so the tick's stop
        // decision is not preceded by a pipeline request.
        app.animation_requested_through = 2;
        let (tx, rx) = std::sync::mpsc::channel();
        app.animation_sender = Some(tx);

        tick(&mut app);

        assert_eq!(app.current_frame, 1);
        assert!(!app.animation_playing);
        assert!(app.animation_frame_started.is_none());
        let mut sent = Vec::new();
        while let Ok(WorkerMessage::AnimationFetch { target, .. }) = rx.try_recv() {
            sent.push(target);
        }
        assert!(sent.is_empty());
    }

    #[test]
    fn truncated_animation_stops_without_wrapping() {
        let mut app = animation_app(Some(2));
        app.displayed_image = Some(frame_image_truncated(1, 2));
        app.current_frame = 1;
        app.animation_loops_done = 0;
        app.animation_playing = true;
        app.animation_frame_started = Some(Instant::now() - ms(600));
        // Topped up to the end: no pipeline request can precede the stop.
        app.animation_requested_through = 2;
        let (tx, rx) = std::sync::mpsc::channel();
        app.animation_sender = Some(tx);

        tick(&mut app);

        assert_eq!(app.current_frame, 1);
        assert!(!app.animation_playing);
        assert!(app.animation_frame_started.is_none());
        let mut sent = Vec::new();
        while let Ok(WorkerMessage::AnimationFetch { target, .. }) = rx.try_recv() {
            sent.push(target);
        }
        assert!(sent.is_empty());
    }

    #[test]
    fn stale_ready_frames_at_or_below_playhead_are_purged() {
        let mut app = animation_app(None);
        app.animation_ready
            .push_back(crate::app::AnimationReadyFrame {
                index: 0,
                image: frame_image(0, None),
                rgba: None,
            });
        app.animation_ready
            .push_back(crate::app::AnimationReadyFrame {
                index: 1,
                image: frame_image(1, None),
                rgba: None,
            });
        app.animation_ready
            .push_back(crate::app::AnimationReadyFrame {
                index: 2,
                image: frame_image(2, None),
                rgba: None,
            });
        app.current_frame = 1;
        // The resident window must contain the playhead or tick_animation
        // early-returns before the purge.
        app.displayed_image = Some(frame_image(1, None));
        // `tick` builds an egui context; keep the 10 ms frame deadline in the
        // future so the assertion measures the purge, not the machine's speed.
        app.animation_frame_started = Some(Instant::now() + ms(1_000));
        app.animation_in_flight.clear();

        tick(&mut app);

        assert_eq!(app.animation_ready.len(), 1);
        assert_eq!(app.animation_ready.front().unwrap().index, 2);
    }
}
