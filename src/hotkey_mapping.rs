//! Canonical SMAPI SButton and KeybindList handling shared with the heatmap.
//! https://github.com/Pathoschild/SMAPI/blob/develop/src/SMAPI/Utilities/KeybindList.cs
use egui::{Key, Modifiers};

const DIGITS: [&str; 10] = ["D0", "D1", "D2", "D3", "D4", "D5", "D6", "D7", "D8", "D9"];

pub(crate) fn cap_button(cap: &str) -> Option<&'static str> {
    match cap {
        "ESC" => Some("Escape"),
        "CTRL" => Some("LeftControl"),
        "WIN" | "CMD" | "SUPER" => Some("LeftWindows"),
        "ALT" | "OPTION" => Some("LeftAlt"),
        "SHIFT" => Some("LeftShift"),
        "`" => Some("OemTilde"),
        _ => Key::ALL
            .iter()
            .find(|k| k.name().eq_ignore_ascii_case(cap))
            .and_then(|k| button(*k)),
    }
}

/// Removing one key from a chord could turn it into an unrelated shortcut.
/// Drop the matched alternative intact and preserve the other alternatives.
pub(crate) fn unlink(value: &str, cap: &str) -> Option<String> {
    if !config_binding("Hotkey", value) || value.trim().is_empty() {
        return None;
    }
    let target = cap_button(cap)?;
    let mut changed = false;
    let keep = value
        .split(',')
        .map(str::trim)
        .filter(|alt| {
            let hit = alt.split('+').map(str::trim).any(|key| {
                key == target
                    || matches!(
                        (key, cap),
                        ("RightControl", "CTRL")
                            | ("RightAlt", "ALT" | "OPTION")
                            | ("RightWindows", "WIN" | "CMD" | "SUPER")
                            | ("RightShift", "SHIFT")
                    )
            });
            changed |= hit;
            !hit
        })
        .collect::<Vec<_>>();
    changed.then(|| {
        if keep.is_empty() {
            "None".to_owned()
        } else {
            keep.join(", ")
        }
    })
}

fn button(key: Key) -> Option<&'static str> {
    use Key::*;
    Some(match key {
        Backspace => "Back",
        Backtick => "OemTilde",
        Minus => "OemMinus",
        Equals => "OemPlus",
        OpenBracket => "OemOpenBrackets",
        CloseBracket => "OemCloseBrackets",
        Backslash => "OemPipe",
        Semicolon => "OemSemicolon",
        Quote => "OemQuotes",
        Comma => "OemComma",
        Period => "OemPeriod",
        Slash => "OemQuestion",
        ArrowLeft | ArrowRight | ArrowUp | ArrowDown | Enter | Space | Insert | Delete | Home
        | End | PageUp | PageDown | Tab => key.name(),
        _ if key.name().len() == 1 && key.name().as_bytes()[0].is_ascii_digit() => {
            DIGITS[(key.name().as_bytes()[0] - b'0') as usize]
        }
        _ if key.name().len() == 1 && key.name().as_bytes()[0].is_ascii_uppercase() => key.name(),
        _ if key
            .name()
            .strip_prefix('F')
            .and_then(|s| s.parse::<u8>().ok())
            .is_some_and(|n| (1..=24).contains(&n)) =>
        {
            key.name()
        }
        _ => return None,
    })
}

fn known_button(s: &str) -> bool {
    matches!(
        s,
        "None"
            | "Escape"
            | "LeftShift"
            | "RightShift"
            | "LeftControl"
            | "RightControl"
            | "LeftWindows"
            | "RightWindows"
            | "LeftAlt"
            | "RightAlt"
            | "MouseLeft"
            | "MouseRight"
            | "MouseMiddle"
            | "Back"
    ) || ["NumPad", "D"].iter().any(|prefix| {
        s.strip_prefix(prefix)
            .is_some_and(|tail| tail.len() == 1 && tail.as_bytes()[0].is_ascii_digit())
    }) || {
        static BUTTONS: std::sync::OnceLock<std::collections::HashSet<&'static str>> =
            std::sync::OnceLock::new();
        BUTTONS
            .get_or_init(|| Key::ALL.iter().filter_map(|&k| button(k)).collect())
            .contains(s)
    }
}

// No type information in config.json: require BOTH an appropriate field
// and a recognizable SMAPI value. Never reinterpret a token like ApiKey.
pub(crate) fn config_binding(path: &str, value: &str) -> bool {
    let field = match path.rsplit_once('[') {
        Some((prefix, index))
            if index
                .strip_suffix(']')
                .is_some_and(|n| n.parse::<usize>().is_ok()) =>
        {
            prefix
        }
        _ => path,
    };
    let (group, name) = field.rsplit_once('.').unwrap_or(("", field));
    let lower = name.to_ascii_lowercase();
    let explicit = [
        "hotkey",
        "shortcut",
        "keybind",
        "keybinding",
        "keybindlist",
        "hotkeys",
        "热键",
        "快捷键",
    ]
    .iter()
    .any(|end| lower.ends_with(end))
        || matches!(
            group
                .rsplit('.')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase()
                .as_str(),
            "keybindings" | "keybinds" | "hotkeys" | "shortcuts"
        );
    let generic =
        (name.ends_with("Key") || name.ends_with("Button") || name == "key" || name == "button")
            && !matches!(
                lower.as_str(),
                "apikey" | "secretkey" | "privatekey" | "publickey" | "accesskey" | "licensekey"
            );
    (generic || explicit)
        && value.len() <= 256
        && (if value.trim().is_empty() {
            explicit
        } else {
            value.split([',', '+']).all(|s| known_button(s.trim()))
        })
}

