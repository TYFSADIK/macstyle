// macstyle top: Activity Monitor in the terminal. What the computer is doing (CPU, memory, swap,
// disk and network, with a minute of CPU history), every app and process with its CPU and memory,
// and Quit or Force Quit for one that hangs.
//
//   arrows, Page Up/Down, Home/End   choose a process
//   c m p n                          sort by CPU, memory, PID or name
//   /                                search by name (Esc clears)
//   a                                all users or only yours
//   q or Delete                      quit the chosen process (asks first)
//   f                                force quit it (asks first)
//   space                            pause          Esc or x   leave
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers};
use crossterm::{cursor, execute, queue, style, terminal};
use std::collections::HashMap;
use std::io::Write;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq)]
enum Sort {
    Cpu,
    Mem,
    Pid,
    Name,
}

#[derive(Clone)]
struct Proc {
    pid: i32,
    name: String,
    user: u32,
    state: char,
    threads: u64,
    rss: u64,
    ticks: u64,
    cpu: f64,
    cmd: String,
}

#[derive(Default, Clone, Copy)]
struct CpuTimes {
    idle: u64,
    total: u64,
}

struct Sys {
    cpus: Vec<CpuTimes>,
    mem_total: u64,
    mem_avail: u64,
    swap_total: u64,
    swap_free: u64,
    net: (u64, u64),
    disk: (u64, u64),
    load: String,
    uptime: f64,
}

fn read(p: &str) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

fn cpu_times() -> Vec<CpuTimes> {
    read("/proc/stat")
        .lines()
        .filter(|l| l.starts_with("cpu"))
        .map(|l| {
            let v: Vec<u64> = l.split_whitespace().skip(1).filter_map(|x| x.parse().ok()).collect();
            let idle = v.get(3).copied().unwrap_or(0) + v.get(4).copied().unwrap_or(0);
            let total = v.iter().take(8).sum();
            CpuTimes { idle, total }
        })
        .collect()
}

fn meminfo() -> HashMap<String, u64> {
    read("/proc/meminfo")
        .lines()
        .filter_map(|l| {
            let (k, v) = l.split_once(':')?;
            Some((k.to_string(), v.split_whitespace().next()?.parse::<u64>().ok()? * 1024))
        })
        .collect()
}

fn net_bytes() -> (u64, u64) {
    let mut rx = 0;
    let mut tx = 0;
    for l in read("/proc/net/dev").lines().skip(2) {
        let Some((iface, rest)) = l.split_once(':') else { continue };
        if iface.trim() == "lo" {
            continue;
        }
        let v: Vec<u64> = rest.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        rx += v.first().copied().unwrap_or(0);
        tx += v.get(8).copied().unwrap_or(0);
    }
    (rx, tx)
}

fn disk_bytes() -> (u64, u64) {
    let disks: Vec<String> = std::fs::read_dir("/sys/block")
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| !n.starts_with("loop") && !n.starts_with("ram") && !n.starts_with("zram") && !n.starts_with("dm-"))
                .collect()
        })
        .unwrap_or_default();
    let (mut r, mut w) = (0, 0);
    for l in read("/proc/diskstats").lines() {
        let v: Vec<&str> = l.split_whitespace().collect();
        if v.len() > 9 && disks.iter().any(|d| d == v[2]) {
            r += v[5].parse::<u64>().unwrap_or(0) * 512;
            w += v[9].parse::<u64>().unwrap_or(0) * 512;
        }
    }
    (r, w)
}

fn sample_sys() -> Sys {
    let m = meminfo();
    let g = |k: &str| m.get(k).copied().unwrap_or(0);
    Sys {
        cpus: cpu_times(),
        mem_total: g("MemTotal"),
        mem_avail: g("MemAvailable"),
        swap_total: g("SwapTotal"),
        swap_free: g("SwapFree"),
        net: net_bytes(),
        disk: disk_bytes(),
        load: read("/proc/loadavg").split_whitespace().take(3).collect::<Vec<_>>().join(" "),
        uptime: read("/proc/uptime").split_whitespace().next().and_then(|x| x.parse().ok()).unwrap_or(0.0),
    }
}

