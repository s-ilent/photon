//! Batch Convert window (Roadmap.md §5): the interactive front end for the
//! `crate::app::batch` engine. Mirrors `ui_settings_window` in style, keeps the
//! window body in a free function over `&mut BatchState` (so it never borrows
//! the whole `PhotonApp`), and runs conversions on a background thread —
//! reporting through the `BatchMessage` channel drained in `check_batch_status`.

use crate::app::batch::{
    self, ConversionJob, FileStatus, OutputFormat, OverwriteDecision, OverwritePolicy,
    RenameProbeState, RenameStatus, SaveOptions,
};
use crate::app::icons;
use crate::app::image_op::{self, FilterKind, ImageOp, ResampleFilter};
use crate::app::theme;
use crate::app::{BatchMessage, BatchState, PendingConflict, PhotonApp};
use crate::ui::{FORM_SPACING, form_field, form_label};
use eframe::egui;
use egui_extras::{Column, TableBuilder};
use fluent_egui::winui::FluentButton;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::Duration;

/// One entry of the "add step" combo. Kept as a small ordinal list so the
/// selection can live in [`BatchState`] as a plain `usize`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum OperationChoice {
    Rotate90,
    Rotate180,
    Rotate270,
    FlipHorizontal,
    FlipVertical,
    Grayscale,
    Negative,
    Resize,
    Filter(FilterKind),
}

impl OperationChoice {
    const ALL: [OperationChoice; 15] = [
        OperationChoice::Rotate90,
        OperationChoice::Rotate180,
        OperationChoice::Rotate270,
        OperationChoice::FlipHorizontal,
        OperationChoice::FlipVertical,
        OperationChoice::Grayscale,
        OperationChoice::Negative,
        OperationChoice::Resize,
        OperationChoice::Filter(FilterKind::Blur),
        OperationChoice::Filter(FilterKind::Soften),
        OperationChoice::Filter(FilterKind::Sharpen),
        OperationChoice::Filter(FilterKind::Gaussian3),
        OperationChoice::Filter(FilterKind::Gaussian5),
        OperationChoice::Filter(FilterKind::Emboss),
        OperationChoice::Filter(FilterKind::Edge),
    ];

    fn label(self) -> &'static str {
        match self {
            OperationChoice::Rotate90 => "Rotate 90",
            OperationChoice::Rotate180 => "Rotate 180",
            OperationChoice::Rotate270 => "Rotate 270",
            OperationChoice::FlipHorizontal => "Flip horizontal",
            OperationChoice::FlipVertical => "Flip vertical",
            OperationChoice::Grayscale => "Grayscale",
            OperationChoice::Negative => "Negative",
            OperationChoice::Resize => "Resize",
            OperationChoice::Filter(kind) => kind.label(),
        }
    }

    /// Build the engine operation for this choice. `width`/`height` of `0` mean
    /// "auto" (keep aspect ratio); a resize with both unset is a no-op and
    /// returns `None` so the UI doesn't queue a step that does nothing.
    fn to_operation(self, width: u32, height: u32, filter: ResampleFilter) -> Option<ImageOp> {
        Some(match self {
            OperationChoice::Rotate90 => ImageOp::RotateRight,
            OperationChoice::Rotate180 => ImageOp::Rotate180,
            OperationChoice::Rotate270 => ImageOp::RotateLeft,
            OperationChoice::FlipHorizontal => ImageOp::FlipHorizontal,
            OperationChoice::FlipVertical => ImageOp::FlipVertical,
            OperationChoice::Grayscale => ImageOp::Grayscale,
            OperationChoice::Negative => ImageOp::Negative,
            OperationChoice::Filter(kind) => ImageOp::Filter(kind),
            OperationChoice::Resize => {
                if width == 0 && height == 0 {
                    return None;
                }
                ImageOp::Resize {
                    width: (width != 0).then_some(width),
                    height: (height != 0).then_some(height),
                    filter,
                }
            }
        })
    }
}

fn filter_label(filter: ResampleFilter) -> &'static str {
    match filter {
        ResampleFilter::Nearest => "Nearest",
        ResampleFilter::Triangle => "Triangle",
        ResampleFilter::CatmullRom => "Catmull-Rom",
        ResampleFilter::Gaussian => "Gaussian",
        ResampleFilter::Lanczos3 => "Lanczos3",
    }
}

/// Index of the Resize choice in [`OperationChoice::ALL`]; the render check
/// opens the dialog already on it to show the parameter rows.
#[cfg(test)]
pub(crate) fn resize_choice_index() -> usize {
    OperationChoice::ALL
        .iter()
        .position(|choice| *choice == OperationChoice::Resize)
        .expect("Resize is a choice")
}

fn operation_label(op: &ImageOp) -> String {
    match op {
        ImageOp::RotateRight => "Rotate 90".to_string(),
        ImageOp::Rotate180 => "Rotate 180".to_string(),
        ImageOp::RotateLeft => "Rotate 270".to_string(),
        ImageOp::FlipHorizontal => "Flip horizontal".to_string(),
        ImageOp::FlipVertical => "Flip vertical".to_string(),
        ImageOp::Grayscale => "Grayscale".to_string(),
        ImageOp::Negative => "Negative".to_string(),
        ImageOp::Filter(kind) => kind.label().to_string(),
        ImageOp::Crop {
            left,
            top,
            right,
            bottom,
        } => format!("Crop {left},{top},{right},{bottom}"),
        ImageOp::Resize {
            width,
            height,
            filter,
        } => {
            let w = width
                .map(|v| v.to_string())
                .unwrap_or_else(|| "auto".to_string());
            let h = height
                .map(|v| v.to_string())
                .unwrap_or_else(|| "auto".to_string());
            format!("Resize {}x{} ({})", w, h, filter_label(*filter))
        }
    }
}

