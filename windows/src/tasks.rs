//! Scheduled tasks, through the Task Scheduler's own interface (no schtasks.exe).
use crate::sys::{self, Res};
use windows::core::{BSTR, Interface};
use windows::Win32::System::Com::*;
use windows::Win32::System::TaskScheduler::*;
use windows::Win32::System::Variant::VARIANT;

fn service() -> Res<ITaskService> {
    unsafe {
        let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER).map_err(|e| format!("Task Scheduler: {}", e.message()))?;
        let e = VARIANT::default();
        s.Connect(&e, &e, &e, &e).map_err(|e| format!("Task Scheduler: {}", e.message()))?;
        Ok(s)
    }
}

fn folder(s: &ITaskService, path: &str, create: bool) -> Res<ITaskFolder> {
    unsafe {
        if let Ok(f) = s.GetFolder(&BSTR::from(path)) { return Ok(f); }
        if !create { return Err(format!("no task folder {path}")); }
        let root = s.GetFolder(&BSTR::from("\\")).map_err(|e| e.message())?;
        root.CreateFolder(&BSTR::from(path.trim_start_matches('\\')), &VARIANT::default()).map_err(|e| format!("task folder {path}: {}", e.message()))
    }
}

pub enum Who { Me, Users, System }

/// Registers (or replaces) the task `folder\name` from its XML
pub fn register(folder_path: &str, name: &str, xml: &str, who: Who) -> Res {
    let s = service()?;
    let f = folder(&s, folder_path, true)?;
    let logon = match who { Who::Me => TASK_LOGON_INTERACTIVE_TOKEN, Who::Users => TASK_LOGON_GROUP, Who::System => TASK_LOGON_SERVICE_ACCOUNT };
    let e = VARIANT::default();
    unsafe {
        f.RegisterTask(&BSTR::from(name), &BSTR::from(xml), TASK_CREATE_OR_UPDATE.0, &e, &e, logon, &e)
            .map(|_| ()).map_err(|e| format!("task {name}: {}", e.message()))
    }
}

pub fn delete(folder_path: &str, name: &str) {
    if let Ok(s) = service() {
        if let Ok(f) = folder(&s, folder_path, false) { unsafe { let _ = f.DeleteTask(&BSTR::from(name), 0); } }
    }
}

pub fn delete_folder_if_empty(folder_path: &str) {
    if let Ok(s) = service() {
        unsafe {
            if let Ok(root) = s.GetFolder(&BSTR::from("\\")) { let _ = root.DeleteFolder(&BSTR::from(folder_path.trim_start_matches('\\')), 0); }
        }
    }
}

pub fn exists(folder_path: &str, name: &str) -> bool {
    service().ok().and_then(|s| folder(&s, folder_path, false).ok()).map(|f| unsafe { f.GetTask(&BSTR::from(name)).is_ok() }).unwrap_or(false)
}

/// Every task this account can see, as "path xml" (to tell whether an app starts itself)
pub fn all_text() -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(s) = service() { if let Ok(root) = folder(&s, "\\", false) { walk(&root, &mut out, 0) } }
    out
}

fn walk(f: &ITaskFolder, out: &mut Vec<String>, depth: u32) {
    unsafe {
        if let Ok(tasks) = f.GetTasks(TASK_ENUM_HIDDEN.0) {
            let n = tasks.Count().unwrap_or(0);
            for i in 1..=n {
                if let Ok(t) = tasks.get_Item(&VARIANT::from(i)) {
                    let p = t.Path().map(|b| String::from_utf16_lossy(&b)).unwrap_or_default();
                    let x = t.Xml().map(|b| String::from_utf16_lossy(&b)).unwrap_or_default();
                    out.push(format!("{p} {x}"));
                }
            }
        }
        if depth > 6 { return; }
        if let Ok(subs) = f.GetFolders(0) {
            let n = subs.Count().unwrap_or(0);
            for i in 1..=n {
                if let Ok(sf) = subs.get_Item(&VARIANT::from(i)) { walk(&sf, out, depth + 1) }
            }
        }
    }
    let _ = f.cast::<ITaskFolder>();
}

fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }

fn task_xml(description: &str, trigger: &str, principal: &str, exe: &str, args: &str, limit: &str, network: bool) -> String {
    format!(r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Author>macstyle</Author><Description>{}</Description></RegistrationInfo>
  <Triggers>{trigger}</Triggers>
  <Principals><Principal id="Author">{principal}</Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <StartWhenAvailable>true</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>{network}</RunOnlyIfNetworkAvailable>
    <Enabled>true</Enabled>
    <ExecutionTimeLimit>{limit}</ExecutionTimeLimit>
  </Settings>
  <Actions Context="Author"><Exec><Command>{}</Command><Arguments>{}</Arguments></Exec></Actions>
</Task>"#, esc(description), esc(exe), esc(args))
}

/// Every 5 days (and, when the computer was off then, as soon as it can afterwards: not at every start)
pub fn every_five_days_xml(description: &str, principal_user_sid: Option<&str>, exe: &str, args: &str) -> String {
    // the first check 5 days from now (the install that sets it up has just brought everything up to date)
    let t = sys::days_from_now(5);
    let start = format!("{:04}-{:02}-{:02}T{:02}:{:02}:00", t.y, t.mo, t.d, t.h, t.mi);
    let trigger = format!("<CalendarTrigger><StartBoundary>{start}</StartBoundary><Enabled>true</Enabled><RandomDelay>PT1H</RandomDelay><ScheduleByDay><DaysInterval>5</DaysInterval></ScheduleByDay></CalendarTrigger>");
    let principal = match principal_user_sid {
        Some(sid) => format!("<UserId>{}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel>", esc(sid)),
        None => "<UserId>S-1-5-18</UserId><RunLevel>HighestAvailable</RunLevel>".to_string(),
    };
    task_xml(description, &trigger, &principal, exe, args, "PT2H", true)
}

/// At every sign-in, as the person signing in (BUILTIN\Users), 20 seconds after
pub fn at_sign_in_xml(description: &str, exe: &str, args: &str) -> String {
    let trigger = "<LogonTrigger><Enabled>true</Enabled><Delay>PT20S</Delay></LogonTrigger>";
    let principal = "<GroupId>S-1-5-32-545</GroupId><RunLevel>LeastPrivilege</RunLevel>";
    task_xml(description, trigger, principal, exe, args, "PT1H", false)
}