fn page_size() -> u64 {
    unsafe { libc::sysconf(libc::_SC_PAGESIZE) as u64 }
}

fn procs() -> Vec<Proc> {
    use std::os::unix::fs::MetadataExt;
    let ps = page_size();
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir("/proc") else { return out };
    for e in rd.flatten() {
        let Ok(pid) = e.file_name().to_string_lossy().parse::<i32>() else { continue };
        let base = e.path();
        let Ok(stat) = std::fs::read_to_string(base.join("stat")) else { continue };
        let (Some(open), Some(close)) = (stat.find('('), stat.rfind(')')) else { continue };
        let name = stat[open + 1..close].to_string();
        let rest: Vec<&str> = stat[close + 2..].split_whitespace().collect();
        if rest.len() < 22 {
            continue;
        }
        let state = rest[0].chars().next().unwrap_or('?');
        let ticks = rest[11].parse::<u64>().unwrap_or(0) + rest[12].parse::<u64>().unwrap_or(0);
        let threads = rest[17].parse().unwrap_or(1);
        let rss = rest[21].parse::<u64>().unwrap_or(0) * ps;
        let user = std::fs::metadata(&base).map(|m| m.uid()).unwrap_or(0);
        let cmd = std::fs::read(base.join("cmdline"))
            .map(|b| String::from_utf8_lossy(&b).chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string())
            .unwrap_or_default();
        out.push(Proc { pid, name, user, state, threads, rss, ticks, cpu: 0.0, cmd });
    }
    out
}

fn users() -> HashMap<u32, String> {
    read("/etc/passwd")
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(':').collect();
            Some((f.get(2)?.parse().ok()?, f.first()?.to_string()))
        })
        .collect()
}

pub fn human(b: f64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut v = b;
    let mut i = 0;
    while v >= 1000.0 && i < units.len() - 1 {
        v /= 1000.0;
        i += 1;
    }
    if i == 0 {
        format!("{v:.0} {}", units[i])
    } else if v < 10.0 {
        format!("{v:.1} {}", units[i])
    } else {
        format!("{v:.0} {}", units[i])
    }
}

fn bar(frac: f64, width: usize) -> String {
    let frac = frac.clamp(0.0, 1.0);
    let cells = frac * width as f64;
    let full = cells.floor() as usize;
    let parts = ["", "▏", "▎", "▍", "▌", "▋", "▊", "▉"];
    let rem = ((cells - full as f64) * 8.0).floor() as usize;
    let mut s = "█".repeat(full);
    if full < width {
        s.push_str(parts[rem.min(7)]);
        s.push_str(&" ".repeat(width - full - if rem > 0 { 1 } else { 0 }));
    }
    s
}

fn spark(hist: &[f64], width: usize) -> String {
    let ticks = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let start = hist.len().saturating_sub(width);
    let mut s: String = hist[start..].iter().map(|v| ticks[((v.clamp(0.0, 1.0)) * 7.0).round() as usize]).collect();
    while s.chars().count() < width {
        s.insert(0, ' ');
    }
    s
}

fn color_for(frac: f64) -> style::Color {
    if frac > 0.85 {
        style::Color::Red
    } else if frac > 0.6 {
        style::Color::Yellow
    } else {
        style::Color::Green
    }
}

struct App {
    sort: Sort,
    filter: String,
    typing: bool,
    all: bool,
    paused: bool,
    sel: usize,
    top: usize,
    confirm: Option<(i32, String, bool)>,
    message: String,
    hist: Vec<f64>,
    me: u32,
    users: HashMap<u32, String>,
}

struct Snapshot {
    sys: Sys,
    procs: Vec<Proc>,
    at: Instant,
}

