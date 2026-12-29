use rand::Rng;
use serde::{Deserialize, Serialize};
use std::{
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::UI::{
    Input::KeyboardAndMouse::*,
    WindowsAndMessaging::{GA_ROOT, GetAncestor, GetForegroundWindow, GetWindowThreadProcessId},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Code,
    Shift,
    Enter,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub text: String,
    #[serde(default)]
    pub newline: Mode,
    pub cps: Option<f64>,
    pub delay: Option<i64>,
    #[serde(default)]
    pub humanize: bool,
    #[serde(default)]
    pub clean_pairs: bool,
}
#[derive(Clone, Serialize)]
pub struct Job {
    pub state: &'static str,
    pub typed: usize,
    pub total: usize,
    pub mode: Mode,
    pub cps: f64,
    pub countdown: i64,
    pub id: u64,
    pub message: String,
}
impl Default for Job {
    fn default() -> Self {
        Self {
            state: "idle",
            typed: 0,
            total: 0,
            mode: Mode::Code,
            cps: 14.,
            countdown: 0,
            id: 0,
            message: String::new(),
        }
    }
}
impl Job {
    pub fn busy(&self) -> bool {
        matches!(self.state, "countdown" | "typing" | "paused")
    }
}
pub type Shared = Arc<Mutex<crate::Server>>;
pub fn pause(s: &mut crate::Server) {
    match s.job.state {
        "typing" => {
            s.job.state = "paused";
            s.log("Typing paused");
        }
        "paused" => {
            s.job.state = "typing";
            s.log("Typing resumed");
        }
        _ => (),
    }
}
pub fn stop(s: &mut crate::Server, reason: &str) {
    if s.job.busy() {
        s.job.state = "stopped";
        s.job.countdown = 0;
        s.job.message = reason.into();
        s.log(reason);
    }
}
pub fn check(r: &Request) -> Result<(), (u16, &'static str)> {
    if r.text.trim().is_empty() {
        return Err((400, "Nothing to type."));
    }
    if r.text.chars().count() > 200_000 {
        return Err((400, "Use at most 200,000 characters."));
    }
    if r.text.chars().any(|c| {
        (c.is_control() && !matches!(c, '\t' | '\r' | '\n'))
            || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
    }) {
        return Err((400, "Remove unsupported control characters."));
    }
    if r.cps.is_some_and(|n| !(1.0..=200.0).contains(&n))
        || r.delay.is_some_and(|n| !(0..=60).contains(&n))
        || (r.clean_pairs && r.newline != Mode::Code)
    {
        return Err((400, "Invalid speed, delay or code option."));
    }
    Ok(())
}
pub fn start(
    shared: &Shared,
    s: &mut crate::Server,
    r: Request,
) -> Result<u64, (u16, &'static str)> {
    if s.job.busy() {
        return Err((409, "Already typing."));
    }
    check(&r)?;
    let text = r.text.replace("\r\n", "\n").replace('\r', "\n");
    let delay = r.delay.unwrap_or(5).clamp(0, 60);
    let id = s.job.id + 1;
    s.job = Job {
        state: "countdown",
        id,
        typed: 0,
        total: text.chars().count(),
        mode: r.newline,
        cps: r.cps.unwrap_or(14.).clamp(1., 200.),
        countdown: delay,
        message: String::new(),
    };
    s.log(&format!(
        "Queued {} characters · {:?} · {} CPS",
        s.job.total, r.newline, s.job.cps
    ));
    let state = shared.clone();
    if thread::Builder::new()
        .spawn(move || run(state, id, text, r.newline, r.humanize, delay, r.clean_pairs))
        .is_err()
    {
        stop(s, "Could not start the typing worker.");
        return Err((503, "Could not start the typing worker."));
    }
    Ok(id)
}

fn key(vk: u16, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}
fn keys(ch: char, mode: Mode) -> Vec<INPUT> {
    let mut events = Vec::with_capacity(8);
    let mut tap = |vk, shift| {
        if shift {
            events.push(key(VK_SHIFT, 0, 0))
        }
        events.push(key(vk, 0, 0));
        events.push(key(vk, 0, KEYEVENTF_KEYUP));
        if shift {
            events.push(key(VK_SHIFT, 0, KEYEVENTF_KEYUP))
        }
    };
    match ch {
        '\n' => tap(VK_RETURN, mode == Mode::Shift),
        '\t' if mode == Mode::Code => {
            for _ in 0..4 {
                tap(VK_SPACE, false)
            }
        }
        '\t' => tap(VK_TAB, false),
        _ => {
            for &unit in ch.encode_utf16(&mut [0; 2]).iter() {
                events.push(key(0, unit, KEYEVENTF_UNICODE));
                events.push(key(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
            }
        }
    }
    events
}
fn send(events: &[INPUT]) -> bool {
    unsafe {
        SendInput(
            events.len() as u32,
            events.as_ptr(),
            size_of::<INPUT>() as i32,
        ) == events.len() as u32
    }
}
fn focus() -> isize {
    unsafe {
        let hwnd = GetAncestor(GetForegroundWindow(), GA_ROOT);
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == std::process::id() {
            -1
        } else if pid == 0 {
            0
        } else {
            hwnd as isize
        }
    }
}
fn validate(s: &mut crate::Server, id: u64, target: isize) -> bool {
    if s.job.id != id || !s.job.busy() {
        return false;
    }
    if target <= 0 || focus() != target {
        stop(s, "Focus changed. Select a target window and start again.");
        return false;
    }
    if unsafe {
        [VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN, VK_SHIFT]
            .iter()
            .any(|k| GetAsyncKeyState(*k as i32) < 0)
    } {
        stop(s, "Modifier key held. Release it and start again.");
        return false;
    }
    true
}
// Dashboard clicks transfer focus before the corresponding command arrives.
// Hold all input, including indentation cleanup, until the original target is active.
fn deliver(
    shared: &Shared,
    id: u64,
    target: isize,
    events: &[INPUT],
    due: &mut Instant,
    count: Option<usize>,
) -> Option<f64> {
    let mut in_app = None;
    loop {
        let mut s = shared.lock().unwrap();
        if s.job.id != id || !s.job.busy() {
            return None;
        }
        if s.job.state == "paused" || focus() == -1 {
            if s.job.state == "paused" {
                s.job.message = "Return to the original window and press F9 to resume.".into();
                in_app = None;
            } else {
                s.job.message = "Select the original window to continue.".into();
                if in_app.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(5) {
                    pause(&mut s);
                }
            }
            drop(s);
            thread::sleep(Duration::from_millis(30));
            *due = Instant::now();
            continue;
        }
        if !validate(&mut s, id, target) {
            return None;
        }
        s.job.message.clear();
        if !send(events) {
            stop(&mut s, "Windows blocked input. Check the target app.");
            return None;
        }
        if let Some(i) = count {
            s.job.typed = i
        }
        return Some(s.job.cps);
    }
}
fn run(
    shared: Shared,
    id: u64,
    text: String,
    mode: Mode,
    human: bool,
    delay: i64,
    clean_pairs: bool,
) {
    for left in (1..=delay).rev() {
        {
            let mut s = shared.lock().unwrap();
            if s.job.id != id || !s.job.busy() {
                return;
            }
            s.job.countdown = left;
        }
        thread::sleep(Duration::from_secs(1))
    }
    let target = focus();
    {
        let mut s = shared.lock().unwrap();
        if !validate(&mut s, id, target) {
            return;
        }
        s.job.state = "typing";
        s.job.countdown = 0;
        s.log("Typing started");
    }
    let mut rng = rand::rng();
    let mut due = Instant::now();
    let mut indent = true;
    let total = text.chars().count();

    for (i, ch) in text.chars().enumerate() {
        if ch == '\n' && mode == Mode::Code && clean_pairs {
            let trim = [
                key(VK_SHIFT, 0, 0),
                key(VK_END, 0, KEYEVENTF_EXTENDEDKEY),
                key(VK_END, 0, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
                key(VK_SHIFT, 0, KEYEVENTF_KEYUP),
                key(VK_SPACE, 0, 0),
                key(VK_SPACE, 0, KEYEVENTF_KEYUP),
                key(VK_BACK, 0, 0),
                key(VK_BACK, 0, KEYEVENTF_KEYUP),
            ];
            if deliver(&shared, id, target, &trim, &mut due, None).is_none() {
                return;
            }
            thread::sleep(Duration::from_millis(30));
        }
        let Some(cps) = deliver(&shared, id, target, &keys(ch, mode), &mut due, Some(i + 1)) else {
            return;
        };
        if ch == '\n' && mode == Mode::Code {
            thread::sleep(Duration::from_millis(90));
            let cleanup = [
                key(VK_SPACE, 0, 0),
                key(VK_SPACE, 0, KEYEVENTF_KEYUP),
                key(VK_SHIFT, 0, 0),
                key(VK_HOME, 0, KEYEVENTF_EXTENDEDKEY),
                key(VK_HOME, 0, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
                key(VK_SHIFT, 0, KEYEVENTF_KEYUP),
                key(VK_BACK, 0, 0),
                key(VK_BACK, 0, KEYEVENTF_KEYUP),
            ];
            if deliver(&shared, id, target, &cleanup, &mut due, None).is_none() {
                return;
            }
            due = Instant::now();
        }
        if i + 1 == total {
            break;
        }
        indent = ch == '\n' || (indent && matches!(ch, ' ' | '\t'));
        let mut gap = (1. / cps).max(if mode != Mode::Code {
            0.005
        } else if indent {
            0.012
        } else {
            0.007
        });
        if human {
            gap *= rng.random_range(0.55..1.55);
            if ch == ' ' && rng.random_bool(0.1) {
                gap += rng.random_range(0.05..0.18)
            }
        }
        due += Duration::from_secs_f64(gap);
        if due > Instant::now() {
            thread::sleep(due.saturating_duration_since(Instant::now()))
        } else {
            due = Instant::now()
        }
    }
    let mut s = shared.lock().unwrap();
    if s.job.id == id && s.job.busy() {
        s.job.state = "done";
        s.log("Typing completed")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn events() {
        assert_eq!(keys('😀', Mode::Enter).len(), 4);
        assert_eq!(keys('\t', Mode::Code).len(), 8);
        assert_eq!(keys('\t', Mode::Shift).len(), 2);
        assert_eq!(keys('\n', Mode::Shift).len(), 4);
        assert_eq!(keys('\n', Mode::Enter).len(), 2);
    }
}
