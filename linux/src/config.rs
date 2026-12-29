// macstyle's choices for this account (~/.local/state/macstyle/config.json): which extras are on,
// the wallpaper, the icon style. The install keeps them, `macstyle config` changes them, and an
// automatic update sets macstyle up again with the same ones.
use crate::paths;
use crate::sys::{Ctx, R};
use serde_json::{Map, Value, json};

#[derive(Clone, Debug)]
pub struct Config {
    /// "normal" or "frosted"
    pub icons: String,
    pub wallpaper: String,
    pub shortcuts: bool,
    pub touchpad: bool,
    pub auto_dark: bool,
    pub night_shift: bool,
    pub inter_font: bool,
    pub quiet_sounds: bool,
    pub dynamic_wallpaper: bool,
    pub auto_update: bool,
    pub center_windows: bool,
    pub clock_weekday: bool,
    pub hot_corner: bool,
    /// GNOME 47 and newer: blue, teal, green, yellow, orange, red, pink, purple, slate
    pub accent: Option<String>,
    pub dock_size: Option<u32>,
    pub dock_position: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            icons: "normal".into(),
            wallpaper: crate::shared::DEFAULT_WALLPAPER.into(),
            shortcuts: true,
            touchpad: true,
            auto_dark: true,
            night_shift: false,
            inter_font: true,
            quiet_sounds: true,
            dynamic_wallpaper: false,
            auto_update: true,
            center_windows: true,
            clock_weekday: true,
            hot_corner: true,
            accent: None,
            dock_size: None,
            dock_position: None,
        }
    }
}

/// The switches `macstyle config` knows, with what they do.
pub const SWITCHES: &[(&str, &str)] = &[
    ("shortcuts", "Mac keyboard shortcuts (Super works as Cmd)"),
    ("touchpad", "tap to click, natural scrolling, two-finger right click"),
    ("auto-dark", "Dark Style at sunset, light at sunrise"),
    ("night-shift", "warmer screen colours from sunset to sunrise"),
    ("inter-font", "Inter as the interface font (when SF Pro is not installed)"),
    ("quiet-sounds", "no click and event sounds"),
    ("dynamic-wallpaper", "the wallpaper changes slowly through the day (GNOME)"),
    ("auto-update", "look for a new macstyle every 5 days"),
    ("center-windows", "new windows open in the middle of the screen"),
    ("clock-weekday", "the weekday in the top bar's clock (GNOME)"),
    ("hot-corner", "the top-left corner opens the overview (GNOME)"),
];

fn path() -> std::path::PathBuf {
    paths::get().state.join("config.json")
}

impl Config {
    pub fn load() -> Config {
        let mut c = Config::default();
        let Ok(text) = std::fs::read_to_string(path()) else { return c };
        let Ok(Value::Object(o)) = serde_json::from_str::<Value>(&text) else { return c };
        for (k, _) in SWITCHES {
            if let Some(b) = o.get(*k).and_then(Value::as_bool) {
                c.set_switch(k, b);
            }
        }
        if let Some(s) = o.get("icons").and_then(Value::as_str) {
            c.icons = s.into();
        }
        if let Some(s) = o.get("wallpaper").and_then(Value::as_str) {
            c.wallpaper = s.into();
        }
        c.accent = o.get("accent").and_then(Value::as_str).map(String::from);
        c.dock_size = o.get("dock-size").and_then(Value::as_u64).map(|n| n as u32);
        c.dock_position = o.get("dock-position").and_then(Value::as_str).map(String::from);
        c
    }

    pub fn to_json(&self) -> Value {
        let mut o = Map::new();
        o.insert("icons".into(), json!(self.icons));
        o.insert("wallpaper".into(), json!(self.wallpaper));
        for (k, _) in SWITCHES {
            o.insert((*k).into(), json!(self.switch(k).unwrap_or(false)));
        }
        o.insert("accent".into(), self.accent.as_ref().map(|s| json!(s)).unwrap_or(Value::Null));
        o.insert("dock-size".into(), self.dock_size.map(|n| json!(n)).unwrap_or(Value::Null));
        o.insert("dock-position".into(), self.dock_position.as_ref().map(|s| json!(s)).unwrap_or(Value::Null));
        Value::Object(o)
    }

    pub fn save(&self) -> R<()> {
        let p = path();
        crate::files::mkdir_p(p.parent().unwrap())?;
        std::fs::write(&p, serde_json::to_string_pretty(&self.to_json()).unwrap() + "\n").ctx(p.display())
    }

    pub fn frosted(&self) -> bool {
        self.icons == "frosted"
    }

    pub fn switch(&self, name: &str) -> Option<bool> {
        Some(match name {
            "shortcuts" => self.shortcuts,
            "touchpad" => self.touchpad,
            "auto-dark" => self.auto_dark,
            "night-shift" => self.night_shift,
            "inter-font" => self.inter_font,
            "quiet-sounds" => self.quiet_sounds,
            "dynamic-wallpaper" => self.dynamic_wallpaper,
            "auto-update" => self.auto_update,
            "center-windows" => self.center_windows,
            "clock-weekday" => self.clock_weekday,
            "hot-corner" => self.hot_corner,
            _ => return None,
        })
    }

    pub fn set_switch(&mut self, name: &str, on: bool) -> bool {
        let slot = match name {
            "shortcuts" => &mut self.shortcuts,
            "touchpad" => &mut self.touchpad,
            "auto-dark" => &mut self.auto_dark,
            "night-shift" => &mut self.night_shift,
            "inter-font" => &mut self.inter_font,
            "quiet-sounds" => &mut self.quiet_sounds,
            "dynamic-wallpaper" => &mut self.dynamic_wallpaper,
            "auto-update" => &mut self.auto_update,
            "center-windows" => &mut self.center_windows,
            "clock-weekday" => &mut self.clock_weekday,
            "hot-corner" => &mut self.hot_corner,
            _ => return false,
        };
        *slot = on;
        true
    }
}
