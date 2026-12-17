use eframe::egui;
use egui_wgpu::RenderState;
use lru::LruCache;
use std::collections::{HashSet, VecDeque};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};
use wgpu::Device;

use crate::commands::Command;
use crate::render;

pub(crate) use mouse_map::{MouseAction, MouseGesture, MousePreset, MousePresets};
pub(crate) use settings::AppSettings;
pub(crate) use settings::{Appearance, EXPOSURE_RANGE, HdrMode, PaletteFamily, Side, SortMode, Tonemap, ZoomReset};

// Animation playback clock (Roadmap §2): advances the displayed frame and
// schedules the next repaint; state lives on PhotonApp.
mod animation;
mod canvas;
pub(crate) mod cli;
mod clipboard;
pub(crate) mod config;
mod loader;
#[cfg(windows)]
mod mica;
// Gesture → action mapping for the mouse modes (Roadmap §10): the canvas
// resolves every drag / wheel / double-click through the active preset.
mod mouse_map;
mod saver;
// Batch conversion engine (Roadmap.md §5) — driven by the Batch Convert window.
pub(crate) mod batch;
// Interactive editing ops + undo (Roadmap.md §4) — applied from the canvas,
// which re-uploads the result on the main thread.
pub(crate) mod edit;
// Exif tag rows behind the Image Information window (Roadmap §9).
pub(crate) mod exif;
// The shared operation vocabulary (Roadmap.md §1): one ImageOp enum for the
// transforms the editor and the batch chain both apply, with the Appendix-B
// text form that recipes and the CLI serialise to.
pub(crate) mod image_op;
// Headers-only metadata probe behind the Image Information window (Roadmap §9).
pub(crate) mod image_info;
// Display-side ICC colour management (Roadmap §9): the loader thread builds a
// 33³ RGB LUT per embedded profile; image.wgsl samples it before the tint.
pub(crate) mod icc;
// Save-time metadata injection: the raw blocks the probe lifts go back into
// the encoded JPEG/PNG bytes (Roadmap §9).
pub(crate) mod metadata;
pub(crate) mod settings;
// Fluent icon glyphs by catalog name — the verified name→shape mapping.
pub(crate) mod icons;
// Live OS theme reading behind the System palette family and the UI font
// (native-theme platform readers), plus the XDG portal dark/light fallback
// for Linux, where winit reports no theme.
pub(crate) mod system_theme;
// Texture inspection sidebar (cards for frames/faces/layers/mips/pages) —
// state, header probe and the thumbnail/display worker.
pub(crate) mod texture_sidebar;
// Named palette tokens + theme setup. UI modules read the active palette
// through `theme::palette(ctx)`.
pub(crate) mod theme;
// Fit/zoom geometry (Roadmap.md §3): `fit_zoom`/`zoom_limits`/`ZoomLock` are
// wired into the canvas, `zoom_percent_label` into the info bar,
// `image_pixel_at`/`html_hex` into the cursor pixel readout, `tile_offsets`
// into the tile-repeat view, and `FitMode` is user-selectable.
pub(crate) mod view;
// Window placement and sizing rules (Preferences → View → Window): the
// position and size policies, the Remember geometry, and the Win32 work-area
// queries behind them.
pub(crate) mod window_rules;

#[derive(Clone, PartialEq, Eq)]
pub enum Priority {
    Active,
    Preload,
}

pub struct LoadRequest {
    pub path: PathBuf,
    pub priority: Priority,
    pub request_id: u64,
}

pub enum WorkerMessage {
    Load(LoadRequest),
    /// Decode animation frame `target` on the dedicated animation worker.
    /// `generation` increases on every seek, so the worker can skip requests
    /// that a newer seek made pointless.
    AnimationFetch {
        path: PathBuf,
        request_id: u64,
        target: usize,
        generation: u64,
    },
    Paste {
        rgba: Vec<u8>,
        width: u32,
        height: u32,
    },
}