fn compute(prev: &Snapshot, now_sys: Sys, mut now_procs: Vec<Proc>) -> (Vec<f64>, Vec<Proc>, f64, f64, f64, f64, f64) {
    let dt = prev.at.elapsed().as_secs_f64().max(0.05);
    let per: Vec<f64> = now_sys
        .cpus
        .iter()
        .zip(prev.sys.cpus.iter())
        .map(|(a, b)| {
            let t = a.total.saturating_sub(b.total) as f64;
            let i = a.idle.saturating_sub(b.idle) as f64;
            if t > 0.0 { 1.0 - i / t } else { 0.0 }
        })
        .collect();
    let total_d = now_sys.cpus.first().map(|c| c.total).unwrap_or(0).saturating_sub(prev.sys.cpus.first().map(|c| c.total).unwrap_or(0)) as f64;
    let ncpu = (now_sys.cpus.len().saturating_sub(1)).max(1) as f64;
    let before: HashMap<i32, u64> = prev.procs.iter().map(|p| (p.pid, p.ticks)).collect();
    for p in now_procs.iter_mut() {
        if let Some(t) = before.get(&p.pid) {
            // share of one CPU, as Activity Monitor shows it (100% = one full core)
            p.cpu = if total_d > 0.0 { p.ticks.saturating_sub(*t) as f64 / total_d * ncpu * 100.0 } else { 0.0 };
        }
    }
    let rx = now_sys.net.0.saturating_sub(prev.sys.net.0) as f64 / dt;
    let tx = now_sys.net.1.saturating_sub(prev.sys.net.1) as f64 / dt;
    let dr = now_sys.disk.0.saturating_sub(prev.sys.disk.0) as f64 / dt;
    let dw = now_sys.disk.1.saturating_sub(prev.sys.disk.1) as f64 / dt;
    let all = per.first().copied().unwrap_or(0.0);
    (per, now_procs, rx, tx, dr, dw, all)
}

fn visible<'a>(app: &App, procs: &'a [Proc]) -> Vec<&'a Proc> {
    let f = app.filter.to_lowercase();
    let mut v: Vec<&Proc> = procs
        .iter()
        .filter(|p| app.all || p.user == app.me)
        .filter(|p| f.is_empty() || p.name.to_lowercase().contains(&f) || p.cmd.to_lowercase().contains(&f))
        .collect();
    match app.sort {
        Sort::Cpu => v.sort_by(|a, b| b.cpu.partial_cmp(&a.cpu).unwrap_or(std::cmp::Ordering::Equal).then(b.rss.cmp(&a.rss))),
        Sort::Mem => v.sort_by_key(|p| std::cmp::Reverse(p.rss)),
        Sort::Pid => v.sort_by_key(|p| p.pid),
        Sort::Name => v.sort_by_key(|a| a.name.to_lowercase()),
    }
    v
}

fn fit(s: &str, w: usize) -> String {
    let mut out: String = s.chars().take(w).collect();
    let n = out.chars().count();
    if n < w {
        out.push_str(&" ".repeat(w - n));
    }
    out
}

struct Frame {
    per: Vec<f64>,
    rx: f64,
    tx: f64,
    dr: f64,
    dw: f64,
}