/// Plain-text status for one row: Success / Skipped / Failed, uncoloured, as
/// the rest of the project keeps status text.
/// What the per-file status cell draws: a font glyph by name, or the
/// token-drawn minus for "skipped" (the font's minus codepoints are
/// scrambled).
enum StatusMark {
    Glyph(&'static str),
    Minus,
}

fn status_mark(status: &Option<FileStatus>) -> StatusMark {
    match status {
        Some(FileStatus::Success) => StatusMark::Glyph("CheckMark"),
        Some(FileStatus::Failed(_)) => StatusMark::Glyph("ErrorMark"),
        _ => StatusMark::Minus,
    }
}

fn status_label(status: &Option<FileStatus>) -> String {
    match status {
        None => "-".to_string(),
        Some(FileStatus::Success) => "Success".to_string(),
        Some(FileStatus::Skipped(reason)) => format!("Skipped ({})", reason),
        Some(FileStatus::Failed(error)) => format!("Failed: {}", error),
    }
}

/// Count `(success, skipped, failed)` among the reported statuses. `None`
/// (not yet reported) is ignored so the summary can be shown mid-run too.
fn summarize(statuses: &[Option<FileStatus>]) -> (usize, usize, usize) {
    let mut success = 0;
    let mut skipped = 0;
    let mut failed = 0;
    for status in statuses.iter().flatten() {
        match status {
            FileStatus::Success => success += 1,
            FileStatus::Skipped(_) => skipped += 1,
            FileStatus::Failed(_) => failed += 1,
        }
    }
    (success, skipped, failed)
}

/// Build one [`ConversionJob`] per source file, all sharing the run's format
/// and operation chain. The output folder is the chosen `target_dir`, or each
/// file's own directory when none was chosen. Encoder settings travel
/// separately as [`SaveOptions`]. Pure — no I/O.
fn build_jobs(
    files: &[PathBuf],
    target_dir: Option<&Path>,
    format: OutputFormat,
    operations: &[ImageOp],
) -> Vec<ConversionJob> {
    files
        .iter()
        .map(|source| ConversionJob {
            source: source.clone(),
            target_dir: target_dir
                .map(Path::to_path_buf)
                .unwrap_or_else(|| source.parent().unwrap_or(Path::new(".")).to_path_buf()),
            format,
            operations: operations.to_vec(),
        })
        .collect()
}

/// Append `paths` to the queue, skipping any already present (order preserved).
fn add_files(batch: &mut BatchState, paths: Vec<PathBuf>) {
    for path in paths {
        if !batch.files.contains(&path) {
            batch.files.push(path);
        }
    }
    batch.rename_status.clear();
}

/// Convert `jobs` on a background thread and report progress plus the per-file
/// statuses back over the returned channel. `run_batch_with_progress` fans the
/// work out across `rayon`'s pool and reports `(done, total)` as files finish,
/// so the progress bar is determinate; the final `Finished` message arrives once
/// every file is done.
///
/// `Ask` runs serially: each conflict sends `BatchMessage::Conflict` with a
/// reply sender and blocks until the window answers. A dropped reply sender
/// (window closed) is treated as `Skip`, so the worker cannot hang.
fn spawn_batch(
    jobs: Vec<ConversionJob>,
    policy: OverwritePolicy,
    options: SaveOptions,
) -> Receiver<BatchMessage> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let progress_tx = tx.clone();
        let statuses = if policy == OverwritePolicy::Ask {
            let conflict_tx = tx.clone();
            batch::run_batch_with_ask(
                &jobs,
                &options,
                move |done, total| {
                    let _ = progress_tx.send(BatchMessage::Progress { done, total });
                },
                move |target| {
                    let (reply, answer) = channel();
                    if conflict_tx
                        .send(BatchMessage::Conflict { target, reply })
                        .is_err()
                    {
                        return OverwriteDecision::Skip;
                    }
                    answer.recv().unwrap_or(OverwriteDecision::Skip)
                },
            )
        } else {
            batch::run_batch_with_progress(&jobs, policy, &options, move |done, total| {
                let _ = progress_tx.send(BatchMessage::Progress { done, total });
            })
        };
        let _ = tx.send(BatchMessage::Finished(statuses));
    });
    rx
}

/// Re-derive the recipe field's text from the chain (after a button changed
/// it). Typed edits flow the other way: text parses into `operations`.
fn sync_recipe_text(batch: &mut BatchState) {
    batch.recipe_text = image_op::recipe_text(&batch.operations);
}

fn start_batch(batch: &mut BatchState) {
    if batch.files.is_empty() {
        return;
    }
    let jobs = build_jobs(
        &batch.files,
        batch.output_dir.as_deref(),
        batch.format,
        &batch.operations,
    );
    batch.statuses = vec![None; jobs.len()];
    batch.progress = (0, jobs.len());
    batch.running = true;
    batch.receiver = Some(spawn_batch(jobs, batch.overwrite, batch.save_options));
}

impl PhotonApp {
    /// Poll the background batch run and swap in its statuses. Called every
    /// frame (like `check_save_status`), so a run finishes even if the window
    /// has been closed; `request_repaint` keeps the spinner and progress bar
    /// animating while it works.
    pub(crate) fn check_batch_status(&mut self, ctx: &egui::Context) {
        // A closed window cannot answer a prompt. Dropping the pending reply
        // sender makes the worker skip that file and continue (never deadlock).
        if !self.batch.open {
            self.batch.conflict = None;
        }
        loop {
            let Some(receiver) = self.batch.receiver.take() else {
                break;
            };
            match receiver.try_recv() {
                Ok(BatchMessage::Progress { done, total }) => {
                    self.batch.progress = (done, total);
                    self.batch.receiver = Some(receiver);
                    ctx.request_repaint();
                }
                Ok(BatchMessage::Conflict { target, reply }) => {
                    if self.batch.open && self.batch.conflict.is_none() {
                        self.batch.conflict = Some(PendingConflict { target, reply });
                    }
                    // Closed window or a lost dialog: dropping `reply` answers
                    // Skip, and the worker moves on. It is blocked meanwhile,
                    // so no further messages can arrive.
                    self.batch.receiver = Some(receiver);
                    ctx.request_repaint();
                    break;
                }
                Ok(BatchMessage::Finished(statuses)) => {
                    self.batch.statuses = statuses.into_iter().map(Some).collect();
                    self.batch.running = false;
                    ctx.request_repaint();
                    break;
                }
                Err(TryRecvError::Empty) => {
                    self.batch.receiver = Some(receiver);
                    ctx.request_repaint();
                    break;
                }
                Err(TryRecvError::Disconnected) => {
                    self.batch.running = false;
                    ctx.request_repaint();
                    break;
                }
            }
        }
    }
}

/// Render the Batch Convert surface while it is open: a native OS child
/// window (viewport), not an in-app pane — its title bar, resizing and close
/// button belong to the window manager. Called from `main` each frame, after
/// the panels, so the body's state edits land as complete passes.
pub(crate) fn show(
    ctx: &egui::Context,
    batch: &mut BatchState,
    images: &[PathBuf],
    pos: Option<egui::Pos2>,
) {
    if !batch.open {
        return;
    }
    let mut builder = egui::ViewportBuilder::default()
        .with_title("Batch Convert")
        // Default shows the file table plus the options/operations stack; a
        // short window scrolls the stack with the Run row pinned.
        .with_inner_size([640.0, 560.0])
        .with_min_inner_size([380.0, 260.0])
        .with_active(true);
    // Open beside the main window, on its monitor, rather than wherever the
    // OS would place an unpositioned child.
    if let Some(pos) = pos {
        builder = builder.with_position(pos);
    }
    if ctx.embed_viewports() {
        // No native child windows on this platform: drop the OS-window
        // contract so the embedded fallback follows its host canvas.
        builder.min_inner_size = None;
    }
    ctx.show_viewport_immediate(
        egui::ViewportId::from_hash_of("batch_convert"),
        builder,
        |ui, class| {
            if class == egui::ViewportClass::Immediate {
                if ui.input(|i| i.viewport().close_requested()) {
                    batch.open = false;
                    // Dropping the prompt answers No, so a run blocked on it
                    // finishes instead of waiting for a window nobody sees.
                    batch.conflict = None;
                    batch.add_step_open = false;
                    return;
                }
                egui::CentralPanel::default().show(ui, |ui| {
                    batch_window_body(ui, batch, images);
                });
            } else {
                batch_window_body(ui, batch, images);
            }
        },
    );
}

