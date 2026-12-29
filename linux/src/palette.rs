// The macstyle terminal colours (terminal/macstyle.palette, a Ptyxis palette file) for GNOME
// Terminal and Konsole, in light and dark.
use crate::dconf::{self, Ini};
use crate::sys::R;
use std::path::Path;

pub struct Side {
    pub fg: String,
    pub bg: String,
    pub cursor: String,
    pub colors: Vec<String>,
}

pub fn side(palette: &Ini, dark: bool) -> R<Side> {
    let sec = if dark { "Dark" } else { "Light" };
    let get = |k: &str| palette.get(sec, k).map(str::to_string).ok_or_else(|| format!("the palette has no {sec}/{k}"));
    let mut colors = Vec::new();
    for i in 0..16 {
        colors.push(get(&format!("Color{i}"))?);
    }
    Ok(Side { fg: get("Foreground")?, bg: get("Background")?, cursor: get("Cursor")?, colors })
}

pub fn load(path: &Path) -> R<Ini> {
    std::fs::read_to_string(path).map(|t| Ini::parse(&t)).map_err(|e| format!("{}: {e}", path.display()))
}

/// GNOME Terminal has one set of colours per profile: write the side that matches Dark Style.
pub fn gterm_apply(palette: &Path, profile_path: &str, dark: Option<bool>) -> R<()> {
    let dark = dark.unwrap_or_else(|| dconf::gget("org.gnome.desktop.interface", "color-scheme") == "'prefer-dark'");
    let s = side(&load(palette)?, dark)?;
    let p = profile_path.trim_end_matches('/');
    dconf::write(&format!("{p}/use-theme-colors"), "false")?;
    dconf::write(&format!("{p}/foreground-color"), &format!("'{}'", s.fg))?;
    dconf::write(&format!("{p}/background-color"), &format!("'{}'", s.bg))?;
    dconf::write(&format!("{p}/palette"), &format!("[{}]", s.colors.iter().map(|c| format!("'{c}'")).collect::<Vec<_>>().join(", ")))?;
    dconf::write(&format!("{p}/cursor-colors-set"), "true")?;
    dconf::write(&format!("{p}/cursor-background-color"), &format!("'{}'", s.cursor))?;
    dconf::write(&format!("{p}/cursor-foreground-color"), &format!("'{}'", s.bg))?;
    dconf::write(&format!("{p}/bold-is-bright"), "false")
}

const KONSOLE_OPACITY: &str = "0.88";

fn rgb(hex: &str) -> String {
    let h = hex.trim_start_matches('#');
    (0..3).map(|i| u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap_or(0).to_string()).collect::<Vec<_>>().join(",")
}

fn konsole_scheme(s: &Side, title: &str) -> String {
    let mut out = vec![format!("[General]\nDescription={title}\nOpacity={KONSOLE_OPACITY}\nBlur=true\nWallpaper=\n")];
    for (name, c) in [
        ("Foreground", &s.fg),
        ("ForegroundIntense", &s.fg),
        ("ForegroundFaint", &s.fg),
        ("Background", &s.bg),
        ("BackgroundIntense", &s.bg),
        ("BackgroundFaint", &s.bg),
    ] {
        out.push(format!("[{name}]\nColor={}\n", rgb(c)));
    }
    for n in 0..8 {
        out.push(format!("[Color{n}]\nColor={}\n", rgb(&s.colors[n])));
        out.push(format!("[Color{n}Intense]\nColor={}\n", rgb(&s.colors[n + 8])));
        out.push(format!("[Color{n}Faint]\nColor={}\n", rgb(&s.colors[n])));
    }
    out.join("\n")
}

fn konsole_profile(mode: &str, zsh: bool) -> String {
    let mut lines = vec![
        "[Appearance]".to_string(),
        format!("ColorScheme=macstyle-{mode}"),
        "Font=JetBrainsMono Nerd Font,11,-1,5,400,0,0,0,0,0,0,0,0,0,0,1".into(),
        String::new(),
        "[General]".into(),
        format!("Name=macstyle {mode}"),
        "Parent=FALLBACK/".into(),
    ];
    if zsh {
        lines.push("Command=zsh".into());
    }
    lines.extend(["", "[Scrolling]", "ScrollBarPosition=2", ""].map(String::from));
    lines.join("\n")
}

/// Konsole colour schemes and profiles, light and dark, written into DEST.
pub fn konsole_files(palette: &Path, dest: &Path, zsh: bool) -> R<()> {
    let p = load(palette)?;
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    for (mode, dark) in [("light", false), ("dark", true)] {
        let s = side(&p, dark)?;
        std::fs::write(dest.join(format!("macstyle-{mode}.colorscheme")), konsole_scheme(&s, &format!("macstyle {mode}"))).map_err(|e| e.to_string())?;
        std::fs::write(dest.join(format!("macstyle-{mode}.profile")), konsole_profile(mode, zsh)).map_err(|e| e.to_string())?;
    }
    Ok(())
}
