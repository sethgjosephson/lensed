// The GPU step files and the GPU log, which name what the engine was doing on the GPU when the process ended.
// A graphics driver can end the process without a panic or an error, so each step that can do so is written to a file before it runs and cleared after it.
// Each process holds one step file, gpu-step-<n>.txt, locked for its life: the operating system releases the lock when the process ends, so a file that is not locked and not empty is from a process that ended during a step.
// Nothing here returns an error or panics: without a folder or a file the steps run as they would without this module.

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

// Environment variable naming the folder of the step files and the GPU log.
pub const LOG_DIR_VAR: &str = "LENSED_LOG_DIR";

// The GPU log, the file it moves to when it is longer than LOG_MAX_BYTES as a process starts, and that length.
pub const LOG_FILE: &str = "gpu.log";
pub const LOG_FILE_PREVIOUS: &str = "gpu_previous.log";
pub const LOG_MAX_BYTES: u64 = 1_000_000;

// The step files of a folder, the most processes that record steps at once.
pub const STEP_FILES: usize = 16;

// The lines kept for a host that has not taken them (Steps::take_lines).
const PENDING_LINES: usize = 64;

// The app's identifier, which names its folder of logs.
const APP_ID: &str = "com.lensed.app";

// The folder of the desktop app's logs, which every host shares: LENSED_LOG_DIR when set, else the folder of docs/APP.md, Log.
pub fn log_dir() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(dir) = var(LOG_DIR_VAR) {
        return Some(dir);
    }
    if cfg!(windows) {
        var("LOCALAPPDATA").map(|d| d.join(APP_ID).join("logs"))
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|d| d.join("Library").join("Logs").join(APP_ID))
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|d| d.join(".local").join("share"))).map(|d| d.join(APP_ID).join("logs"))
    }
}

// The step file of a process that ended during a step.
#[derive(Clone, Debug, PartialEq)]
pub struct Crash {
    // The backend of the step as LENSED_BACKEND names it, or the list of backends an adapter was requested from.
    pub backend: String,
    // The file's lines, joined with commas.
    pub text: String,
}

// What a step file says of a process that ended during a step, None for an empty one.
fn crash_of(text: &str) -> Option<Crash> {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if lines.is_empty() {
        return None;
    }
    let backend = lines.iter().find_map(|l| l.strip_prefix("backend: ")).unwrap_or("").to_string();
    Some(Crash { backend, text: lines.join(", ") })
}

// The device a step runs on, as the lines of a step file.
pub fn place(backend: &str, adapter: Option<&wgpu::AdapterInfo>) -> String {
    let mut out = format!("backend: {backend}\n");
    if let Some(a) = adapter {
        out += &format!("adapter: {}\ndriver: {}\n", one_line(&a.name), one_line(&driver_of(a)));
    }
    out
}

// The driver's name and version as the adapter reports them, "unknown" without either.
pub fn driver_of(a: &wgpu::AdapterInfo) -> String {
    let text = format!("{} {}", a.driver, a.driver_info).trim().to_string();
    if text.is_empty() { "unknown".into() } else { text }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Default)]
struct State {
    file: Option<std::fs::File>,
    // The steps running now by id, each as the lines the file holds for it.
    active: Vec<(u64, String)>,
    next: u64,
    // The log lines no host has taken yet.
    pending: Vec<String>,
    // Why the process draws on a backend other than its first (Steps::set_reason).
    reason: Option<String>,
}

// The step file and the GPU log of one process.
pub struct Steps {
    dir: Option<PathBuf>,
    // The first lines of every step file of this process.
    process: String,
    crashes: Vec<Crash>,
    state: Mutex<State>,
}

// A step in progress, which its drop ends.
pub struct Step {
    steps: Arc<Steps>,
    id: u64,
}

impl Drop for Step {
    fn drop(&mut self) {
        self.steps.end(self.id);
    }
}

// The steps of this process, opened on first use in log_dir().
pub fn process() -> &'static Arc<Steps> {
    static STEPS: OnceLock<Arc<Steps>> = OnceLock::new();
    STEPS.get_or_init(|| Steps::open(log_dir()))
}