pub(crate) fn record(old: &str, key: Key, mods: Modifiers, list: Option<bool>) -> Option<String> {
    // command is a platform alias, not a real Control key. Never convert
    // macOS Command to Ctrl. Leave system shortcuts to the OS.
    // egui-winit 0.31 maps command to Ctrl outside macOS; it doesn't
    // expose Win/Super there. SDL2 LGUI (227 | 1<<30) is LeftWindows
    // in MonoGame KeyboardUtil.SDL.cs, including Command on macOS.
    if (mods.mac_cmd
        && matches!(
            key,
            Key::Q
                | Key::W
                | Key::H
                | Key::M
                | Key::Tab
                | Key::Space
                | Key::Backtick
                | Key::Comma
                | Key::K
        ))
        || (mods.command && !mods.ctrl && !mods.mac_cmd)
        || (mods.alt && matches!(key, Key::F4 | Key::Tab))
        || (mods.ctrl
            && (matches!(key, Key::Escape | Key::Tab) || (mods.alt && key == Key::Delete)))
    {
        return None;
    }
    let multi = list.unwrap_or_else(|| old.contains(['+', ',']));
    if !multi && (mods.ctrl || mods.shift || mods.alt || mods.mac_cmd) {
        return None;
    }
    let mut value = String::new();
    if mods.mac_cmd {
        value.push_str("LeftWindows + ");
    }
    if mods.ctrl {
        value.push_str("LeftControl + ");
    }
    if mods.alt {
        value.push_str("LeftAlt + ");
    }
    if mods.shift {
        value.push_str("LeftShift + ");
    }
    value.push_str(button(key)?);
    if let Some((_, rest)) = old.split_once(',') {
        if !multi {
            return None;
        }
        value.push(',');
        value.push_str(rest);
    }
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn heatmap_and_recorder_agree() {
        for cap in ["1", "F7", "A", "LEFT", "SPACE", "ENTER", "TAB", "`"] {
            let k = Key::ALL
                .iter()
                .find(|k| button(**k) == cap_button(cap))
                .unwrap();
            assert!(cap_button(cap).is_some());
            assert_eq!(
                record("None", *k, Modifiers::NONE, None).as_deref(),
                cap_button(cap)
            );
        }
        assert_eq!(
            unlink("RightControl + F7, D2", "CTRL").as_deref(),
            Some("D2")
        );
        assert_eq!(unlink("F7", "F7").as_deref(), Some("None"));
        assert_eq!(unlink("F7", "1"), None);
        assert_eq!(unlink("F7 + NotAKey", "F7"), None);
    }
    #[test]
    fn typed_controls_only() {
        for (key, value) in [
            ("CurrentLocationHotkey", "F7"),
            ("Hotkeys[2]", "D1"),
            ("Keybindings.Position", "RightAlt + Left, NumPad2"),
            ("PositionButton", "OemTilde"),
            ("PositionKey", "A"),
        ] {
            assert!(config_binding(key, value), "{key}");
        }
        for (key, value) in [
            ("ApiKey", "A"),
            ("Color", "F7"),
            ("Monkey", "K"),
            ("Hotkey", "not a key"),
            ("X]", "F7"),
            ("SecretKey", "F9"),
            ("OtherKey", "1"),
        ] {
            assert!(!config_binding(key, value), "{key}");
        }
    }

    #[test]
    fn distinguish_real_control_command_and_option() {
        let mac_cmd = Modifiers {
            command: true,
            mac_cmd: true,
            ..Default::default()
        };
        for (mods, name) in [
            (mac_cmd, "LeftWindows"),
            (Modifiers::CTRL, "LeftControl"),
            (Modifiers::ALT, "LeftAlt"),
            (
                Modifiers {
                    command: true,
                    ctrl: true,
                    ..Default::default()
                },
                "LeftControl",
            ),
        ] {
            assert_eq!(
                record("F5", Key::F7, mods, Some(true)),
                Some(format!("{name} + F7"))
            );
        }
        assert_eq!(record("F5", Key::F7, Modifiers::COMMAND, Some(true)), None);
        assert_eq!(record("F5", Key::F7, mac_cmd, Some(false)), None);
        assert_eq!(cap_button("OPTION"), cap_button("ALT"));
        assert_eq!(cap_button("WIN"), Some("LeftWindows"));
        assert_eq!(
            unlink("RightWindows + F7, D2", "SUPER").as_deref(),
            Some("D2")
        );
    }

    #[test]
    fn smapi_buttons_and_chords() {
        for (key, want) in [
            (Key::F7, "F7"),
            (Key::Num2, "D2"),
            (Key::ArrowRight, "Right"),
            (Key::Backspace, "Back"),
            (Key::Backtick, "OemTilde"),
        ] {
            assert_eq!(
                record("F5", key, Modifiers::NONE, None).as_deref(),
                Some(want)
            );
        }
        let control = Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        };
        assert_eq!(
            record("F5, NumPad2", Key::F7, control, None).as_deref(),
            Some("LeftControl + F7, NumPad2")
        );
        assert_eq!(
            record("F5", Key::F7, Modifiers::ALT | Modifiers::SHIFT, Some(true)).as_deref(),
            Some("LeftAlt + LeftShift + F7")
        );
        assert_eq!(record("F5", Key::F7, control, None), None);
        assert_eq!(record("F5", Key::F7, control, Some(false)), None);
        assert_eq!(
            record(
                "F5",
                Key::Q,
                Modifiers {
                    mac_cmd: true,
                    command: true,
                    ..Default::default()
                },
                Some(true)
            ),
            None
        );
        assert_eq!(record("F5", Key::F4, Modifiers::ALT, Some(true)), None);
        assert_eq!(record("F5", Key::F25, Modifiers::NONE, Some(true)), None);
    }
}