/// The window body. A free function over the batch state and the app's current
/// file list, so the viewport closure captures disjoint fields of `PhotonApp`
/// rather than the whole app.
///
/// The file table is the flexible element: it takes the window height minus
/// the compact control stack below it, and scrolls internally. The stack's
/// natural height does not depend on the table, so the table is sized with the
/// height measured on the previous frame (egui memory); the value settles once
/// and is stable from then on. The stack is laid out in a rect that reaches
/// past the window bottom, so its own measurement can never be squeezed by the
/// space the table left — which is what would make the two sizes feed back
/// into each other. When a short window cannot show the stack alongside the
/// table's share, the stack scrolls instead.
fn batch_window_body(ui: &mut egui::Ui, batch: &mut BatchState, images: &[PathBuf]) {
    poll_rename_probes(ui.ctx(), batch);
    let lower_id = egui::Id::unique("batch_lower_height");
    let full = ui.available_rect_before_wrap();
    let lower_last = ui
        .ctx()
        .memory(|m| m.data.get_temp::<f32>(lower_id).unwrap_or(360.0));

    // Never let the stack's measured height eat the file area's minimum: in a
    // window too short for both, the table keeps FILE_AREA_MIN and the stack
    // scrolls in what is left (unclamped, the two overlapped).
    let lower = lower_last.min((full.height() - FILE_AREA_MIN).max(0.0));
    let table_bottom = (full.bottom() - lower).max(full.top());
    let table_rect = egui::Rect::from_min_max(full.min, egui::pos2(full.right(), table_bottom));
    ui.scope_builder(
        egui::UiBuilder::new()
            .id_salt("batch_files")
            .max_rect(table_rect),
        |ui| file_list_section(ui, batch, images),
    );

    // The separator plus the Run row the stack always carries below its
    // scrollable part.
    let stack_reserve = ui.spacing().item_spacing.y
        + 6.0
        + ui.spacing().interact_size.y
        + ui.spacing().item_spacing.y;
    let stack_rect = egui::Rect::from_min_max(
        egui::pos2(full.left(), table_rect.bottom()),
        egui::pos2(full.right(), full.bottom() + 4000.0),
    );
    let stack = ui.scope_builder(
        egui::UiBuilder::new()
            .id_salt("batch_lower")
            .max_rect(stack_rect),
        |ui| {
            ui.separator();
            egui::ScrollArea::vertical()
                .auto_shrink([false, true])
                // The space actually left below the table — not `full` minus a
                // nominal file area, which let the stack run past the window
                // bottom and overlap the Run row whenever the table was taller
                // than that nominal share.
                .max_height((full.bottom() - table_rect.bottom() - stack_reserve).max(0.0))
                .show(ui, |ui| {
                    output_section(ui, batch);
                    ui.separator();
                    operations_section(ui, batch);
                    ui.separator();
                    recipe_section(ui, batch);
                });
            run_section(ui, batch);
        },
    );
    ui.ctx()
        .data_mut(|d| d.insert_temp(lower_id, stack.response.rect.height()));
    add_step_dialog(ui.ctx(), batch);
    conflict_dialog(ui.ctx(), batch);
}

/// Height the file area keeps for itself even in a short window, so the table
/// keeps a usable viewport while the control stack scrolls instead.
const FILE_AREA_MIN: f32 = 140.0;

/// egui_extras paints a line at every resizable column boundary every frame,
/// in `widgets.noninteractive.bg_stroke` — with the pointer elsewhere it is a
/// stray line cutting through the header and the rows. Make it invisible at
/// rest; the hovered and dragged strokes are different states, so grabbing a
/// boundary still draws it.
fn hide_column_dividers(ui: &mut egui::Ui) {
    ui.style_mut().visuals.widgets.noninteractive.bg_stroke = egui::Stroke::NONE;
}

/// Table header text, in the subdued tone. Not `ui.strong`: that resolves
/// through `Visuals::strong_text_color()` = `widgets.active.text_color()`,
/// the colour for the accent pressed fill, which does not read on the panel.
fn header_label(ui: &mut egui::Ui, text: &str) {
    ui.label(egui::RichText::new(text).color(theme::palette(ui.ctx()).subdued));
}

/// The file list table, with its add/clear actions below it and the count on
/// the same row. The action row's height is reserved before the table is
/// built, so the table fills exactly the space that is left.
fn file_list_section(ui: &mut egui::Ui, batch: &mut BatchState, images: &[PathBuf]) {
    let width = ui.available_width();
    let mut remove: Option<usize> = None;

    // The preview column appears only for a mask that parses; a malformed mask
    // is reported in the Rename section instead of as a column of errors.
    let parsed = (!batch.rename_mask.trim().is_empty())
        .then(|| batch::parse_mask(&batch.rename_mask).ok())
        .flatten();
    let show_preview = parsed.is_some();
    let show_rename_status = !batch.rename_status.is_empty();

    // Fill the remaining height and scroll internally, so a large window gets
    // a tall table instead of dead space below the content. The action row
    // below the table is one button-high line plus the item spacing. The table
    // is boxed into that budget: its header and the scroll area's internals
    // would otherwise make it overflow into the stack below.
    let actions_height =
        ui.text_style_height(&egui::TextStyle::Button) + 2.0 * ui.spacing().button_padding.y;
    let table_height =
        (ui.available_height() - actions_height - ui.spacing().item_spacing.y).max(40.0);
    ui.allocate_ui_with_layout(
        egui::vec2(width, table_height),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            hide_column_dividers(ui);
            // Percentage columns: the initial width follows the window share,
            // the user can drag it, and Path (remainder) absorbs the rest. The
            // salt names the column composition, so a preview/status column
            // appearing or vanishing cannot reuse widths stored for the other
            // composition.
            let mut table = TableBuilder::new(ui)
                .id_salt(("batch_file_list", show_preview, show_rename_status))
                .striped(true)
                .resizable(true)
                .column(
                    Column::initial(width * if show_preview { 0.22 } else { 0.28 })
                        .resizable(true)
                        .clip(true),
                );
            if show_preview {
                table = table.column(Column::initial(width * 0.36).resizable(true).clip(true));
            }
            // The path takes what is left and is the absorber, so the fixed
            // status columns never leave the window. It must be non-resizable:
            // a resizable remainder keeps its stored width instead of absorbing.
            table = table.column(Column::remainder().resizable(false).clip(true));
            table = table.column(Column::exact(26.0).resizable(false).clip(true));
            if show_rename_status {
                table = table.column(Column::exact(26.0).resizable(false).clip(true));
            }
            table
                .column(Column::exact(26.0).resizable(false).clip(true))
                .max_scroll_height(table_height)
                // TableBuilder defaults the body to a 200 pt minimum, which in a
                // short window would overflow the budget the table was given.
                .min_scrolled_height(0.0)
                .auto_shrink([false, false])
                .header(20.0, |mut header| {
                    header.col(|ui| {
                        header_label(ui, "Filename");
                    });
                    if show_preview {
                        header.col(|ui| {
                            header_label(ui, "New name");
                        });
                    }
                    header.col(|ui| {
                        header_label(ui, "Path");
                    });
                    header.col(|_ui| {});
                    if show_rename_status {
                        header.col(|_ui| {});
                    }
                    header.col(|_ui| {});
                })
                .body(|body| {
                    body.rows(22.0, batch.files.len(), |mut row| {
                        let index = row.index();
                        let path = &batch.files[index];
                        row.col(|ui| {
                            let name = path
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_else(|| path.display().to_string());
                            ui.label(name);
                        });
                        if let Some(parsed) = &parsed {
                            row.col(|ui| {
                                preview_cell(ui, parsed, batch, index, path);
                            });
                        }
                        row.col(|ui| {
                            let parent = path
                                .parent()
                                .map(|p| p.display().to_string())
                                .unwrap_or_default();
                            ui.label(parent).on_hover_text(path.display().to_string());
                        });
                        row.col(|ui| {
                            let status = batch.statuses.get(index).unwrap_or(&None);
                            let palette = theme::palette(ui.ctx());
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| match status_mark(status) {
                                    StatusMark::Glyph(name) => {
                                        ui.label(egui::RichText::new(icons::text(name)).color(
                                            if matches!(status, Some(FileStatus::Failed(_))) {
                                                palette.error
                                            } else {
                                                palette.fg
                                            },
                                        ))
                                        .on_hover_text(status_label(status));
                                    }
                                    StatusMark::Minus => {
                                        crate::ui::widgets::mark_minus(ui, palette.subdued)
                                            .on_hover_text(status_label(status));
                                    }
                                },
                            );
                        });
                        if show_rename_status {
                            row.col(|ui| {
                                rename_status_cell(
                                    ui,
                                    batch.rename_status.get(index).and_then(|s| s.as_ref()),
                                );
                            });
                        }
                        row.col(|ui| {
                            if ui.small_button(icons::text("ChromeClose")).clicked() {
                                remove = Some(index);
                            }
                        });
                    });
                });
        },
    );
    if let Some(index) = remove {
        let path = batch.files.remove(index);
        batch.rename_probes.remove(&path);
        if index < batch.statuses.len() {
            batch.statuses.remove(index);
        }
        if index < batch.rename_status.len() {
            batch.rename_status.remove(index);
        }
    }

    ui.horizontal(|ui| {
        if ui.add(FluentButton::new("Add files\u{2026}")).clicked() {
            let picked = rfd::FileDialog::new()
                .add_filter("Images", crate::dir_walker::SUPPORTED_EXTENSIONS)
                .pick_files();
            if let Some(paths) = picked {
                add_files(batch, paths);
            }
        }
        if ui.add(FluentButton::new("Add current folder")).clicked() {
            add_files(batch, images.to_vec());
        }
        if ui.add(FluentButton::subtle("Clear")).clicked() {
            batch.files.clear();
            batch.statuses.clear();
            batch.rename_status.clear();
            batch.rename_probes.clear();
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(format!("{} file(s)", batch.files.len()));
        });
    });
}