/// Result sent from the loader worker thread back to the main thread.
pub enum LoadResult {
    Loaded {
        path: Option<PathBuf>,
        /// Fully GPU-resident image: every layer chunked into tiles, bind
        /// groups and vertex quads built (built on the worker, which owns
        /// the device/queue).
        image: Arc<render::RenderImage>,
        /// Set for `Paste` and `Active` loads so copy/save can reuse the
        /// decoded bytes, indexed as frame -> layer -> RGBA; `None` for
        /// `Preload` so the bounded result channel doesn't pin several
        /// full-size buffers at once.
        rgba: Option<Vec<Vec<Vec<u8>>>>,
    },
    /// One decoded animation frame, uploaded and ready to display. The
    /// image is single-frame with `window_start == index`.
    AnimationFrame {
        path: PathBuf,
        request_id: u64,
        index: usize,
        image: Arc<render::RenderImage>,
        rgba: Option<Vec<Vec<Vec<u8>>>>,
        /// Total frame count when this decode reached the stream's end.
        total: Option<usize>,
    },
    /// The requested frame is past the end: the decode frontier is the total.
    AnimationEnd {
        path: PathBuf,
        request_id: u64,
        total: usize,
    },
    Failed {
        path: Option<PathBuf>,
        /// `true` → `StatusOverlay::UnsupportedFormat`, `false` → `StatusOverlay::Error`.
        is_format_error: bool,
        message: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusOverlay {
    NoImages,
    /// A watched folder emptied under the user; unlike the startup empty
    /// state it offers the Open folder… affordance.
    FolderEmpty,
    Loading(String),
    Error(String),
    UnsupportedFormat(String),
    /// The watched directory was deleted or renamed; carries the folder's
    /// name. Follows the error-overlay semantics — cleared on navigation,
    /// paste and folder load — but while it shows, a folder recreated at the
    /// same path stays unseen: the watcher stopped when the directory vanished.
    DirectoryGone(String),
}

/// Message from the directory watcher thread (see `load_directory`).
pub(crate) enum DirWatchMessage {
    /// A refreshed listing of the watched directory's supported files.
    Listing(Vec<PathBuf>),
    /// The watched directory no longer exists (deleted or renamed). The
    /// watcher thread stops after sending this; the path is the vanished
    /// folder.
    Gone(PathBuf),
}

/// Transient bottom-bar feedback for the background save encoder.
#[derive(Debug, Clone)]
pub struct SaveStatus {
    pub(crate) message: String,
    pub(crate) expires: Instant,
}

/// Message from the batch-convert worker thread back to the main thread.
///
/// A `rayon` run sends progress messages and one final `Finished`; an `Ask` run
/// is serial and additionally sends a `Conflict` per prompt, then blocks until
/// the window replies (or drops the reply sender). The render loop is never
/// blocked on conversion or on the prompt.
pub(crate) enum BatchMessage {
    /// Files completed so far, for the determinate progress bar.
    Progress { done: usize, total: usize },
    /// An existing target needs the user's decision (Ask policy). The worker
    /// blocks on `reply`; dropping the sender answers No.
    Conflict {
        target: PathBuf,
        reply: Sender<batch::OverwriteDecision>,
    },
    /// Every job finished; one status per submitted job, in job order.
    Finished(Vec<batch::FileStatus>),
}

/// The conflict the UI is currently asking about. Dropping it (window closed)
/// drops the reply sender, which the worker treats as No.
pub(crate) struct PendingConflict {
    pub(crate) target: PathBuf,
    pub(crate) reply: Sender<batch::OverwriteDecision>,
}

/// State for the interactive Batch Convert window (Roadmap.md §5). Empty and
/// closed by default; the conversion engine itself lives in [`batch`].
pub(crate) struct BatchState {
    /// Whether the window is shown.
    pub(crate) open: bool,
    /// The queued source files, in display order.
    pub(crate) files: Vec<PathBuf>,
    /// Target output format for every file in the run.
    pub(crate) format: batch::OutputFormat,
    /// Output folder chosen with the folder picker; `None` until picked.
    pub(crate) output_dir: Option<PathBuf>,
    /// Encoder settings for the run (JPEG quality, PNG compression).
    pub(crate) save_options: batch::SaveOptions,
    /// What to do when a target file already exists.
    pub(crate) overwrite: batch::OverwritePolicy,
    /// The operation chain applied to every file, in order.
    pub(crate) operations: Vec<image_op::ImageOp>,
    /// Per-file status rows, parallel to `files`. `None` before a run and for
    /// files the worker has not reported yet.
    pub(crate) statuses: Vec<Option<batch::FileStatus>>,
    /// Receiver for the background run's result; `Some` only while running.
    pub(crate) receiver: Option<Receiver<BatchMessage>>,
    /// The overwrite question awaiting an answer, if any. The worker is blocked
    /// until this is sent or dropped.
    pub(crate) conflict: Option<PendingConflict>,
    /// Rename mask (`{name}`, `{date}`, `<1,1,3>`, …); empty means no preview.
    pub(crate) rename_mask: String,
    /// Literal search part applied to the computed name.
    pub(crate) rename_search: String,
    /// Literal replacement for `rename_search`.
    pub(crate) rename_replace: String,
    /// Last Apply failure (mask error, conflict or I/O); cleared on a new Apply.
    pub(crate) rename_error: Option<String>,
    /// Per-file probe cache for the preview, filled by the probe worker.
    pub(crate) rename_probes: std::collections::HashMap<PathBuf, batch::RenameProbeState>,
    /// Requests for the single probe worker thread.
    pub(crate) rename_probe_tx: Option<Sender<PathBuf>>,
    /// Probe results from that worker.
    pub(crate) rename_probe_rx: Option<Receiver<(PathBuf, Result<batch::RenameData, String>)>>,
    /// Per-row rename outcome, set by Apply and cleared when the list changes.
    pub(crate) rename_status: Vec<Option<batch::RenameStatus>>,
    /// The recipe field's text, kept in sync with `operations` whenever the
    /// chain changes through the buttons.
    pub(crate) recipe_text: String,
    /// True from the moment Run is clicked until the worker reports back.
    pub(crate) running: bool,
    /// `(done, total)` files for the running batch, for the progress bar.
    pub(crate) progress: (usize, usize),
    /// Last recipe-import failure, shown in the Convert window until a later
    /// import succeeds.
    pub(crate) recipe_error: Option<String>,
    /// Whether the "Add step…" modal is open.
    pub(crate) add_step_open: bool,
    /// UI scratch: index into the "add step" combo's choice list.
    pub(crate) pending_op: usize,
    /// UI scratch: pending resize width (`0` = keep aspect ratio).
    pub(crate) resize_width: u32,
    /// UI scratch: pending resize height (`0` = keep aspect ratio).
    pub(crate) resize_height: u32,
    /// UI scratch: pending resize kernel.
    pub(crate) resize_filter: image_op::ResampleFilter,
}

impl Default for BatchState {
    fn default() -> Self {
        Self {
            open: false,
            files: Vec::new(),
            format: batch::OutputFormat::Png,
            output_dir: None,
            save_options: batch::SaveOptions::default(),
            overwrite: batch::OverwritePolicy::Overwrite,
            operations: Vec::new(),
            statuses: Vec::new(),
            receiver: None,
            conflict: None,
            rename_mask: String::new(),
            rename_search: String::new(),
            rename_replace: String::new(),
            rename_error: None,
            rename_probes: std::collections::HashMap::new(),
            rename_probe_tx: None,
            rename_probe_rx: None,
            rename_status: Vec::new(),
            running: false,
            progress: (0, 0),
            recipe_text: String::new(),
            recipe_error: None,
            add_step_open: false,
            pending_op: 0,
            resize_width: 0,
            resize_height: 0,
            resize_filter: image_op::ResampleFilter::Lanczos3,
        }
    }
}

/// One decoded animation frame held between its decode and its deadline.
pub(crate) struct AnimationReadyFrame {
    pub(crate) index: usize,
    pub(crate) image: Arc<render::RenderImage>,
    pub(crate) rgba: Option<Vec<Vec<Vec<u8>>>>,
}

/// Image pixel under the cursor, sampled each frame for the status-bar
/// readout (`R,G,B  A  #RRGGBB`, click to copy the hex).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoveredPixel {
    pub x: u32,
    pub y: u32,
    pub rgba: [u8; 4],
}

/// Labels for cubemap faces in DirectX file order (+X, -X, +Y, -Y, +Z, -Z).
pub(crate) const CUBEMAP_FACE_LABELS: [&str; 6] = ["+X", "-X", "+Y", "-Y", "+Z", "-Z"];

/// Mouse modes that change how input is interpreted
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MouseMode {
    #[default]
    Browse, // Default: pan + zoom
    Navigate, // Mouse wheel = navigation
    Select,   // Box selection + zoom
}

impl MouseMode {
    pub fn next(&self) -> Self {
        match self {
            MouseMode::Browse => MouseMode::Navigate,
            MouseMode::Navigate => MouseMode::Select,
            MouseMode::Select => MouseMode::Browse,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            MouseMode::Browse => "Browse",
            MouseMode::Navigate => "Navigate",
            MouseMode::Select => "Select",
        }
    }
}

pub struct PhotonApp {
    pub(crate) images: Vec<PathBuf>,
    pub(crate) current_index: usize,
    pub(crate) texture_cache: LruCache<PathBuf, Arc<render::RenderImage>>,
    pub(crate) load_receiver: Option<Receiver<LoadResult>>,
    pub(crate) request_sender: Option<Sender<WorkerMessage>>,
    pub(crate) latest_req_id: Arc<AtomicU64>,
    pub(crate) sidebar_open: bool,
    pub(crate) is_loading: bool,
    pub(crate) target_path: Option<PathBuf>,
    pub(crate) image_dimensions: Option<(u32, u32)>,
    /// Colour space of the displayed image (Roadmap §9): shown in the info bar
    /// and used when re-uploading an edit so a linear source stays linear.
    pub(crate) current_color_space: Option<crate::image_loader::ColorSpace>,
    /// True when the displayed image is a float/HDR source (tonemapped in the
    /// shader); shown in the info bar.
    pub(crate) current_hdr: bool,
    /// Image Information window state (Roadmap.md §9): open flag, the finished
    /// probe for the displayed target, and the probe still in flight.
    pub(crate) info_open: bool,
    pub(crate) image_info: Option<(PathBuf, Result<image_info::ImageInfo, String>)>,
    pub(crate) info_probe: Option<(PathBuf, Receiver<Result<image_info::ImageInfo, String>>)>,
    pub(crate) zoom: f32,
    pub(crate) pan: egui::Vec2,
    /// Non-canvas chrome (menu bar, toolbar, info bar, sidebar) in points, as
    /// measured each frame in `main.rs`: viewport size minus the central
    /// panel's canvas rect. Zero before the first frame; window fit then
    /// sizes to the raw image.
    pub(crate) chrome: egui::Vec2,
    /// Derived minimum inner window size (Roadmap §3): the collapsed toolbar's
    /// measured width and the chrome height. Recomputed each frame by
    /// `update_min_window`, which pushes it to the OS when it changes and
    /// feeds the `AlwaysResize` fit floor.
    pub(crate) min_window: egui::Vec2,
    /// Last minimum sent to the OS as `MinInnerSize`, so the command is only
    /// sent when the derived minimum actually changes.
    pub(crate) pushed_min_window: egui::Vec2,
    /// Toolbar buttons hidden by overflow, counted in `HIDE_ORDER` order
    /// (`ui/toolbar.rs`). Not persisted; recomputed from the laid-out width.
    pub(crate) toolbar_hidden: usize,
    /// Last drawn width of each `HIDE_ORDER` button, for the reveal check on
    /// currently hidden buttons.
    pub(crate) toolbar_hidden_widths: Vec<f32>,
    /// Measured minimum toolbar width: the fully collapsed row plus panel
    /// margins. Zero before the first toolbar frame.
    pub(crate) toolbar_min_width: f32,
    pub(crate) selection_image_rect: Option<egui::Rect>,
    pub(crate) selection_start: Option<egui::Pos2>,
    pub(crate) mode: MouseMode,
    pub(crate) last_mouse_pos: egui::Pos2,
    pub(crate) device: Option<Device>,
    pub(crate) queue: Option<Arc<wgpu::Queue>>,
    pub(crate) render_state: Option<Arc<RenderState>>,
    /// Pipeline + bind group layouts for the image canvas pass; built at
    /// startup against the surface format and shared with the loader worker.
    pub(crate) image_renderer: Option<Arc<render::ImageRendererState>>,
    /// The displayed image, GPU-resident. `None` while nothing is loaded.
    pub(crate) displayed_image: Option<Arc<render::RenderImage>>,
    pub(crate) settings: AppSettings,
    pub(crate) last_font_size: f32,
    /// System theme the current palette was derived from, while
    /// `Appearance::System` is selected; `None` otherwise.
    pub(crate) last_system_theme: Option<egui::Theme>,
    /// Last live OS theme read (System palette family + UI font). Refreshed
    /// at startup and on OS theme flips, not per frame.
    pub(crate) system_theme: system_theme::SystemTheme,
    /// The XDG portal's dark/light report (Linux); fills in where winit
    /// reports nothing. Drained from `portal_theme_rx` each frame.
    pub(crate) portal_system_theme: Option<egui::Theme>,
    pub(crate) portal_theme_rx: Option<std::sync::mpsc::Receiver<Option<egui::Theme>>>,
    pub(crate) settings_open: bool,
    pub(crate) is_pasted: bool,
    pub(crate) needs_fit: bool,
    pub(crate) dir_load_receiver: Option<Receiver<Vec<PathBuf>>>,
    /// The opened folder the opt-in watcher watches; `None` for playlists.
    /// Kept while watching is off so opting in starts watching the open folder.
    pub(crate) watched_dir: Option<PathBuf>,
    /// Watcher-produced refreshed listings for the open directory.
    pub(crate) dir_watch_receiver: Option<Receiver<DirWatchMessage>>,
    /// Dropping this sender stops the directory watcher thread. Both channels
    /// are present only while the opt-in `watch_folder` setting is on.
    pub(crate) dir_watch_stop: Option<Sender<()>>,
    /// Last-seen modification time of the displayed image, used by the
    /// directory watcher to decide whether the file actually changed on disk.
    pub(crate) current_mtime: Option<std::time::SystemTime>,
    /// Which frame/page of `displayed_image` is shown.
    pub(crate) current_frame: usize,
    /// Which layer (cubemap face / array entry) of the current frame is shown.
    pub(crate) current_layer: usize,
    /// True when the loaded layers are cubemap faces (drives face labels).
    pub(crate) layers_are_cubemap: bool,
    /// Animation playback state: whether the clock runs, when the current
    /// frame started, and how many full passes completed.
    pub(crate) animation_playing: bool,
    pub(crate) animation_frame_started: Option<Instant>,
    pub(crate) animation_loops_done: u32,
    /// Animation frames requested but not yet answered, with their send
    /// time (for the decode-latency estimate that sizes the lookahead).
    pub(crate) animation_in_flight: VecDeque<(usize, Instant)>,
    /// Highest frame index requested; the next request continues from here.
    pub(crate) animation_requested_through: usize,
    /// Highest frame index ever requested for the current target; a seek
    /// rewinds `animation_requested_through` (the lookahead restarts behind
    /// the frontier) but never this, so the texture sidebar's frame cards do
    /// not vanish when a seek drops cached frames.
    pub(crate) animation_frame_frontier: usize,
    /// A watched folder emptied under the user; the empty-state overlay then
    /// offers the Open folder… affordance. The startup no-folder state does
    /// not. Cleared when a folder load starts.
    pub(crate) folder_emptied: bool,
    /// Decoded-but-not-yet-displayed successors, in index order.
    pub(crate) animation_ready: VecDeque<AnimationReadyFrame>,
    /// Smoothed request→arrival latency: how long one frame takes to decode
    /// and upload under the current load. Sizes the lookahead.
    pub(crate) animation_decode_ewma: Option<Duration>,
    /// Lookahead used for the last top-up, for the counter's tooltip.
    pub(crate) animation_lookahead: usize,
    /// Bumped on every seek/target change; the worker skips requests from an
    /// older generation instead of decoding them.
    pub(crate) animation_generation: u64,
    /// Frame to show when a requested frame arrives (seek/step target).
    pub(crate) animation_pending_seek: Option<usize>,
    /// The requested frame is a loop restart; increment the loop count when
    /// it arrives.
    pub(crate) animation_pending_wrap: bool,
    /// A cached first frame is on screen and the active animation load is
    /// still in flight.
    pub(crate) animation_upgrade: bool,
    /// Total animation frames, once a decode reached the stream's end.
    pub(crate) animation_total: Option<usize>,
    /// Sender for the dedicated animation worker (`AnimationFetch`).
    pub(crate) animation_sender: Option<Sender<WorkerMessage>>,
    pub(crate) is_loading_dir: bool,
    pub(crate) scroll_to_target: bool,
    pub(crate) scroll_accumulator: f32,
    pub(crate) pasted_rgba: Option<Vec<u8>>,
    /// Decoded RGBA bytes of the image at `target_path`, indexed frame ->
    /// layer, set when its `Active` load completes. Lets copy/save work from
    /// memory instead of re-reading and re-decoding the file; cleared whenever
    /// the target changes.
    pub(crate) active_rgba: Option<Vec<Vec<Vec<u8>>>>,
    /// Receiver for the result of the most recent background save encode.
    pub(crate) save_status_receiver: Option<Receiver<Result<String, String>>>,
    /// Last save outcome, shown in the bottom bar until it expires.
    pub(crate) save_status: Option<SaveStatus>,
    /// Settings as of the last config-file write; `None` before the first
    /// load. Compared each frame to detect changes worth persisting.
    pub(crate) saved_settings: Option<AppSettings>,
    /// Active error overlay for the currently targeted image. `None` when
    /// the current target is fine (loading, loaded, or no target). Set by
    /// `check_load_complete` when a `LoadResult::Failed` for the active
    /// target arrives; cleared by navigation / paste / dir load.
    pub(crate) error_overlay: Option<StatusOverlay>,
    /// Pixel under the cursor in the image canvas, for the status-bar readout.
    /// `None` when the pointer is away from the image or no decoded bytes are
    /// available to sample (e.g. a cache-hit load).
    pub(crate) hovered_pixel: Option<HoveredPixel>,
    /// Batch Convert window state (Roadmap.md §5).
    pub(crate) batch: BatchState,
    /// Whole-image undo/redo history for interactive edits (Roadmap.md §4).
    /// Reset whenever the displayed target changes, so an edit history never
    /// leaks onto a different file.
    pub(crate) edit_undo: edit::UndoStack,
    /// Holds the current magnification across navigation (Roadmap.md §3).
    /// Gated by `settings.lock_zoom`; capturing the zoom is an explicit action.
    pub(crate) zoom_lock: view::ZoomLock,
    /// Set when a new image is displayed; the canvas consumes it to apply the
    /// window rules (Preferences → View → Window).
    pub(crate) pending_window_fit: bool,
    /// Whether the launch-time window rules have been applied. The first
    /// displayed image is the launch event for image-derived sizes.
    pub(crate) window_rules_applied: bool,
    /// Set when the user drags the window, so a position rule does not undo a
    /// deliberate move on the next image.
    pub(crate) window_moved_by_user: bool,
    /// Last geometry seen while the window was settled, for the Remember modes.
    pub(crate) window_geometry_seen: Option<window_rules::WindowGeometry>,
    /// Whether the window was maximized on the previous frame, so a restore can
    /// be detected and the restored rectangle saved.
    pub(crate) window_was_maximized: bool,
    /// The main window's native handle, for the Win32 work-area queries.
    #[cfg(windows)]
    pub(crate) window_hwnd: Option<*mut std::ffi::c_void>,
    /// egui texture and physical pixel size for the custom Windows titlebar icon.
    pub(crate) titlebar_icon: Option<(u32, egui::TextureHandle)>,
    /// Whether DWM accepted the Windows Mica backdrop attribute; None means pending.
    #[cfg(windows)]
    pub(crate) mica_backdrop: Option<bool>,
    /// Last DWM dark/light mode requested for Mica, kept in step with Photon.
    #[cfg(windows)]
    pub(crate) mica_dark_mode: Option<bool>,
    /// The Preferences window's selected page (index into its page list).
    pub(crate) preferences_page: usize,
    /// Effective shortcut table: defaults with `settings.shortcut_overrides`
    /// applied; rebuilt when the rebinding UI changes a binding (Roadmap §10).
    pub(crate) bindings: Vec<(Command, Option<egui::KeyboardShortcut>)>,
    /// While `Some`, the next captured key rebinds this command instead of
    /// dispatching (Settings → Shortcuts).
    pub(crate) binding_capture: Option<Command>,
    /// Operation chain from the command line, applied once the first image is
    /// displayed (Roadmap §10); consumed by `cli::check_cli_launch`.
    pub(crate) cli_ops: Option<Vec<image_op::ImageOp>>,
    /// `--save` target from the command line, written once `cli_ops` have
    /// applied.
    pub(crate) cli_save_to: Option<PathBuf>,
    /// Whether the texture inspection sidebar is shown (toggled by command).
    pub(crate) texture_sidebar_open: bool,
    /// Requests to the sidebar worker (thumbnails + mip/page display decodes).
    pub(crate) thumb_sender: Option<Sender<texture_sidebar::SidebarRequest>>,
    /// Results from the sidebar worker.
    pub(crate) thumb_receiver: Option<Receiver<texture_sidebar::SidebarResult>>,
    /// Thumbnail buffer, keyed per sub-image; never the canvas texture cache.
    pub(crate) thumb_cache: LruCache<texture_sidebar::ThumbKey, texture_sidebar::ThumbState>,
    /// Thumbnails the worker is currently decoding.
    pub(crate) thumb_in_flight: HashSet<texture_sidebar::ThumbKey>,
    /// Unanswered mip/page display decode, as `(kind, index)`.
    pub(crate) display_request: Option<(texture_sidebar::SubImageKind, usize)>,
    /// Mipmap level shown in the canvas (0 = the native display).
    pub(crate) current_mip: usize,
    /// ICO/cursor page shown in the canvas; `None` = the decoder's default
    /// (best) entry, `Some(i)` = the explicitly selected page.
    pub(crate) current_page: Option<usize>,
    /// Probed sub-image structure (DDS mips, ICO pages) of the current target.
    pub(crate) subimage_info: Option<(PathBuf, texture_sidebar::SubimageInfo)>,
    /// The header probe still in flight for the current target.
    pub(crate) subimage_probe: Option<(PathBuf, Receiver<texture_sidebar::SubimageInfo>)>,
}

impl PhotonApp {
    pub(crate) fn new() -> Self {
        Self {
            images: Vec::new(),
            current_index: 0,
            texture_cache: LruCache::new(NonZeroUsize::new(24).unwrap()),
            load_receiver: None,
            request_sender: None,
            latest_req_id: Arc::new(AtomicU64::new(0)),
            sidebar_open: false,
            is_loading: false,
            target_path: None,
            image_dimensions: None,
            current_color_space: None,
            current_hdr: false,
            info_open: false,
            image_info: None,
            info_probe: None,
            zoom: 1.0,
            pan: egui::Vec2::ZERO,
            chrome: egui::Vec2::ZERO,
            min_window: egui::Vec2::ZERO,
            pushed_min_window: egui::Vec2::ZERO,
            toolbar_hidden: 0,
            toolbar_hidden_widths: vec![0.0; crate::ui::toolbar::HIDE_ORDER.len()],
            toolbar_min_width: 0.0,
            selection_image_rect: None,
            selection_start: None,
            mode: MouseMode::Browse,
            last_mouse_pos: egui::Pos2::ZERO,
            device: None,
            queue: None,
            render_state: None,
            image_renderer: None,
            displayed_image: None,
            settings: AppSettings::default(),
            last_font_size: 16.0,
            last_system_theme: None,
            system_theme: system_theme::SystemTheme::read(),
            portal_system_theme: None,
            portal_theme_rx: None,
            settings_open: false,
            is_pasted: false,
            needs_fit: false,
            dir_load_receiver: None,
            watched_dir: None,
            dir_watch_receiver: None,
            dir_watch_stop: None,
            current_mtime: None,
            current_frame: 0,
            current_layer: 0,
            layers_are_cubemap: false,
            animation_playing: false,
            animation_frame_started: None,
            animation_loops_done: 0,
            animation_in_flight: VecDeque::new(),
            animation_requested_through: 0,
            animation_frame_frontier: 0,
            folder_emptied: false,
            animation_ready: VecDeque::new(),
            animation_decode_ewma: None,
            animation_lookahead: 1,
            animation_generation: 0,
            animation_pending_seek: None,
            animation_pending_wrap: false,
            animation_upgrade: false,
            animation_total: None,
            animation_sender: None,
            is_loading_dir: false,
            scroll_to_target: false,
            scroll_accumulator: 0.0,
            pasted_rgba: None,
            active_rgba: None,
            save_status_receiver: None,
            save_status: None,
            saved_settings: None,
            error_overlay: None,
            hovered_pixel: None,
            batch: BatchState::default(),
            edit_undo: edit::UndoStack::new(),
            zoom_lock: view::ZoomLock::new(),
            pending_window_fit: false,
            window_rules_applied: false,
            window_moved_by_user: false,
            window_geometry_seen: None,
            window_was_maximized: false,
            #[cfg(windows)]
            window_hwnd: None,
            titlebar_icon: None,
            #[cfg(windows)]
            mica_backdrop: None,
            #[cfg(windows)]
            mica_dark_mode: None,
            preferences_page: 0,
            bindings: crate::commands::effective_bindings(&[]),
            binding_capture: None,
            cli_ops: None,
            cli_save_to: None,
            texture_sidebar_open: false,
            thumb_sender: None,
            thumb_receiver: None,
            thumb_cache: LruCache::new(
                NonZeroUsize::new(texture_sidebar::THUMB_CACHE_CAP).unwrap(),
            ),
            thumb_in_flight: HashSet::new(),
            display_request: None,
            current_mip: 0,
            current_page: None,
            subimage_info: None,
            subimage_probe: None,
        }
    }

