// The macstyle terminal's lines in ~/.zshrc, as marked blocks that can be taken out again.
use crate::files;
use crate::sys::R;
use crate::ui;
use std::path::Path;

pub const MARK: &str = "# >>> macstyle terminal";

const LOGO: &str = r#"# >>> macstyle terminal: distribution logo and system info in each new terminal window >>>
if [[ -o interactive && -t 1 && $TERM_PROGRAM != vscode ]] &&
   (( SHLVL == 1 && $+commands[fastfetch] )); then
  fastfetch
fi
# <<< macstyle terminal <<<
"#;
const INSTANT: &str = r#"# >>> macstyle terminal: Powerlevel10k instant prompt (the first prompt shows at once) >>>
if [[ -r "${XDG_CACHE_HOME:-$HOME/.cache}/p10k-instant-prompt-${(%):-%n}.zsh" ]]; then
  source "${XDG_CACHE_HOME:-$HOME/.cache}/p10k-instant-prompt-${(%):-%n}.zsh"
fi
# <<< macstyle terminal <<<
"#;
const PROMPT: &str = r#"# >>> macstyle terminal: round pills prompt and zsh extras >>>
if [[ -r "${XDG_CONFIG_HOME:-$HOME/.config}/macstyle/zsh/macstyle.zsh" ]]; then
  source "${XDG_CONFIG_HOME:-$HOME/.config}/macstyle/zsh/macstyle.zsh"
fi
# <<< macstyle terminal <<<
"#;
const BLOCK: &str = r"# >>> macstyle terminal.*?# <<< macstyle terminal <<<\n";

/// An existing file gets the logo block at the top and the prompt block at the end; a new file gets
/// those and Powerlevel10k's instant prompt; a file with the blocks is kept.
pub fn add(path: &Path) -> R<()> {
    if path.exists() {
        let mut text = files::read(path);
        if text.contains(MARK) {
            ui::info("~/.zshrc: macstyle lines are there already");
            return Ok(());
        }
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        files::write_atomic(path, &format!("{LOGO}\n{text}\n{PROMPT}"), None)?;
        ui::info("~/.zshrc: macstyle lines added (your own lines stay)");
    } else {
        files::write_atomic(path, &format!("{LOGO}\n{INSTANT}\n{PROMPT}"), Some(0o644))?;
        ui::info("~/.zshrc: new");
    }
    Ok(())
}

pub fn strip(text: &str) -> String {
    let head = regex::Regex::new(&format!(r"(?s)\A{BLOCK}\n?")).unwrap();
    let rest = regex::Regex::new(&format!(r"(?s)\n?{BLOCK}")).unwrap();
    let mut new = text.to_string();
    loop {
        let stripped = head.replacen(&new, 1, "").into_owned();
        if stripped == new {
            break;
        }
        new = stripped;
    }
    rest.replace_all(&new, "").into_owned()
}

/// Take the blocks out, leaving every other line; with `created` (the install made the file), a
/// file left empty is deleted.
pub fn remove(path: &Path, created: bool) -> R<()> {
    if !path.exists() {
        return Ok(());
    }
    let text = files::read(path);
    let new = strip(&text);
    if new == text {
        return Ok(());
    }
    if created && new.trim().is_empty() { std::fs::remove_file(path).map_err(|e| e.to_string()) } else { files::write_atomic(path, &new, None) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strips_blocks_and_keeps_lines() {
        let user = "export A=1\n";
        let added = format!("{LOGO}\n{user}\n{PROMPT}");
        assert_eq!(strip(&added), user);
        let fresh = format!("{LOGO}\n{INSTANT}\n{PROMPT}");
        assert!(strip(&fresh).trim().is_empty());
    }
}
