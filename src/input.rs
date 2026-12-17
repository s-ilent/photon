use crate::commands::Command;
use eframe::egui;

/// Scan this frame's input for commands, driven by the binding table passed in
/// (defaults with config overrides — see [`commands::effective_bindings`]).
///
/// GOTCHA: egui-winit rewrites Ctrl+C / Ctrl+V / Ctrl+X at the input layer
/// into `Event::Copy` / `Event::Paste` / `Event::Cut` (its TextEdit clipboard
/// path) — on winit platforms the corresponding `Event::Key`s never arrive,
/// so copy/paste cannot be matched with `consume_shortcut` alone. We listen
/// for the command events AND keep the key-shortcut checks as a fallback for
/// backends that don't rewrite; on any one platform only one path can fire.
/// App-level handling deliberately takes these events before any widget: the
/// caller skips dispatch while a TextEdit owns the keyboard
/// (`ctx.wants_keyboard_input()`), which is how the recipe field keeps its
/// Ctrl+C/V — egui's TextEdit consumes the rewritten Copy/Paste events itself.
pub(crate) fn take_commands(
    ctx: &egui::Context,
    bindings: &[(Command, Option<egui::KeyboardShortcut>)],
) -> Vec<Command> {
    let mut commands = Vec::new();

    ctx.input_mut(|i| {
        if i.events
            .iter()
            .any(|event| matches!(event, egui::Event::Copy))
        {
            push_once(&mut commands, Command::Copy);
        }
        if i.events
            .iter()
            .any(|event| matches!(event, egui::Event::Paste(_)))
        {
            push_once(&mut commands, Command::Paste);
        }
        i.events
            .retain(|event| !matches!(event, egui::Event::Copy | egui::Event::Paste(_)));

        // Key path, straight off the binding table. The Copy/Paste rows are
        // their raw-key fallback for backends that don't rewrite Ctrl+C/V;
        // `push_once` keeps that from double-firing with the events above.
        for &(command, shortcut) in bindings {
            if let Some(shortcut) = shortcut
                && i.consume_shortcut(&shortcut)
            {
                push_once(&mut commands, command);
            }
        }
    });

    commands
}

/// Take the clipboard image egui-winit attached to this frame's Ctrl+V, if
/// any (it emits `Event::PasteImage` when the clipboard holds no usable text).
/// The event is consumed either way so no widget sees it. Conversion to RGBA8
/// is the caller's job — see `app::clipboard::color_image_to_rgba`.
pub(crate) fn take_pasted_image(ctx: &egui::Context) -> Option<std::sync::Arc<egui::ColorImage>> {
    ctx.input_mut(|i| {
        let mut pasted = None;
        i.events.retain_mut(|event| {
            if let egui::Event::PasteImage(image) = event {
                pasted = Some(image.clone());
                false
            } else {
                true
            }
        });
        pasted
    })
}

/// Append `command` unless a binding for it already fired this frame, so a
/// command bound to two keys (e.g. Space and →) still yields one entry.
fn push_once(commands: &mut Vec<Command>, command: Command) {
    if !commands.contains(&command) {
        commands.push(command);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands;

    fn with_events(events: Vec<egui::Event>) -> Vec<Command> {
        let ctx = egui::Context::default();
        let raw = egui::RawInput {
            events,
            ..Default::default()
        };
        ctx.begin_pass(raw);
        let commands = take_commands(&ctx, commands::default_bindings());
        let mut output = ctx.end_pass();
        output.textures_delta.clear();
        commands
    }

    fn key_event(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    /// The real winit path: egui-winit rewrites Ctrl+C/V into command events.
    #[test]
    fn clipboard_command_events_trigger_copy_and_paste() {
        let commands = with_events(vec![egui::Event::Copy]);
        assert!(commands.contains(&Command::Copy));
        assert!(!commands.contains(&Command::Paste));

        let commands = with_events(vec![egui::Event::Paste("pixels".into())]);
        assert!(commands.contains(&Command::Paste));
        assert!(!commands.contains(&Command::Copy));
    }

    /// A clipboard image reaches the app through `take_pasted_image`, not as
    /// a text paste.
    #[test]
    fn paste_image_event_is_taken_and_not_a_text_paste() {
        let ctx = egui::Context::default();
        let raw = egui::RawInput {
            events: vec![egui::Event::PasteImage(std::sync::Arc::new(
                egui::ColorImage::filled([1, 1], egui::Color32::RED),
            ))],
            ..Default::default()
        };
        ctx.begin_pass(raw);
        let image = take_pasted_image(&ctx).expect("the event carries the image");
        assert_eq!(image.size, [1, 1]);
        assert!(take_pasted_image(&ctx).is_none(), "the event is consumed");
        assert!(
            take_commands(&ctx, commands::default_bindings()).is_empty(),
            "an image paste must not dispatch the text Paste command"
        );
        let mut output = ctx.end_pass();
        output.textures_delta.clear();
    }

    /// Fallback for backends that deliver the raw key instead of rewriting it.
    #[test]
    fn ctrl_c_and_ctrl_v_key_events_trigger_copy_and_paste() {
        let commands = with_events(vec![key_event(egui::Key::C, egui::Modifiers::COMMAND)]);
        assert!(commands.contains(&Command::Copy));

        let commands = with_events(vec![key_event(egui::Key::V, egui::Modifiers::COMMAND)]);
        assert!(commands.contains(&Command::Paste));
    }

    #[test]
    fn navigation_and_mode_shortcuts_still_work() {
        let commands = with_events(vec![key_event(egui::Key::Space, egui::Modifiers::NONE)]);
        assert!(commands.contains(&Command::NextImage));

        let commands = with_events(vec![key_event(egui::Key::ArrowLeft, egui::Modifiers::NONE)]);
        assert!(commands.contains(&Command::PrevImage));

        let commands = with_events(vec![key_event(egui::Key::Tab, egui::Modifiers::NONE)]);
        assert!(commands.contains(&Command::CycleMouseMode));
    }

    /// A command bound to two keys (Space and →) fires once, not twice.
    #[test]
    fn a_two_key_command_dispatches_once() {
        let commands = with_events(vec![
            key_event(egui::Key::Space, egui::Modifiers::NONE),
            key_event(egui::Key::ArrowRight, egui::Modifiers::NONE),
        ]);
        assert_eq!(
            commands
                .iter()
                .filter(|c| **c == Command::NextImage)
                .count(),
            1
        );
    }

    #[test]
    fn plain_key_press_without_shortcut_is_ignored() {
        let commands = with_events(vec![key_event(egui::Key::C, egui::Modifiers::NONE)]);
        assert!(commands.is_empty());
    }

    #[test]
    fn escape_dispatches_quit() {
        let commands = with_events(vec![key_event(egui::Key::Escape, egui::Modifiers::NONE)]);
        assert!(commands.contains(&Command::Quit));
    }

    #[test]
    fn f11_toggles_fullscreen() {
        let commands = with_events(vec![key_event(egui::Key::F11, egui::Modifiers::NONE)]);
        assert!(commands.contains(&Command::ToggleFullscreen));
    }
}