fn draw(out: &mut impl Write, app: &mut App, snap: &Snapshot, fr: &Frame) -> std::io::Result<()> {
    let (w, h) = terminal::size().unwrap_or((100, 30));
    let (w, h) = (w as usize, h as usize);
    queue!(out, cursor::MoveTo(0, 0), terminal::Clear(terminal::ClearType::All))?;
    let host = read("/proc/sys/kernel/hostname");
    let up = snap.sys.uptime as u64;
    let title = format!(" Activity Monitor   {}   up {}d {}h {}m   load {}", host.trim(), up / 86400, up % 86400 / 3600, up % 3600 / 60, snap.sys.load);
    queue!(
        out,
        style::SetAttribute(style::Attribute::Reverse),
        style::Print(fit(&title, w)),
        style::SetAttribute(style::Attribute::Reset),
        style::Print("\r\n")
    )?;
    let bw = w.saturating_sub(40).clamp(10, 60);
    let all = fr.per.first().copied().unwrap_or(0.0);
    fn line<W: Write>(out: &mut W, bw: usize, label: &str, frac: f64, text: String) -> std::io::Result<()> {
        queue!(
            out,
            style::Print(format!(" {label:<7}")),
            style::SetForegroundColor(color_for(frac)),
            style::Print(bar(frac, bw)),
            style::ResetColor,
            style::Print(format!(" {text}\r\n"))
        )
    }
    line(out, bw, "CPU", all, format!("{:>5.1}%   {} cores", all * 100.0, fr.per.len().saturating_sub(1)))?;
    let used = snap.sys.mem_total.saturating_sub(snap.sys.mem_avail) as f64;
    let mt = snap.sys.mem_total.max(1) as f64;
    line(out, bw, "Memory", used / mt, format!("{} of {}", human(used), human(mt)))?;
    if snap.sys.swap_total > 0 {
        let su = snap.sys.swap_total.saturating_sub(snap.sys.swap_free) as f64;
        line(out, bw, "Swap", su / snap.sys.swap_total as f64, format!("{} of {}", human(su), human(snap.sys.swap_total as f64)))?;
    }
    queue!(out, style::Print(format!(" History {}  (CPU, last {} s)\r\n", spark(&app.hist, bw), app.hist.len().min(bw) * 3 / 2)))?;
    // cores in rows of eight small bars
    let cores = &fr.per[1.min(fr.per.len())..];
    let per_row = ((w.saturating_sub(2)) / 12).max(1);
    for chunk in cores.chunks(per_row).take(2) {
        let mut s = String::from(" ");
        for (i, c) in chunk.iter().enumerate() {
            let _ = i;
            s.push_str(&format!("{:>3.0}% {} ", c * 100.0, bar(*c, 5)));
        }
        queue!(out, style::SetForegroundColor(style::Color::DarkGrey), style::Print(fit(&s, w)), style::ResetColor, style::Print("\r\n"))?;
    }
    queue!(
        out,
        style::Print(format!(
            " Disk    read {:>9}/s   write {:>9}/s      Network   in {:>9}/s   out {:>9}/s\r\n",
            human(fr.dr),
            human(fr.dw),
            human(fr.rx),
            human(fr.tx)
        ))
    )?;
    let head_rows = 6 + cores.chunks(per_row).take(2).count() + if snap.sys.swap_total > 0 { 1 } else { 0 };
    let list = visible(app, &snap.procs);
    let mark = |s: Sort, t: &str| if app.sort == s { format!("{t}▼") } else { t.to_string() };
    let header = format!(
        " {:>7}  {:<24} {:<10} {:>7} {:>9} {:>4} {:>2}  {}",
        mark(Sort::Pid, "PID"),
        mark(Sort::Name, "Name"),
        "User",
        mark(Sort::Cpu, "% CPU"),
        mark(Sort::Mem, "Memory"),
        "Thr",
        "S",
        "Command"
    );
    queue!(
        out,
        style::SetAttribute(style::Attribute::Bold),
        style::Print(fit(&header, w)),
        style::SetAttribute(style::Attribute::Reset),
        style::Print("\r\n")
    )?;
    let rows = h.saturating_sub(head_rows + 2);
    if app.sel >= list.len() {
        app.sel = list.len().saturating_sub(1);
    }
    if app.sel < app.top {
        app.top = app.sel;
    }
    if rows > 0 && app.sel >= app.top + rows {
        app.top = app.sel + 1 - rows;
    }
    for (i, p) in list.iter().enumerate().skip(app.top).take(rows) {
        let user = app.users.get(&p.user).cloned().unwrap_or_else(|| p.user.to_string());
        let row = format!(
            " {:>7}  {:<24} {:<10} {:>7.1} {:>9} {:>4} {:>2}  {}",
            p.pid,
            fit(&p.name, 24),
            fit(&user, 10),
            p.cpu,
            human(p.rss as f64),
            p.threads,
            p.state,
            p.cmd
        );
        if i == app.sel {
            queue!(
                out,
                style::SetAttribute(style::Attribute::Reverse),
                style::Print(fit(&row, w)),
                style::SetAttribute(style::Attribute::Reset),
                style::Print("\r\n")
            )?;
        } else {
            let c = if p.cpu > 50.0 { style::Color::Yellow } else { style::Color::Reset };
            queue!(out, style::SetForegroundColor(c), style::Print(fit(&row, w)), style::ResetColor, style::Print("\r\n"))?;
        }
    }
    queue!(out, cursor::MoveTo(0, h.saturating_sub(1) as u16))?;
    let foot = if let Some((pid, name, force)) = &app.confirm {
        format!(" {} {name} ({pid})? y to confirm, any other key to cancel", if *force { "Force quit" } else { "Quit" })
    } else if app.typing {
        format!(" Search: {}_", app.filter)
    } else if !app.message.is_empty() {
        format!(" {}", app.message)
    } else {
        format!(
            " {} processes{}   c/m/p/n sort  / search  a {}  q quit app  f force quit  space {}  Esc leave",
            list.len(),
            if app.filter.is_empty() { String::new() } else { format!(" matching \"{}\"", app.filter) },
            if app.all { "only mine" } else { "all users" },
            if app.paused { "resume" } else { "pause" }
        )
    };
    queue!(out, style::SetAttribute(style::Attribute::Reverse), style::Print(fit(&foot, w)), style::SetAttribute(style::Attribute::Reset))?;
    out.flush()
}

