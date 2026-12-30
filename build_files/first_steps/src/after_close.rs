//! What a button started goes on once its window is closed: it changes the
//! system, and half of a change would be worse. The app then gives its place
//! to `sterenn-notify --after-close` (notify.rs): still the same process, so
//! what it started is its own to wait for. A notification tells the end.

use crate::failure::{self, Failure, Outcome};
use crate::{host, notice};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Output, Stdio};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError, mpsc};
use std::time::{Duration, Instant};
use sterenn_core::kernel::SIGTERM;

/// sterenn-notify's option for it, and the variable that says what to wait for
/// (every account can read a program's arguments)
pub const OPTION: &str = "--after-close";
const LEFT: &str = "STERENN_LEFT_RUNNING";

/// What the person asked for
#[derive(Clone)]
struct Work {
    /// The words of its button, or the title of its row
    title: String,
    /// What is said under it once it is done
    done: String,
    /// More is to do once the program that runs ends
    more: bool,
}

tokio::task_local! {
    static WORK: Work;
}

/// `work`, told under `title` when it ends after its window
pub async fn told<T>(title: impl Into<String>, work: impl Future<Output = T>) -> T {
    told_done(title, "", work).await
}

/// The same, with what is said once it is `done`
pub async fn told_done<T>(
    title: impl Into<String>,
    done: impl Into<String>,
    work: impl Future<Output = T>,
) -> T {
    let (title, done) = (title.into(), done.into());
    let more = false;
    failed_before().remove(&title);
    WORK.scope(Work { title, done, more }, work).await
}

/// One step of what is told. `more`: others follow, which only the app starts
pub async fn step<T>(more: bool, step: impl Future<Output = T>) -> T {
    match WORK.try_with(Work::clone) {
        Ok(work) if more => WORK.scope(Work { more, ..work }, step).await,
        _ => step.await,
    }
}

/// Why a work did not all go well, by its title, while the rest of it goes on
static FAILED: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

fn failed_before() -> MutexGuard<'static, BTreeMap<String, String>> {
    FAILED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One step did not work, and others follow: the window says it once all is
/// over, and so does the notification when it is closed before
pub fn step_failed(failure: &Failure) {
    if let Ok(title) = WORK.try_with(|work| work.title.clone()) {
        failed_before().insert(title, failure.reason());
    }
}

/// A program that runs, and the file it writes its errors to
struct Running {
    pid: u32,
    work: Work,
    log: Option<PathBuf>,
}

static RUNNING: Mutex<Vec<Running>> = Mutex::new(Vec::new());

fn running() -> MutexGuard<'static, Vec<Running>> {
    RUNNING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The app's name and its icon, for its notifications
static APP: OnceLock<(String, &'static str)> = OnceLock::new();

/// Says, as it starts, which app this is. Without it: Control Center
pub fn from(app: &str, icon: &'static str) {
    _ = APP.set((app.to_owned(), icon));
}

/// On the list of what runs, until it is dropped
struct Listed(u32);

impl Listed {
    fn new(pid: u32, work: Work, log: Option<&Path>) -> Self {
        let log = log.map(Path::to_owned);
        running().push(Running { pid, work, log });
        Listed(pid)
    }
}

impl Drop for Listed {
    fn drop(&mut self) {
        running().retain(|it| it.pid != self.0);
    }
}

/// Runs a program to its end, `input` on its standard input when given. What
/// a program told of says on its error output goes through a file: once the
/// window is closed nobody would read a pipe, which would end the program at
/// its next message
pub async fn output(
    mut command: tokio::process::Command,
    input: Option<String>,
) -> std::io::Result<Output> {
    use tokio::io::AsyncWriteExt;
    let work = WORK.try_with(Work::clone).ok();
    let log = work.as_ref().and_then(|_| failure::launch_log());
    let (log, file) = log.unzip();
    let mut child = command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stderr(file.map_or_else(Stdio::piped, Stdio::from))
        .spawn()
        .inspect_err(|_| _ = failure::log_said(log.as_deref()))?;
    let _listed = child
        .id()
        .zip(work)
        .map(|(pid, work)| Listed::new(pid, work, log.as_deref()));
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        let _ = stdin.write_all(input.as_bytes()).await;
    }
    let mut output = child.wait_with_output().await;
    if let (Ok(output), Some(said)) = (&mut output, failure::log_said(log.as_deref())) {
        output.stderr = said;
    }
    output
}

