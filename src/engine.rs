use rand::Rng;
use serde::{Deserialize, Serialize};
use std::{
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
#[cfg(not(test))]
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GetAncestor, GetForegroundWindow, GetWindowThreadProcessId,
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
    mut r: Request,
    phone: bool,
) -> Result<u64, (u16, &'static str)> {
    if s.job.busy() {
        return Err((409, "Already typing."));
    }
    check(&r)?;
    // Remote Start is pressed with the editor already active. A notification
    // stealing focus during the countdown must not redirect the job.
    let target = phone.then(focus);
    if target.is_some_and(|hwnd| hwnd <= 0) {
        return Err((
            409,
            "Focus an editor on the PC before starting from your phone.",
        ));
    }
    r.text = r.text.replace("\r\n", "\n").replace('\r', "\n");
    let delay = r.delay.unwrap_or(5).clamp(0, 60);
    let id = s.job.id + 1;
    s.job = Job {
        state: "countdown",
        id,
        typed: 0,
        total: r.text.chars().count(),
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
        .spawn(move || run(state, id, r, delay, target))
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
#[cfg(not(test))]
fn send(events: &[INPUT]) -> bool {
    unsafe {
        SendInput(
            events.len() as u32,
            events.as_ptr(),
            size_of::<INPUT>() as i32,
        ) == events.len() as u32
    }
}
#[cfg(not(test))]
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
// Never inject into a user's foreground app during automated tests.
#[cfg(test)]
pub static TEST_OUTPUT: Mutex<Vec<u16>> = Mutex::new(Vec::new());
#[cfg(test)]
fn focus() -> isize {
    1
}
#[cfg(test)]
fn send(events: &[INPUT]) -> bool {
    let mut output = TEST_OUTPUT.lock().unwrap();
    for event in events {
        // All events are created by key() as keyboard input.
        let k = unsafe { event.Anonymous.ki };
        if k.dwFlags == KEYEVENTF_UNICODE {
            output.push(k.wScan)
        }
    }
    true
}
fn validate(s: &mut crate::Server, id: u64, target: isize) -> bool {
    if s.job.id != id || !s.job.busy() {
        return false;
    }
    if target <= 0 || focus() != target {
        stop(s, "Focus changed. Select a target window and start again.");
        return false;
    }
    #[cfg(not(test))]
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
                s.job.message =
                    "Keep the original window focused. Use Resume or F9 to continue.".into();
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
// Each chord goes through SendInput as a unit. Never leave Shift held across
// a pause or focus check. The waits give the destination editor time to react.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stroke {
    Text(char),
    Tap(u16),
    Select(u16),
}

impl Stroke {
    fn events(self, mode: Mode) -> Vec<INPUT> {
        let (vk, shift) = match self {
            Stroke::Text('\n') => (VK_RETURN, mode == Mode::Shift),
            Stroke::Text('\t') => (VK_TAB, false),
            Stroke::Text(ch) => {
                let mut events = Vec::with_capacity(4);
                for &unit in ch.encode_utf16(&mut [0; 2]).iter() {
                    events.push(key(0, unit, KEYEVENTF_UNICODE));
                    events.push(key(0, unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
                }
                return events;
            }
            Stroke::Tap(vk) => (vk, false),
            Stroke::Select(vk) => (vk, true),
        };
        let flags = if matches!(vk, VK_HOME | VK_END) {
            KEYEVENTF_EXTENDEDKEY
        } else {
            0
        };
        let mut events = Vec::with_capacity(4);
        if shift {
            events.push(key(VK_SHIFT, 0, 0));
        }
        events.push(key(vk, 0, flags));
        events.push(key(vk, 0, flags | KEYEVENTF_KEYUP));
        if shift {
            events.push(key(VK_SHIFT, 0, KEYEVENTF_KEYUP));
        }
        events
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pace {
    Fixed(u64),
    Character { minimum_ms: u64 },
}

// Stream the same actions to the Windows driver and the editor regression test.
// Progress counts input scalars, never helper keys or expanded spaces.
fn plan(
    text: &str,
    mode: Mode,
    clean_pairs: bool,
    mut emit: impl FnMut(Stroke, Pace, Option<usize>) -> Option<()>,
) -> Option<()> {
    use Pace::{Character, Fixed};
    use Stroke::{Select, Tap, Text};
    let mut position = 0;
    if mode != Mode::Code {
        for ch in text.chars() {
            position += 1;
            emit(Text(ch), Character { minimum_ms: 5 }, Some(position))?;
        }
        return Some(());
    }
    for segment in text.split_inclusive('\n') {
        let newline = segment.ends_with('\n');
        let line = segment.strip_suffix('\n').unwrap_or(segment);
        let blank = line.trim_matches([' ', '\t']).is_empty();
        if blank {
            position += line.len(); // spaces and tabs are ASCII
        } else {
            let mut indent = true;
            for (offset, ch) in line.char_indices() {
                position += 1;
                indent &= matches!(ch, ' ' | '\t');
                let stroke = if ch == '\t' {
                    for _ in 0..3 {
                        emit(Tap(VK_SPACE), Fixed(12), None)?;
                    }
                    Tap(VK_SPACE)
                } else {
                    Text(ch)
                };
                // Let a delayed suggestion open before dismissing it at high CPS.
                let minimum_ms = if offset + ch.len_utf8() == line.len() {
                    35
                } else if indent || ch == '\t' {
                    12
                } else {
                    7
                };
                emit(stroke, Character { minimum_ms }, Some(position))?;
            }
            let trim = clean_pairs && line.contains(['(', '[', '{', '\'', '"', '\x60', '<']);
            // Esc exits browser full screen. A temporary space dismisses the
            // suggestion before Enter, even when bracket cleanup is disabled.
            if newline || trim {
                // Ace updates the popup asynchronously. Give it a chance
                // to close before restoring the text and checking focus again.
                emit(Tap(VK_SPACE), Fixed(40), None)?;
                emit(Tap(VK_BACK), Fixed(35), None)?;
            }
            if trim {
                // v1.2.0's cleanup also applies at EOF, without adding Enter.
                emit(Select(VK_END), Fixed(50), None)?;
                emit(Tap(VK_SPACE), Fixed(25), None)?;
                emit(Tap(VK_BACK), Fixed(30), None)?;
            }
        }
        if newline {
            position += 1;
            emit(Tap(VK_RETURN), Fixed(100), None)?;
            emit(Tap(VK_SPACE), Fixed(28), None)?;
            emit(Select(VK_HOME), Fixed(60), None)?;
            emit(Tap(VK_BACK), Fixed(35), Some(position))?;
        }
    }
    Some(())
}

fn run(shared: Shared, id: u64, request: Request, delay: i64, target: Option<isize>) {
    let Request {
        text,
        newline: mode,
        humanize: human,
        clean_pairs,
        ..
    } = request;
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
    let target = target.unwrap_or_else(focus);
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
    let total = text.chars().count();
    let complete = plan(&text, mode, clean_pairs, |stroke, pace, count| {
        let cps = deliver(&shared, id, target, &stroke.events(mode), &mut due, count)?;
        match pace {
            Pace::Fixed(ms) => {
                thread::sleep(Duration::from_millis(ms));
                due = Instant::now();
            }
            Pace::Character { minimum_ms } => {
                if count == Some(total) && mode != Mode::Code {
                    return Some(());
                }
                let mut gap = 1. / cps;
                if human {
                    gap *= rng.random_range(0.55..1.55);
                    if stroke == Stroke::Text(' ') && rng.random_bool(0.1) {
                        gap += rng.random_range(0.05..0.18)
                    }
                }
                if mode == Mode::Code {
                    // Never spend a delayed key's time budget on the next one.
                    due = Instant::now();
                }
                due += Duration::from_secs_f64(gap).max(Duration::from_millis(minimum_ms));
                if due > Instant::now() {
                    thread::sleep(due.saturating_duration_since(Instant::now()));
                } else {
                    due = Instant::now();
                }
            }
        }
        Some(())
    });
    if complete.is_none() {
        return;
    }
    let mut s = shared.lock().unwrap();
    if s.job.id == id && s.job.busy() {
        s.job.typed = total;
        s.job.state = "done";
        s.log("Typing completed")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boundaries_and_cancel() {
        use Stroke::*;
        let mut output = vec![];
        plan("x\n \t\n\tf()", Mode::Code, true, |step, _, _| {
            output.push(step);
            Some(())
        })
        .unwrap();
        let reset = [Tap(VK_RETURN), Tap(VK_SPACE), Select(VK_HOME), Tap(VK_BACK)];
        let dismiss = [Tap(VK_SPACE), Tap(VK_BACK)];
        assert_eq!(output[0], Text('x'));
        assert_eq!(output[1..3], dismiss);
        assert_eq!(output[3..11], reset.repeat(2));
        assert_eq!(output[11..15], [Tap(VK_SPACE); 4]);
        assert_eq!(output[18..20], dismiss);
        assert_eq!(output[20..], [Select(VK_END), Tap(VK_SPACE), Tap(VK_BACK)]);
        for mode in [Mode::Enter, Mode::Shift, Mode::Code] {
            output.clear();
            plan("f()\n", mode, false, |step, _, _| {
                output.push(step);
                Some(())
            })
            .unwrap();
            assert!(!output.contains(&Select(VK_END)));
            if mode != Mode::Code {
                assert_eq!(output, [Text('f'), Text('('), Text(')'), Text('\n')]);
            } else {
                assert_eq!(output[3..5], dismiss);
            }
        }
        output.clear();
        assert!(
            plan("f()\nb", Mode::Code, true, |step, _, _| {
                output.push(step);
                (step != Select(VK_END)).then_some(())
            })
            .is_none()
        );
        assert_eq!(output.last(), Some(&Select(VK_END)));
    }

    #[test]
    fn code_does_not_exit_fullscreen() {
        for trim in [false, true] {
            let mut keys = vec![];
            let mut progress = vec![];
            let text = "x: float\n\nf()\nlast";
            plan(text, Mode::Code, trim, |stroke, _, count| {
                keys.extend(stroke.events(Mode::Code).into_iter().map(|e| unsafe {
                    let k = e.Anonymous.ki;
                    (k.wVk, k.dwFlags)
                }));
                progress.extend(count);
                Some(())
            })
            .unwrap();
            assert!(!keys.iter().any(|&(vk, _)| vk == VK_ESCAPE));
            assert_eq!(keys.last(), Some(&(0, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)));
            assert_eq!(progress, (1..=text.chars().count()).collect::<Vec<_>>());
        }
    }

    #[test]
    #[ignore = "Requires Python, Playwright, Edge and local Ace/Monaco packages"]
    fn code_editors() {
        use std::{
            io::Write,
            process::{Command, Stdio},
        };
        let source = "from dataclasses import dataclass\n\n@dataclass\nclass Vec2:\n    x: float\n    y: float\n  \t\n    def __add__(self, other: \"Vec2\") -> \"Vec2\":\n\t\treturn Vec2(self.x + other.x, self.y + other.y)";
        let mut cases = vec![];
        for (input, trim) in [
            (source, true),
            ("x: float\ny: float\n", false),
            ("f([1, 2], {\n\t'a': 1\n})", true),
        ] {
            let mut actions = vec![];
            plan(input, Mode::Code, trim, |step, pace, _| {
                let ms = match pace {
                    Pace::Fixed(ms) => ms,
                    Pace::Character { minimum_ms } => minimum_ms,
                };
                let key = match step {
                    Stroke::Text(c) => c.to_string(),
                    Stroke::Tap(VK_RETURN) => "Enter".into(),
                    Stroke::Tap(VK_SPACE) => "Space".into(),
                    Stroke::Tap(VK_BACK) => "Backspace".into(),
                    Stroke::Select(VK_HOME) => "Shift+Home".into(),
                    Stroke::Select(VK_END) => "Shift+End".into(),
                    _ => panic!("Unexpected code stroke"),
                };
                actions.push((key, ms));
                Some(())
            })
            .unwrap();
            cases.push((input, actions));
        }
        let mut child = Command::new("python")
            .arg("tests/code_mode.py")
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(&cases).unwrap())
            .unwrap();
        assert!(child.wait().unwrap().success());
    }
    #[test]
    fn events() {
        let keys = |ch, mode| Stroke::Text(ch).events(mode);
        assert_eq!(keys('😀', Mode::Enter).len(), 4);
        assert_eq!(keys('\t', Mode::Shift).len(), 2);
        assert_eq!(keys('\n', Mode::Shift).len(), 4);
        assert_eq!(keys('\n', Mode::Enter).len(), 2);
    }
}