fn restore_terminal() {
    let mut o = std::io::stdout();
    let _ = execute!(o, cursor::Show, terminal::LeaveAlternateScreen);
    let _ = terminal::disable_raw_mode();
}

fn signal(pid: i32, force: bool) -> String {
    let r = unsafe { libc::kill(pid, if force { libc::SIGKILL } else { libc::SIGTERM }) };
    if r == 0 {
        format!("{} sent to {pid}", if force { "Force quit" } else { "Quit" })
    } else {
        format!("could not quit {pid}: {}", std::io::Error::last_os_error())
    }
}

/// One snapshot as plain text (no terminal needed).
fn once() {
    let s1 = Snapshot { sys: sample_sys(), procs: procs(), at: Instant::now() };
    std::thread::sleep(Duration::from_millis(500));
    let (per, mut list, rx, tx, dr, dw, all) = compute(&s1, sample_sys(), procs());
    let m = meminfo();
    let total = *m.get("MemTotal").unwrap_or(&0) as f64;
    let used = total - *m.get("MemAvailable").unwrap_or(&0) as f64;
    println!(
        "CPU {:.1}% ({} cores)  Memory {} of {}  Disk r {}/s w {}/s  Net in {}/s out {}/s",
        all * 100.0,
        per.len().saturating_sub(1),
        human(used),
        human(total),
        human(dr),
        human(dw),
        human(rx),
        human(tx)
    );
    list.sort_by(|a, b| b.cpu.partial_cmp(&a.cpu).unwrap_or(std::cmp::Ordering::Equal));
    println!("{:>7}  {:<24} {:>7} {:>9}", "PID", "Name", "% CPU", "Memory");
    for p in list.iter().take(15) {
        println!("{:>7}  {:<24} {:>7.1} {:>9}", p.pid, fit(&p.name, 24), p.cpu, human(p.rss as f64));
    }
}