/// One row's computed new name. The probe runs on its own thread (see
/// [`ensure_rename_probes`]), so an unprobed row shows a placeholder and the
/// next frame fills it in — the UI never blocks on decoding.
fn preview_cell(
    ui: &mut egui::Ui,
    parsed: &batch::ParsedMask,
    batch: &BatchState,
    index: usize,
    path: &Path,
) {
    let result = match batch.rename_probes.get(path) {
        Some(RenameProbeState::Ready(data)) => {
            parsed.compute(data, index, &batch.rename_search, &batch.rename_replace)
        }
        Some(RenameProbeState::Failed(error)) => Err(error.clone()),
        None | Some(RenameProbeState::Pending) => {
            ui.label("\u{2026}");
            return;
        }
    };
    match result {
        Ok(name) => {
            ui.add(egui::Label::new(name.clone()).truncate())
                .on_hover_text(name);
        }
        Err(error) => {
            ui.label(egui::RichText::new("invalid").color(theme::palette(ui.ctx()).error))
                .on_hover_text(error);
        }
    }
}

fn rename_status_cell(ui: &mut egui::Ui, status: Option<&RenameStatus>) {
    let palette = theme::palette(ui.ctx());
    match status {
        None => {
            ui.add(fluent_egui::winui::ProgressRing::new(None).size(14.0));
        }
        Some(RenameStatus::Renamed) => {
            ui.label(egui::RichText::new(icons::text("CheckMark")).color(palette.fg))
                .on_hover_text("Renamed");
        }
        Some(RenameStatus::Unchanged) => {
            crate::ui::widgets::mark_minus(ui, palette.subdued).on_hover_text("Unchanged");
        }
        Some(RenameStatus::Failed(error)) => {
            ui.label(egui::RichText::new(icons::text("ErrorMark")).color(palette.error))
                .on_hover_text(error);
        }
    }
}
fn output_section(ui: &mut egui::Ui, batch: &mut BatchState) {
    egui::Grid::new("batch_output")
        .num_columns(2)
        .spacing([FORM_SPACING, crate::ui::metrics::ROW_GAP])
        .show(ui, |ui| {
            form_label(ui, crate::ui::metrics::BATCH_LABEL_WIDTH, "Format:");
            form_field(ui, |ui| {
                egui::ComboBox::from_id_salt("batch_format")
                    .selected_text(batch.format.extension().to_uppercase())
                    .show_ui(ui, |ui| {
                        #[allow(unused_mut)]
                        let mut formats = vec![
                            OutputFormat::Png,
                            OutputFormat::Jpeg,
                            OutputFormat::Gif,
                            OutputFormat::Bmp,
                            OutputFormat::Tiff,
                            OutputFormat::Webp,
                            OutputFormat::Tga,
                        ];
                        #[cfg(feature = "jxl-encode")]
                        formats.push(OutputFormat::Jxl);
                        for format in formats {
                            ui.selectable_value(
                                &mut batch.format,
                                format,
                                format.extension().to_uppercase(),
                            );
                        }
                    });
                if batch.format == OutputFormat::Jpeg {
                    ui.label("Quality:");
                    ui.add(
                        egui::DragValue::new(&mut batch.save_options.jpeg_quality).range(1..=100),
                    );
                }
                if batch.format == OutputFormat::Jxl {
                    ui.separator();
                    crate::ui::widgets::checkbox(
                        ui,
                        &mut batch.save_options.preserve_hdr,
                        "Preserve HDR",
                    )
                    .on_hover_text(
                        "Keep the float range when the operation chain is empty. Operations are RGBA8-only.",
                    );
                }
            });
            ui.end_row();

            form_label(
                ui,
                crate::ui::metrics::BATCH_LABEL_WIDTH,
                "If target exists:",
            );
            form_field(ui, |ui| {
                let selected = match batch.overwrite {
                    OverwritePolicy::Overwrite => "Overwrite",
                    OverwritePolicy::Skip => "Skip",
                    OverwritePolicy::Ask => "Ask",
                };
                fluent_egui::winui::fluent_combo_box("batch_overwrite", selected).show_ui(
                    ui,
                    |ui| {
                        for (policy, label) in [
                            (OverwritePolicy::Overwrite, "Overwrite"),
                            (OverwritePolicy::Skip, "Skip"),
                            // Each conflict prompts; the run is serial while asking.
                            (OverwritePolicy::Ask, "Ask"),
                        ] {
                            crate::ui::widgets::combo_row(ui, &mut batch.overwrite, policy, label);
                        }
                    },
                );
            });
            ui.end_row();

            form_label(ui, crate::ui::metrics::BATCH_LABEL_WIDTH, "Output folder:");
            form_field(ui, |ui| {
                if ui.add(FluentButton::new("Pick folder\u{2026}")).clicked()
                    && let Some(dir) = rfd::FileDialog::new().pick_folder()
                {
                    batch.output_dir = Some(dir);
                }
                match &batch.output_dir {
                    Some(dir) => {
                        ui.add(egui::Label::new(dir.display().to_string()).truncate());
                    }
                    None => {
                        ui.label("(none)");
                    }
                }
            });
            ui.end_row();
        });
}