    pub(crate) fn cycle_mode(&mut self) {
        self.mode = self.mode.next();
        self.selection_image_rect = None;
        self.selection_start = None;
    }

    /// Enable or disable lock-zoom (Roadmap §3). Enabling captures the current
    /// magnification; disabling releases it. Shared by the Settings checkbox and
    /// the View menu so both stay in sync.
    pub(crate) fn set_zoom_lock(&mut self, locked: bool) {
        self.settings.lock_zoom = locked;
        if locked {
            self.zoom_lock.lock(self.zoom);
        } else {
            self.zoom_lock.unlock();
        }
    }

    /// Display layer `index` of the current frame (cubemap face / array entry).
    /// All layers share dimensions, so zoom and pan are untouched.
    pub(crate) fn select_layer(&mut self, index: usize) {
        let layers = self
            .displayed_image
            .as_ref()
            .map_or(0, |image| image.layer_count(self.current_frame));
        if index >= layers {
            return;
        }
        self.current_layer = index;
    }

    /// Number of frames in the displayed image (1 for a still).
    pub(crate) fn frame_count(&self) -> usize {
        self.displayed_image
            .as_ref()
            .map_or(0, |image| image.frame_count())
    }

    /// Whether the displayed image is an animation (including a first-frame
    /// preload that is still being upgraded).
    pub(crate) fn is_animation(&self) -> bool {
        self.displayed_image
            .as_ref()
            .is_some_and(|image| image.is_animation())
    }