pub fn run(args: &[String]) -> crate::sys::R<()> {
    use std::io::IsTerminal;
    if args.iter().any(|a| a == "--once") || !std::io::stdout().is_terminal() {
        once();
        return Ok(());
    }
    let mut app = App {
        sort: Sort::Cpu,
        filter: String::new(),
        typing: false,
        all: true,
        paused: false,
        sel: 0,
        top: 0,
        confirm: None,
        message: String::new(),
        hist: Vec::new(),
        me: crate::sys::uid(),
        users: users(),
    };
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        restore_terminal();
        prev_hook(i);
    }));
    terminal::enable_raw_mode().map_err(|e| e.to_string())?;
    let mut out = std::io::stdout();
    execute!(out, terminal::EnterAlternateScreen, cursor::Hide).map_err(|e| e.to_string())?;
    let mut snap = Snapshot { sys: sample_sys(), procs: procs(), at: Instant::now() };
    std::thread::sleep(Duration::from_millis(250));
    let mut fr = Frame { per: vec![], rx: 0.0, tx: 0.0, dr: 0.0, dw: 0.0 };
    let mut next = Instant::now();
    let result = (|| -> std::io::Result<()> {
        loop {
            if Instant::now() >= next && !app.paused {
                let (per, list, rx, tx, dr, dw, all) = compute(&snap, sample_sys(), procs());
                app.hist.push(all);
                if app.hist.len() > 400 {
                    app.hist.remove(0);
                }
                fr = Frame { per, rx, tx, dr, dw };
                snap = Snapshot { sys: sample_sys(), procs: list, at: Instant::now() };
                next = Instant::now() + Duration::from_millis(1500);
            }
            draw(&mut out, &mut app, &snap, &fr)?;
            if !event::poll(Duration::from_millis(250))? {
                continue;
            }
            let Event::Key(KeyEvent { code, modifiers, kind, .. }) = event::read()? else { continue };
            if kind != event::KeyEventKind::Press {
                continue;
            }
            app.message.clear();
            if let Some((pid, _, force)) = app.confirm.take() {
                if code == KeyCode::Char('y') || code == KeyCode::Char('Y') {
                    app.message = signal(pid, force);
                    next = Instant::now();
                }
                continue;
            }
            if app.typing {
                match code {
                    KeyCode::Esc => {
                        app.filter.clear();
                        app.typing = false;
                    }
                    KeyCode::Enter => app.typing = false,
                    KeyCode::Backspace => {
                        app.filter.pop();
                    }
                    KeyCode::Char(c) => app.filter.push(c),
                    _ => {}
                }
                app.sel = 0;
                continue;
            }
            let list_len = visible(&app, &snap.procs).len();
            match code {
                KeyCode::Esc | KeyCode::Char('x') => return Ok(()),
                KeyCode::Char('c') if modifiers.contains(KeyModifiers::CONTROL) => return Ok(()),
                KeyCode::Char('c') => app.sort = Sort::Cpu,
                KeyCode::Char('m') => app.sort = Sort::Mem,
                KeyCode::Char('p') => app.sort = Sort::Pid,
                KeyCode::Char('n') => app.sort = Sort::Name,
                KeyCode::Char('a') => {
                    app.all = !app.all;
                    app.sel = 0;
                }
                KeyCode::Char('/') => app.typing = true,
                KeyCode::Char(' ') => app.paused = !app.paused,
                KeyCode::Up => app.sel = app.sel.saturating_sub(1),
                KeyCode::Down => app.sel = (app.sel + 1).min(list_len.saturating_sub(1)),
                KeyCode::PageUp => app.sel = app.sel.saturating_sub(15),
                KeyCode::PageDown => app.sel = (app.sel + 15).min(list_len.saturating_sub(1)),
                KeyCode::Home => app.sel = 0,
                KeyCode::End => app.sel = list_len.saturating_sub(1),
                KeyCode::Char('q') | KeyCode::Delete | KeyCode::Char('f') | KeyCode::Char('k') | KeyCode::Char('K') => {
                    let force = matches!(code, KeyCode::Char('f') | KeyCode::Char('K'));
                    if let Some(p) = visible(&app, &snap.procs).get(app.sel) {
                        app.confirm = Some((p.pid, p.name.clone(), force));
                    }
                }
                _ => {}
            }
        }
    })();
    restore_terminal();
    result.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn sizes_and_bars() {
        assert_eq!(super::human(999.0), "999 B");
        assert_eq!(super::human(1500.0), "1.5 KB");
        assert_eq!(super::human(2_500_000_000.0), "2.5 GB");
        assert_eq!(super::bar(0.5, 10).chars().count(), 10);
        assert_eq!(super::bar(1.0, 4), "████");
    }
}