/// Drain finished probes and schedule missing ones. The probe is the
/// headers-only `image_info::probe` plus one stat, run on a single worker
/// thread: the preview stays non-blocking, an unprobed row shows "…", and the
/// cache keeps each file probed once per path. Probes are only requested while
/// a mask is present, so the file table costs nothing when Rename is unused.
fn poll_rename_probes(ctx: &egui::Context, batch: &mut BatchState) {
    if let Some(receiver) = batch.rename_probe_rx.take() {
        let mut disconnected = false;
        loop {
            match receiver.try_recv() {
                Ok((path, result)) => {
                    let state = match result {
                        Ok(data) => RenameProbeState::Ready(data),
                        Err(error) => RenameProbeState::Failed(error),
                    };
                    batch.rename_probes.insert(path, state);
                    ctx.request_repaint();
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }
        if disconnected {
            batch.rename_probe_tx = None;
        } else {
            batch.rename_probe_rx = Some(receiver);
        }
    }

    if !batch.rename_mask.trim().is_empty() && !batch.files.is_empty() {
        if batch.rename_probe_tx.is_none() {
            let (request_tx, request_rx) = channel::<PathBuf>();
            let (result_tx, result_rx) = channel();
            std::thread::spawn(move || {
                while let Ok(path) = request_rx.recv() {
                    let result = batch::probe_rename_data(&path);
                    if result_tx.send((path, result)).is_err() {
                        break;
                    }
                }
            });
            batch.rename_probe_tx = Some(request_tx);
            batch.rename_probe_rx = Some(result_rx);
        }
        let mut requests = Vec::new();
        for path in &batch.files {
            if !batch.rename_probes.contains_key(path) {
                batch
                    .rename_probes
                    .insert(path.clone(), RenameProbeState::Pending);
                requests.push(path.clone());
            }
        }
        if let Some(sender) = &batch.rename_probe_tx {
            for path in requests {
                let _ = sender.send(path);
            }
        }
    }

    if batch
        .rename_probes
        .values()
        .any(|state| matches!(state, RenameProbeState::Pending))
    {
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

/// Apply needs a `Ready` probe for every queued file: it supplies both the
/// metadata tokens and the image attributes.
fn probes_settled(batch: &BatchState) -> bool {
    batch.files.iter().all(|path| {
        matches!(
            batch.rename_probes.get(path),
            Some(RenameProbeState::Ready(_))
        )
    })
}

/// First probe failure among the queued files, if any.
fn probe_failure(batch: &BatchState) -> Option<String> {
    batch
        .files
        .iter()
        .find_map(|path| match batch.rename_probes.get(path) {
            Some(RenameProbeState::Failed(error)) => Some(format!("{}: {error}", path.display())),
            _ => None,
        })
}

/// The rename form only; the Operations section supplies the sub-heading.
/// Rename edits file names, not pixels, so it is not a chain step.
fn rename_section(ui: &mut egui::Ui, batch: &mut BatchState) {
    let palette = theme::palette(ui.ctx());
    let parsed = if batch.rename_mask.trim().is_empty() {
        None
    } else {
        Some(batch::parse_mask(&batch.rename_mask))
    };
    let parsed_ok = parsed.as_ref().and_then(|result| result.as_ref().ok());
    let can_apply =
        !batch.running && !batch.files.is_empty() && parsed_ok.is_some() && probes_settled(batch);

    let mut apply = false;
    egui::Grid::new("batch_rename")
        .num_columns(2)
        .spacing([FORM_SPACING, crate::ui::metrics::ROW_GAP])
        .show(ui, |ui| {
            form_label(ui, crate::ui::metrics::BATCH_LABEL_WIDTH, "Mask:");
            ui.horizontal(|ui| {
                let apply_width = 52.0;
                let field_width =
                    (ui.available_width() - apply_width - ui.spacing().item_spacing.x).max(80.0);
                let mask = ui
                    .add_sized(
                        [field_width, ui.spacing().interact_size.y],
                        egui::TextEdit::singleline(&mut batch.rename_mask)
                            .id_salt("batch_rename_mask")
                            .font(egui::TextStyle::Monospace)
                            .hint_text("{name}_{width}x{height}"),
                    )
                    .on_hover_text(
                        "Tokens: {name} {ext} {size} {date} {time} {width} {height} {bpp} \
                         <start,step,digits>",
                    );
                if mask.changed() {
                    batch.rename_error = None;
                }
                if ui
                    .add_enabled(can_apply, egui::Button::new("Apply"))
                    .on_hover_text("Rename the queued files on disk")
                    .clicked()
                {
                    apply = true;
                }
            });
            ui.end_row();

            form_label(ui, crate::ui::metrics::BATCH_LABEL_WIDTH, "Search:");
            if ui
                .add(
                    egui::TextEdit::singleline(&mut batch.rename_search)
                        .id_salt("batch_rename_search")
                        .hint_text("literal text")
                        .desired_width(ui.available_width()),
                )
                .changed()
            {
                batch.rename_error = None;
            }
            ui.end_row();

            form_label(ui, crate::ui::metrics::BATCH_LABEL_WIDTH, "Replace:");
            if ui
                .add(
                    egui::TextEdit::singleline(&mut batch.rename_replace)
                        .id_salt("batch_rename_replace")
                        .hint_text("replacement")
                        .desired_width(ui.available_width()),
                )
                .changed()
            {
                batch.rename_error = None;
            }
            ui.end_row();
        });

    if let Some(Err(error)) = &parsed {
        ui.label(egui::RichText::new(error).color(palette.error));
    } else if let Some(error) = &batch.rename_error {
        ui.label(egui::RichText::new(error).color(palette.error));
    } else if let Some(error) = probe_failure(batch) {
        ui.label(egui::RichText::new(error).color(palette.error));
    } else if !batch.files.is_empty()
        && !batch.rename_mask.trim().is_empty()
        && !probes_settled(batch)
    {
        let what = if parsed_ok.is_some_and(|parsed| parsed.needs_image()) {
            "image attributes"
        } else {
            "file attributes"
        };
        ui.label(egui::RichText::new(format!("Reading {what}\u{2026}")).color(palette.subdued));
    }

    if apply && let Some(Ok(parsed)) = parsed {
        apply_rename(batch, &parsed);
    }
}

/// Apply is the only path that touches the filesystem. It computes every target
/// first, refuses the whole plan on a conflict, then renames in place and
/// updates the queue row by row. Rows keep their order, so no selection moves.
fn apply_rename(batch: &mut BatchState, parsed: &batch::ParsedMask) {
    batch.rename_error = None;
    let mut names = Vec::with_capacity(batch.files.len());
    for (index, path) in batch.files.iter().enumerate() {
        let data = match batch.rename_probes.get(path) {
            Some(RenameProbeState::Ready(data)) => data,
            Some(RenameProbeState::Failed(error)) => {
                batch.rename_error = Some(format!("{}: {error}", path.display()));
                return;
            }
            _ => {
                batch.rename_error = Some(format!("still reading {}", path.display()));
                return;
            }
        };
        match parsed.compute(data, index, &batch.rename_search, &batch.rename_replace) {
            Ok(name) => names.push(name),
            Err(error) => {
                batch.rename_error = Some(format!("{}: {error}", path.display()));
                return;
            }
        }
    }

    let targets = match batch::plan_renames(&batch.files, &names) {
        Ok(targets) => targets,
        Err(error) => {
            batch.rename_error = Some(error);
            return;
        }
    };
    let statuses = batch::run_renames(&batch.files, &targets);
    for (index, status) in statuses.iter().enumerate() {
        if matches!(status, RenameStatus::Renamed) {
            let old = std::mem::replace(&mut batch.files[index], targets[index].clone());
            batch.rename_probes.remove(&old);
        }
    }
    batch.rename_status = statuses.into_iter().map(Some).collect();
}

/// The interactive overwrite prompt (UI-DESIGN §4): one bold question naming
/// the file, the target path underneath, then the five verb answers. The
/// destructive answers are separated from the safe pair. A modal, not a
/// window: its backdrop blocks the paused run's controls behind it.
fn conflict_dialog(ctx: &egui::Context, batch: &mut BatchState) {
    let Some(pending) = &batch.conflict else {
        return;
    };
    let file_name = pending
        .target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| pending.target.display().to_string());
    let path = pending.target.display().to_string();
    let mut choice = None;
    let palette = theme::palette(ctx);
    egui::Modal::new(egui::Id::unique("batch_overwrite_prompt")).show(ctx, |ui| {
        ui.label(
            egui::RichText::new(format!("Overwrite \u{201c}{file_name}\u{201d}?"))
                .strong()
                .color(palette.fg),
        );
        ui.label(egui::RichText::new(path).small().color(palette.subdued));
        ui.add_space(ui.spacing().item_spacing.y);
        ui.horizontal(|ui| {
            if ui.add(FluentButton::accent("Yes")).clicked() {
                choice = Some(OverwriteDecision::Overwrite);
            }
            if ui.add(FluentButton::accent("Yes to all")).clicked() {
                choice = Some(OverwriteDecision::OverwriteAll);
            }
            ui.separator();
            if ui.add(FluentButton::subtle("No")).clicked() {
                choice = Some(OverwriteDecision::Skip);
            }
            if ui.add(FluentButton::subtle("No to all")).clicked() {
                choice = Some(OverwriteDecision::SkipAll);
            }
            ui.separator();
            if ui.add(FluentButton::subtle("Cancel")).clicked() {
                choice = Some(OverwriteDecision::Cancel);
            }
        });
    });
    if let Some(choice) = choice
        && let Some(pending) = batch.conflict.take()
    {
        let _ = pending.reply.send(choice);
    }
}

fn operations_section(ui: &mut egui::Ui, batch: &mut BatchState) {
    ui.label("Operations");
    sync_recipe_text(batch);

    let width = ui.available_width();
    let mut remove_op: Option<usize> = None;
    ui.scope(|ui| {
        hide_column_dividers(ui);
        TableBuilder::new(ui)
            .id_salt("batch_operations")
            .striped(true)
            .resizable(true)
            .column(Column::exact(26.0).resizable(false).clip(true))
            .column(Column::initial(width * 0.30).resizable(true).clip(true))
            .column(Column::remainder().resizable(false).clip(true))
            .column(Column::exact(26.0).resizable(false).clip(true))
            .max_scroll_height(120.0)
            .header(20.0, |mut header| {
                header.col(|ui| {
                    header_label(ui, "#");
                });
                header.col(|ui| {
                    header_label(ui, "Operation");
                });
                header.col(|ui| {
                    header_label(ui, "Switch");
                });
                header.col(|_ui| {});
            })
            .body(|body| {
                body.rows(22.0, batch.operations.len(), |mut row| {
                    let index = row.index();
                    let op = &batch.operations[index];
                    row.col(|ui| {
                        ui.label(format!("{}.", index + 1));
                    });
                    row.col(|ui| {
                        ui.label(operation_label(op));
                    });
                    row.col(|ui| {
                        ui.monospace(op.to_cli());
                    });
                    row.col(|ui| {
                        if ui.small_button(icons::text("ChromeClose")).clicked() {
                            remove_op = Some(index);
                        }
                    });
                });
            });
    });
    if let Some(index) = remove_op {
        batch.operations.remove(index);
        sync_recipe_text(batch);
    }

    if ui.add(FluentButton::new("Add step\u{2026}")).clicked() {
        batch.add_step_open = true;
    }

    ui.separator();
    ui.label(egui::RichText::new("Rename").color(theme::palette(ui.ctx()).subdued));
    rename_section(ui, batch);
}

/// The "Add step…" form: pick an operation, fill in only that operation's
/// parameters, then Add. The last-picked operation and its parameters persist
/// between openings. Esc, Cancel and a backdrop click close without adding.
fn add_step_dialog(ctx: &egui::Context, batch: &mut BatchState) {
    if !batch.add_step_open {
        return;
    }
    let palette = theme::palette(ctx);
    let choice = OperationChoice::ALL[batch.pending_op.min(OperationChoice::ALL.len() - 1)];
    let resizing = choice == OperationChoice::Resize;
    let mut add = false;
    let mut close = false;

    let response = egui::Modal::new(egui::Id::unique("batch_add_step")).show(ctx, |ui| {
        ui.label(egui::RichText::new("Add step").strong().color(palette.fg));
        ui.add_space(ui.spacing().item_spacing.y);
        egui::Grid::new("batch_add_step_form")
            .num_columns(2)
            .spacing([FORM_SPACING, crate::ui::metrics::ROW_GAP])
            .show(ui, |ui| {
                form_label(ui, crate::ui::metrics::BATCH_LABEL_WIDTH, "Operation:");
                fluent_egui::winui::fluent_combo_box("batch_op", choice.label()).show_ui(
                    ui,
                    |ui| {
                        for (index, option) in OperationChoice::ALL.iter().enumerate() {
                            crate::ui::widgets::combo_row(
                                ui,
                                &mut batch.pending_op,
                                index,
                                option.label(),
                            );
                        }
                    },
                );
                ui.end_row();

                if resizing {
                    form_label(ui, crate::ui::metrics::BATCH_LABEL_WIDTH, "Size:");
                    form_field(ui, |ui| {
                        ui.add(egui::DragValue::new(&mut batch.resize_width).range(0..=100_000));
                        ui.label("\u{d7}");
                        ui.add(egui::DragValue::new(&mut batch.resize_height).range(0..=100_000));
                    });
                    ui.end_row();

                    form_label(ui, crate::ui::metrics::BATCH_LABEL_WIDTH, "Filter:");
                    form_field(ui, |ui| {
                        fluent_egui::winui::fluent_combo_box(
                            "batch_filter",
                            filter_label(batch.resize_filter),
                        )
                        .show_ui(ui, |ui| {
                            for filter in [
                                ResampleFilter::Nearest,
                                ResampleFilter::Triangle,
                                ResampleFilter::CatmullRom,
                                ResampleFilter::Gaussian,
                                ResampleFilter::Lanczos3,
                            ] {
                                crate::ui::widgets::combo_row(
                                    ui,
                                    &mut batch.resize_filter,
                                    filter,
                                    filter_label(filter),
                                );
                            }
                        });
                    });
                    ui.end_row();
                }
            });
        if resizing {
            ui.label(
                egui::RichText::new("0 keeps the source size on that axis.")
                    .small()
                    .color(palette.subdued),
            );
        }
        ui.add_space(ui.spacing().item_spacing.y);
        ui.horizontal(|ui| {
            let operation =
                choice.to_operation(batch.resize_width, batch.resize_height, batch.resize_filter);
            if ui
                .add_enabled(operation.is_some(), egui::Button::new("Add"))
                .clicked()
            {
                add = true;
            }
            if ui.add(FluentButton::subtle("Cancel")).clicked() {
                close = true;
            }
        });
    });

    if add {
        // Re-read the picker: a selection made this frame is already stored.
        let choice = OperationChoice::ALL[batch.pending_op.min(OperationChoice::ALL.len() - 1)];
        if let Some(op) =
            choice.to_operation(batch.resize_width, batch.resize_height, batch.resize_filter)
        {
            batch.operations.push(op);
            sync_recipe_text(batch);
        }
        batch.add_step_open = false;
    } else if close || response.should_close() {
        batch.add_step_open = false;
    }
}
/// The operation chain as editable recipe text — the same serialisation the
/// command line takes. Edits re-parse into the chain live; a parse error is
/// shown and leaves the chain untouched. Ctrl+C/V belong to the field (the
/// app pauses command dispatch while a text field owns the keyboard).
fn recipe_section(ui: &mut egui::Ui, batch: &mut BatchState) {
    let palette = theme::palette(ui.ctx());
    ui.label("Recipe");
    let field = ui.add(
        egui::TextEdit::singleline(&mut batch.recipe_text)
            .id_salt("batch_recipe")
            .font(egui::TextStyle::Monospace)
            .desired_width(ui.available_width()),
    );
    if field.changed() {
        match image_op::parse_recipe(&batch.recipe_text) {
            Ok(ops) => {
                batch.operations = ops;
                batch.recipe_error = None;
            }
            Err(e) => batch.recipe_error = Some(e),
        }
    }
    if let Some(error) = &batch.recipe_error {
        ui.label(egui::RichText::new(error).color(palette.error));
    }
}

fn run_section(ui: &mut egui::Ui, batch: &mut BatchState) {
    let can_run = !batch.running && !batch.files.is_empty();
    ui.horizontal(|ui| {
        if batch.running {
            ui.add(egui::Spinner::new());
            ui.label("Converting\u{2026}");
        } else if !batch.statuses.is_empty() {
            let (success, skipped, failed) = summarize(&batch.statuses);
            ui.label(format!(
                "Done: {} success, {} skipped, {} failed",
                success, skipped, failed
            ));
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add_enabled(can_run, egui::Button::new("Run")).clicked() {
                start_batch(batch);
            }
        });
    });

    if batch.running {
        // Determinate: `run_batch_with_progress` reports (done, total).
        let (done, total) = batch.progress;
        let fraction = if total == 0 {
            0.0
        } else {
            done as f32 / total as f32
        };
        ui.add(fluent_egui::winui::FluentProgressBar::new(fraction).show_percentage(true));
    }
}
/// Render-check entry (see `ui::render_checks`): the body wrapped in the same
/// `CentralPanel` the native viewport builds, so the harness sees identical
/// geometry (panel margin included).
#[cfg(test)]
pub(crate) fn render_check_body(
    ui: &mut egui::Ui,
    batch: &mut BatchState,
    images: &[std::path::PathBuf],
) {
    egui::CentralPanel::default().show(ui, |ui| {
        batch_window_body(ui, batch, images);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_op() -> ImageOp {
        ImageOp::Resize {
            width: Some(100),
            height: None,
            filter: ResampleFilter::Lanczos3,
        }
    }

    #[test]
    fn build_jobs_maps_every_file_with_shared_settings() {
        let files = vec![PathBuf::from("/in/a.png"), PathBuf::from("/in/b.jpg")];
        let ops = vec![ImageOp::Grayscale, sample_op()];
        let jobs = build_jobs(&files, Some(Path::new("/out")), OutputFormat::Jpeg, &ops);

        assert_eq!(jobs.len(), 2);
        for (job, file) in jobs.iter().zip(&files) {
            assert_eq!(&job.source, file);
            assert_eq!(job.target_dir, PathBuf::from("/out"));
            assert_eq!(job.format, OutputFormat::Jpeg);
            assert_eq!(job.operations, ops);
        }
    }

    #[test]
    fn build_jobs_without_a_target_folder_writes_alongside_each_input() {
        let files = vec![PathBuf::from("/in/a.png"), PathBuf::from("/other/b.jpg")];
        let jobs = build_jobs(&files, None, OutputFormat::Jpeg, &[]);

        assert_eq!(jobs[0].target_dir, PathBuf::from("/in"));
        assert_eq!(jobs[1].target_dir, PathBuf::from("/other"));
    }

    #[test]
    fn status_label_is_plain_text_per_variant() {
        assert_eq!(status_label(&None), "-");
        assert_eq!(status_label(&Some(FileStatus::Success)), "Success");
        assert_eq!(
            status_label(&Some(FileStatus::Skipped("exists".to_string()))),
            "Skipped (exists)"
        );
        assert_eq!(
            status_label(&Some(FileStatus::Failed("boom".to_string()))),
            "Failed: boom"
        );
    }

    #[test]
    fn summarize_counts_each_outcome_and_ignores_pending() {
        let statuses = vec![
            Some(FileStatus::Success),
            None,
            Some(FileStatus::Skipped("exists".to_string())),
            Some(FileStatus::Failed("boom".to_string())),
            Some(FileStatus::Success),
        ];
        assert_eq!(summarize(&statuses), (2, 1, 1));
    }

    #[test]
    fn add_files_deduplicates_and_preserves_order() {
        let mut batch = BatchState::default();
        add_files(
            &mut batch,
            vec![
                PathBuf::from("/a.png"),
                PathBuf::from("/b.png"),
                PathBuf::from("/a.png"),
            ],
        );
        assert_eq!(
            batch.files,
            vec![PathBuf::from("/a.png"), PathBuf::from("/b.png")]
        );
    }

    #[test]
    fn resize_with_no_dimensions_queues_nothing() {
        assert_eq!(
            OperationChoice::Resize.to_operation(0, 0, ResampleFilter::Nearest),
            None
        );
        assert_eq!(
            OperationChoice::Grayscale.to_operation(0, 0, ResampleFilter::Nearest),
            Some(ImageOp::Grayscale)
        );
    }

    #[test]
    fn filter_choices_map_to_filter_operations() {
        for kind in [
            FilterKind::Blur,
            FilterKind::Soften,
            FilterKind::Sharpen,
            FilterKind::Gaussian3,
            FilterKind::Gaussian5,
            FilterKind::Emboss,
            FilterKind::Edge,
        ] {
            assert_eq!(
                OperationChoice::Filter(kind).to_operation(0, 0, ResampleFilter::Nearest),
                Some(ImageOp::Filter(kind)),
                "{kind:?} should build a Filter operation"
            );
        }
    }

    #[test]
    fn operation_choice_labels_are_nonempty_and_distinct() {
        let mut seen = std::collections::HashSet::new();
        for choice in OperationChoice::ALL {
            let label = choice.label();
            assert!(!label.is_empty());
            assert!(seen.insert(label), "duplicate operation label {label:?}");
        }
        assert_eq!(seen.len(), OperationChoice::ALL.len());
    }

    #[test]
    fn operation_label_covers_every_image_op_variant() {
        assert_eq!(operation_label(&ImageOp::RotateRight), "Rotate 90");
        assert_eq!(operation_label(&ImageOp::Rotate180), "Rotate 180");
        assert_eq!(operation_label(&ImageOp::RotateLeft), "Rotate 270");
        assert_eq!(operation_label(&ImageOp::FlipHorizontal), "Flip horizontal");
        assert_eq!(operation_label(&ImageOp::FlipVertical), "Flip vertical");
        assert_eq!(operation_label(&ImageOp::Grayscale), "Grayscale");
        assert_eq!(operation_label(&ImageOp::Negative), "Negative");
        assert_eq!(
            operation_label(&ImageOp::Filter(FilterKind::Blur)),
            FilterKind::Blur.label()
        );
        assert_eq!(
            operation_label(&ImageOp::Crop {
                left: 1,
                top: 2,
                right: 3,
                bottom: 4,
            }),
            "Crop 1,2,3,4"
        );
        assert_eq!(
            operation_label(&ImageOp::Resize {
                width: Some(100),
                height: None,
                filter: ResampleFilter::Lanczos3,
            }),
            "Resize 100xauto (Lanczos3)"
        );
        assert_eq!(
            operation_label(&ImageOp::Resize {
                width: None,
                height: Some(50),
                filter: ResampleFilter::Nearest,
            }),
            "Resize autox50 (Nearest)"
        );
        assert_eq!(
            operation_label(&ImageOp::Resize {
                width: None,
                height: None,
                filter: ResampleFilter::Triangle,
            }),
            "Resize autoxauto (Triangle)"
        );
    }

    #[test]
    fn filter_label_covers_all_five_variants_and_is_distinct() {
        let labels = [
            filter_label(ResampleFilter::Nearest),
            filter_label(ResampleFilter::Triangle),
            filter_label(ResampleFilter::CatmullRom),
            filter_label(ResampleFilter::Gaussian),
            filter_label(ResampleFilter::Lanczos3),
        ];
        assert_eq!(
            labels,
            ["Nearest", "Triangle", "Catmull-Rom", "Gaussian", "Lanczos3"]
        );
        let mut seen = std::collections::HashSet::new();
        for label in labels {
            assert!(seen.insert(label));
        }
        assert_eq!(seen.len(), 5);
    }

    #[test]
    fn status_mark_matches_all_four_states() {
        assert!(matches!(status_mark(&None), StatusMark::Minus));
        assert!(matches!(
            status_mark(&Some(FileStatus::Skipped("exists".to_string()))),
            StatusMark::Minus
        ));
        assert!(matches!(
            status_mark(&Some(FileStatus::Success)),
            StatusMark::Glyph("CheckMark")
        ));
        assert!(matches!(
            status_mark(&Some(FileStatus::Failed("boom".to_string()))),
            StatusMark::Glyph("ErrorMark")
        ));
    }

    #[test]
    fn probes_settled_mixes_empty_ready_pending_failed() {
        let mut batch = BatchState::default();
        assert!(probes_settled(&batch));

        batch.files.push(PathBuf::from("/a.png"));
        assert!(!probes_settled(&batch));

        batch
            .rename_probes
            .insert(PathBuf::from("/a.png"), RenameProbeState::Pending);
        assert!(!probes_settled(&batch));

        batch.rename_probes.insert(
            PathBuf::from("/a.png"),
            RenameProbeState::Failed("bad".to_string()),
        );
        assert!(!probes_settled(&batch));

        batch.rename_probes.insert(
            PathBuf::from("/a.png"),
            RenameProbeState::Ready(crate::app::batch::RenameData {
                stem: "a".to_string(),
                ext: "png".to_string(),
                size: 1,
                modified: None,
                image: None,
            }),
        );
        assert!(probes_settled(&batch));

        batch.files.push(PathBuf::from("/b.png"));
        batch.rename_probes.insert(
            PathBuf::from("/b.png"),
            RenameProbeState::Ready(crate::app::batch::RenameData {
                stem: "b".to_string(),
                ext: "png".to_string(),
                size: 2,
                modified: None,
                image: None,
            }),
        );
        assert!(probes_settled(&batch));
    }

    #[test]
    fn probe_failure_first_in_file_order_and_none() {
        let mut batch = BatchState::default();
        assert!(probe_failure(&batch).is_none());

        batch.files.push(PathBuf::from("/a.png"));
        batch.files.push(PathBuf::from("/b.png"));
        batch.rename_probes.insert(
            PathBuf::from("/a.png"),
            RenameProbeState::Ready(crate::app::batch::RenameData {
                stem: "a".to_string(),
                ext: "png".to_string(),
                size: 1,
                modified: None,
                image: None,
            }),
        );
        batch.rename_probes.insert(
            PathBuf::from("/b.png"),
            RenameProbeState::Failed("probe failed".to_string()),
        );
        let failure = probe_failure(&batch).expect("failure");
        assert_eq!(
            failure,
            format!("{}: probe failed", PathBuf::from("/b.png").display())
        );

        batch.rename_probes.clear();
        batch.rename_probes.insert(
            PathBuf::from("/a.png"),
            RenameProbeState::Failed("first".to_string()),
        );
        batch.rename_probes.insert(
            PathBuf::from("/b.png"),
            RenameProbeState::Failed("second".to_string()),
        );
        let failure = probe_failure(&batch).expect("failure");
        assert_eq!(
            failure,
            format!("{}: first", PathBuf::from("/a.png").display())
        );
    }
}

#[cfg(test)]
mod table_probe {
    //! The file table must emit its header and row text into the paint list.
    //! No GPU: this guards that the table builds at all; appearance is the
    //! render checks' job (`ui::render_checks`).
    use super::*;

    #[test]
    fn headers_paint() {
        let ctx = egui::Context::default();
        let mut batch = BatchState {
            files: vec![PathBuf::from("/tmp/a.png")],
            ..BatchState::default()
        };
        for frame in 0..2 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ctx| {
                let mut open = true;
                egui::Window::new("Batch Convert")
                    .open(&mut open)
                    .show(ctx, |ui| {
                        file_list_section(ui, &mut batch, &[]);
                    });
            });
            out.textures_delta.clear();
            let mut texts: Vec<String> = Vec::new();
            for clipped in &out.shapes {
                if let egui::Shape::Text(text) = &clipped.shape {
                    texts.push(text.galley.text().to_owned());
                }
            }
            let joined = texts.join(" | ");
            if frame == 1 {
                assert!(joined.contains("Filename"), "header text painted: {joined}");
                assert!(joined.contains("Path"), "header text painted: {joined}");
                assert!(joined.contains("a.png"), "row text painted: {joined}");
            }
        }
    }
}