/// The window is closed: what still runs is left to sterenn-notify, in the
/// place of this program. Comes back when nothing runs, or without it
pub fn leaves() {
    let failed = failed_before();
    let left: Vec<Value> = running()
        .iter()
        .map(|it| {
            let Work { title, done, more } = &it.work;
            json!({
                "pid": it.pid, "title": title, "done": done, "more": more,
                "failed": failed.get(title), "log": it.log,
            })
        })
        .collect();
    drop(failed);
    if left.is_empty() {
        return;
    }
    let left = json!({ "app": APP.get(), "running": left });
    let mut program = host::program(notice::PROGRAM);
    program.arg(OPTION).env(LEFT, left.to_string());
    let error = host::replaced_by(&mut program);
    eprintln!("{}: {error}", notice::PROGRAM);
}

/// How what was left ended
pub struct Ended {
    pub title: String,
    /// What to say once it is done
    pub done: String,
    /// It had more to do, which did not start
    pub more: bool,
    /// How long it lasted without its window
    pub after: Duration,
    pub outcome: Outcome,
}

impl Ended {
    /// Of a work's several programs, the end with the most to tell says it
    fn weight(&self) -> u8 {
        match self.outcome {
            None => 0,
            Some(Ok(())) if self.more => 2,
            Some(Ok(())) => 1,
            Some(Err(_)) => 3,
        }
    }
}

/// What the app left, in sterenn-notify
pub struct Left {
    /// The app's name and its icon. None: Control Center
    pub app: Option<(String, String)>,
    running: Vec<Value>,
}

impl Left {
    pub fn read() -> Left {
        let left = host::env(LEFT).unwrap_or_default();
        let mut left: Value = serde_json::from_str(&left).unwrap_or_default();
        let words = |at: usize| left["app"][at].as_str().map(str::to_owned);
        Left {
            app: words(0).zip(words(1)),
            running: match left.get_mut("running").map(Value::take) {
                Some(Value::Array(running)) => running,
                _ => Vec::new(),
            },
        }
    }

    /// Tells how each work ended, once the last of its programs has
    pub fn each_end(self, mut tells: impl FnMut(Ended)) {
        let start = Instant::now();
        let words = |it: &Value, key: &str| it[key].as_str().unwrap_or_default().to_owned();
        // (how many programs of each work still run, and how the others ended)
        let mut works: HashMap<String, (usize, Vec<Ended>)> = HashMap::new();
        let (sends, ends) = mpsc::channel();
        for it in self.running {
            works.entry(words(&it, "title")).or_default().0 += 1;
            let sends = sends.clone();
            std::thread::spawn(move || {
                let pid = it["pid"].as_u64().and_then(|pid| u32::try_from(pid).ok());
                let status = pid.and_then(host::waited);
                _ = sends.send((it, status));
            });
        }
        drop(sends);
        for (it, status) in ends {
            let title = words(&it, "title");
            let Some((others, ended)) = works.get_mut(&title) else {
                continue;
            };
            *others -= 1;
            let said = failure::log_said(it["log"].as_str().map(Path::new)).unwrap_or_default();
            if let Some(status) = status {
                let before = it["failed"].as_str();
                ended.push(Ended {
                    outcome: match before {
                        Some(reason) => Some(Err(failure::known(reason.to_owned()))),
                        None => outcome(&title, status, &said),
                    },
                    title,
                    done: words(&it, "done"),
                    more: it["more"] == true,
                    after: start.elapsed(),
                });
            }
            if *others == 0
                && let Some(ended) = ended.drain(..).max_by_key(Ended::weight)
            {
                tells(ended);
            }
        }
    }
}

/// pkexec ends with the window that started it (SIGTERM) for as long as it
/// asks for the password: nothing was done, and the person closed the question
fn outcome(title: &str, status: ExitStatus, said: &[u8]) -> Outcome {
    if status.signal() == Some(SIGTERM) {
        return None;
    }
    failure::outcome(title, status, said)
}

#[cfg(test)]
#[path = "after_close_tests.rs"]
mod tests;