impl Steps {
    // Reads and clears the step files that processes ended during a step left in `dir`, writes each to the log, and takes a step file for this process.
    pub fn open(dir: Option<PathBuf>) -> Arc<Steps> {
        let exe = std::env::current_exe().ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_else(|| "unknown".into());
        let process = format!("process: {exe} {}\nversion: {}\n", std::process::id(), env!("CARGO_PKG_VERSION"));
        let mut crashes = Vec::new();
        let mut file = None;
        if let Some(dir) = &dir {
            let _ = std::fs::create_dir_all(dir);
            rotate(dir);
            for n in 0..STEP_FILES {
                let path = dir.join(format!("gpu-step-{n}.txt"));
                // A new file is made only for this process to hold.
                if file.is_some() && !path.exists() {
                    continue;
                }
                let Ok(mut f) = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&path) else { continue };
                if f.try_lock().is_err() {
                    continue;
                }
                let mut bytes = Vec::new();
                let _ = f.read_to_end(&mut bytes);
                if let Some(c) = crash_of(&String::from_utf8_lossy(&bytes)) {
                    crashes.push(c);
                    let _ = f.set_len(0);
                }
                if file.is_none() {
                    file = Some(f);
                }
            }
        }
        let steps = Arc::new(Steps { dir, process, crashes, state: Mutex::new(State { file, ..Default::default() }) });
        for c in &steps.crashes {
            steps.note(&format!("an earlier process ended during a GPU step: {}", c.text));
        }
        steps
    }

    // What the processes that ended during a step left, as this process found it when it opened the steps.
    pub fn crashes(&self) -> &[Crash] {
        &self.crashes
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    // Writes the step `what` at `place` (the function place) to the step file; the step ends when the returned value is dropped.
    pub fn begin(self: &Arc<Self>, what: &str, place: &str) -> Step {
        let mut st = self.state();
        let id = st.next;
        st.next += 1;
        st.active.push((id, format!("step: {}\n{place}", one_line(what))));
        self.write(&mut st);
        Step { steps: self.clone(), id }
    }

    fn end(&self, id: u64) {
        let mut st = self.state();
        st.active.retain(|(i, _)| *i != id);
        self.write(&mut st);
    }

    // Writes the steps running now to the step file, which is empty when there are none.
    // The file is not flushed to the disk: the operating system keeps what a process wrote when the process ends.
    fn write(&self, st: &mut State) {
        let text = if st.active.is_empty() { String::new() } else { format!("{}{}", self.process, st.active.iter().map(|(_, s)| s.as_str()).collect::<String>()) };
        let Some(f) = st.file.as_mut() else { return };
        if !text.is_empty() {
            let _ = f.seek(SeekFrom::Start(0));
            let _ = f.write_all(text.as_bytes());
        }
        let _ = f.set_len(text.len() as u64);
    }

    // Appends a line to the GPU log and keeps it for the host's own log (take_lines).
    pub fn note(&self, line: &str) {
        let line = one_line(line);
        if let Some(dir) = &self.dir {
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join(LOG_FILE)) {
                let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
                let _ = f.write_all(format!("{} {}: {line}\n", utc_text(secs), one_line(self.process.lines().next().unwrap_or("").trim_start_matches("process: "))).as_bytes());
            }
        }
        let mut st = self.state();
        if st.pending.len() == PENDING_LINES {
            st.pending.remove(0);
        }
        st.pending.push(line);
    }

    // Notes why the process draws on a backend other than its first and keeps it for the errors of that backend (gpu.rs fault_note).
    pub fn set_reason(&self, reason: &str) {
        self.note(reason);
        self.state().reason = Some(one_line(reason));
    }

    pub fn reason(&self) -> Option<String> {
        self.state().reason.clone()
    }

    // The lines noted and not yet taken, oldest first, which a host writes to its own log.
    pub fn take_lines(&self) -> Vec<String> {
        std::mem::take(&mut self.state().pending)
    }

    // The bytes of the lines noted and not yet taken, joined with line ends.
    pub fn pending_bytes(&self) -> usize {
        let st = self.state();
        st.pending.iter().map(|l| l.len() + 1).sum::<usize>().saturating_sub(1)
    }
}

// Moves a GPU log longer than LOG_MAX_BYTES to LOG_FILE_PREVIOUS.
fn rotate(dir: &Path) {
    let log = dir.join(LOG_FILE);
    if std::fs::metadata(&log).is_ok_and(|m| m.len() > LOG_MAX_BYTES) {
        let previous = dir.join(LOG_FILE_PREVIOUS);
        let _ = std::fs::remove_file(&previous);
        let _ = std::fs::rename(&log, &previous);
    }
}