    /// Bottom-bar label for layer `index` of the displayed image: cubemap
    /// face names where known, 1-based numbers otherwise.
    pub(crate) fn layer_label(&self, index: usize) -> String {
        if self.layers_are_cubemap {
            CUBEMAP_FACE_LABELS
                .get(index)
                .map(|s| (*s).to_string())
                .unwrap_or_else(|| (index + 1).to_string())
        } else {
            (index + 1).to_string()
        }
    }

    pub(crate) fn next_image(&mut self) {
        if self.images.is_empty() {
            return;
        }
        self.error_overlay = None;
        if self.is_pasted {
            self.is_pasted = false;
        }
        self.current_index = (self.current_index + 1) % self.images.len();
        self.request_current();
    }

    pub(crate) fn prev_image(&mut self) {
        if self.images.is_empty() {
            return;
        }
        self.error_overlay = None;
        if self.is_pasted {
            self.is_pasted = false;
            self.request_current(); // Return to the pre-paste image
        } else {
            if self.current_index == 0 {
                self.current_index = self.images.len() - 1;
            } else {
                self.current_index -= 1;
            }
            self.request_current();
        }
    }

    pub(crate) fn open_file(&mut self) {
        let file = rfd::FileDialog::new()
            // Same list the directory walker uses, so the dialog and the
            // listing can't drift apart.
            .add_filter("Images", crate::dir_walker::SUPPORTED_EXTENSIONS)
            .pick_file();

        if let Some(path) = file {
            self.open_path(path);
        }
    }

    /// Pick a folder through the directory picker and open it. Also the
    /// empty-state overlay's affordance.
    pub(crate) fn open_folder(&mut self) {
        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            self.open_path(dir);
        }
    }

    /// Open a file (loading its parent folder around it, like the Open
    /// dialog) or a folder directly. Also the drag-and-drop entry point.
    pub(crate) fn open_path(&mut self, path: PathBuf) {
        if path.is_dir() {
            self.load_directory(&path);
        } else {
            self.is_pasted = false;
            self.target_path = Some(path.clone());
            if let Some(parent) = path.parent() {
                self.load_directory(parent);
            }
        }
    }
}
