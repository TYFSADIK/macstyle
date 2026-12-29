// Where macstyle keeps things: the XDG folders of the account, and macstyle's own record of what it
// changed (the same places the shell version used, so either can undo the other's install).
use std::path::PathBuf;
use std::sync::OnceLock;

pub const NAME: &str = "macstyle";

pub struct Paths {
    pub home: PathBuf,
    pub data_home: PathBuf,
    pub config_home: PathBuf,
    pub state_home: PathBuf,
    pub state: PathBuf,
    pub original: PathBuf,
    pub installed: PathBuf,
    pub ext_dir: PathBuf,
    pub themes_dir: PathBuf,
    pub icons_dir: PathBuf,
    pub bin_dir: PathBuf,
    pub libexec_dir: PathBuf,
    pub unit_dir: PathBuf,
    pub apps_dir: PathBuf,
    pub wall_dir: PathBuf,
    pub firefox_policies: PathBuf,
}

fn xdg(var: &str, home: &std::path::Path, fallback: &str) -> PathBuf {
    match std::env::var_os(var) {
        Some(v) if !v.is_empty() && PathBuf::from(&v).is_absolute() => PathBuf::from(v),
        _ => home.join(fallback),
    }
}

pub fn get() -> &'static Paths {
    static P: OnceLock<Paths> = OnceLock::new();
    P.get_or_init(|| {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| crate::sys::home_from_passwd().into()));
        let data_home = xdg("XDG_DATA_HOME", &home, ".local/share");
        let config_home = xdg("XDG_CONFIG_HOME", &home, ".config");
        let state_home = xdg("XDG_STATE_HOME", &home, ".local/state");
        let state = state_home.join(NAME);
        Paths {
            original: state.join("original"),
            installed: state.join("installed.list"),
            ext_dir: data_home.join("gnome-shell/extensions"),
            themes_dir: home.join(".themes"),
            icons_dir: data_home.join("icons"),
            bin_dir: home.join(".local/bin"),
            libexec_dir: home.join(".local/libexec"),
            unit_dir: config_home.join("systemd/user"),
            apps_dir: data_home.join("applications"),
            wall_dir: data_home.join("backgrounds").join(NAME),
            firefox_policies: std::env::var_os("MACSTYLE_FIREFOX_POLICIES")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("/etc/firefox/policies/policies.json")),
            state,
            home,
            data_home,
            config_home,
            state_home,
        }
    })
}

/// The installed program, which the background services start.
pub fn program() -> PathBuf {
    get().bin_dir.join(NAME)
}