// The time as "YYYY-MM-DD HH:MM:SS UTC" from seconds since the Unix epoch (Hinnant's civil_from_days, http://howardhinnant.github.io/date_algorithms.html).
fn utc_text(secs: u64) -> String {
    let z = (secs / 86400) as i64 + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let s = secs % 86400;
    format!("{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} UTC", s / 3600, s / 60 % 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    // An empty folder of this test's own.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lensed-steps-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    // The bytes of the first step file, which a process reads once the lock is released.
    fn first(dir: &Path) -> String {
        std::fs::read_to_string(dir.join("gpu-step-0.txt")).unwrap()
    }

    const PLACE: &str = "backend: vulkan\nadapter: Card\ndriver: Maker 1.2\n";

    #[test]
    fn a_process_that_ends_in_a_step_is_found_once() {
        let dir = folder("crash");
        let run = Steps::open(Some(dir.clone()));
        assert!(run.crashes().is_empty());
        let step = run.begin("compute pipeline csSum", PLACE);
        // Ends the run without ending the step, as a crash does: the file closes, and its lock with it.
        run.state().file = None;
        assert!(first(&dir).contains("step: compute pipeline csSum\nbackend: vulkan\nadapter: Card\ndriver: Maker 1.2"));
        let next = Steps::open(Some(dir.clone()));
        assert_eq!(next.crashes().len(), 1);
        assert_eq!(next.crashes()[0].backend, "vulkan");
        assert!(next.crashes()[0].text.contains("step: compute pipeline csSum, backend: vulkan, adapter: Card, driver: Maker 1.2"));
        assert!(std::fs::read_to_string(dir.join(LOG_FILE)).unwrap().contains("an earlier process ended during a GPU step"));
        assert_eq!(next.take_lines().len(), 1);
        assert!(next.take_lines().is_empty());
        next.state().file = None;
        assert!(Steps::open(Some(dir.clone())).crashes().is_empty(), "a crash was reported twice");
        drop(step);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // The folder a child process of this test takes, unset in the test's own process.
    const CHILD_DIR: &str = "LENSED_STEPS_TEST_CHILD";

    // The operating system ends a child process in the middle of a step, as a driver's fault does.
    #[test]
    fn an_aborted_process_leaves_its_step() {
        if let Some(dir) = std::env::var_os(CHILD_DIR) {
            let _step = Steps::open(Some(dir.into())).begin("render pipeline ghosts", PLACE);
            std::process::abort();
        }
        let dir = folder("abort");
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "steps::tests::an_aborted_process_leaves_its_step"])
            .env(CHILD_DIR, &dir)
            .output()
            .unwrap();
        assert!(!child.status.success());
        let found = Steps::open(Some(dir.clone()));
        assert_eq!(found.crashes().len(), 1);
        assert!(found.crashes()[0].text.contains("step: render pipeline ghosts, backend: vulkan"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_finished_step_leaves_an_empty_file() {
        let dir = folder("clean");
        let run = Steps::open(Some(dir.clone()));
        let a = run.begin("shader module a long name", PLACE);
        let b = run.begin("readback", PLACE);
        drop(a);
        assert_eq!(run.state().active.len(), 1);
        drop(b);
        run.state().file = None;
        assert_eq!(first(&dir), "");
        assert!(Steps::open(Some(dir.clone())).crashes().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_step_that_panics_is_not_a_crash() {
        let dir = folder("panic");
        let run = Steps::open(Some(dir.clone()));
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _step = run.begin("device creation", PLACE);
            panic!("a reported error");
        }));
        assert!(caught.is_err());
        run.state().file = None;
        assert_eq!(first(&dir), "");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_step_of_a_running_process_is_not_a_crash() {
        let dir = folder("live");
        let one = Steps::open(Some(dir.clone()));
        let _step = one.begin("device creation", PLACE);
        let two = Steps::open(Some(dir.clone()));
        assert!(two.crashes().is_empty());
        let other = two.begin("adapter request", "backend: dx12\n");
        one.state().file = None;
        two.state().file = None;
        let found = Steps::open(Some(dir.clone()));
        let backends: Vec<&str> = found.crashes().iter().map(|c| c.backend.as_str()).collect();
        assert_eq!(backends, ["vulkan", "dx12"]);
        drop(other);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn steps_run_without_a_folder_that_can_be_written() {
        for dir in [None, Some(std::env::current_exe().unwrap().join("not a folder"))] {
            let run = Steps::open(dir);
            drop(run.begin("device creation", PLACE));
            run.note("a line");
            assert_eq!(run.pending_bytes(), 6);
            assert_eq!(run.take_lines(), ["a line"]);
        }
    }

    #[test]
    fn a_long_log_moves_aside_and_lines_not_taken_are_bounded() {
        let dir = folder("log");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(LOG_FILE), vec![b'x'; LOG_MAX_BYTES as usize + 1]).unwrap();
        let run = Steps::open(Some(dir.clone()));
        assert!(dir.join(LOG_FILE_PREVIOUS).is_file() && !dir.join(LOG_FILE).exists());
        (0..PENDING_LINES + 3).for_each(|i| run.note(&format!("line {i}")));
        let lines = run.take_lines();
        assert_eq!((lines.len(), lines[0].as_str()), (PENDING_LINES, "line 3"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn times_are_utc() {
        assert_eq!(utc_text(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(utc_text(951_782_400), "2000-02-29 00:00:00 UTC");
        assert_eq!(utc_text(1_000_000_000), "2001-09-09 01:46:40 UTC");
    }
}
