//! What a button started goes on once its window is closed: it changes the
//! system, and half of a change would be worse. The app then gives its place
//! to `sterenn-notify --after-close` (notify.rs): still the same process, so
//! what it started is its own to wait for. A notification tells the end.

use crate::failure::{self, Outcome};
use crate::{host, notice};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// sterenn-notify's option for it, and the variable that says what to wait for
/// (every account can read a program's arguments)
pub const OPTION: &str = "--after-close";
const LEFT: &str = "STERENN_LEFT_RUNNING";

/// What the person asked for, in the words of its button
#[derive(Clone)]
struct Work {
    title: String,
    /// More is to do once the program that runs ends
    more: bool,
}

tokio::task_local! {
    static WORK: Work;
}

/// `work`, told under `title` when it ends after its window
pub async fn told<T>(title: impl Into<String>, work: impl Future<Output = T>) -> T {
    let title = title.into();
    WORK.scope(Work { title, more: false }, work).await
}

/// One step of what is told. `more`: others follow, which only the app starts
pub async fn step<T>(more: bool, step: impl Future<Output = T>) -> T {
    match WORK.try_with(Work::clone) {
        Ok(work) if more => WORK.scope(Work { more, ..work }, step).await,
        _ => step.await,
    }
}

/// A program that runs, and the file it writes its errors to
struct Running {
    pid: u32,
    work: Work,
    log: Option<PathBuf>,
}

static RUNNING: Mutex<Vec<Running>> = Mutex::new(Vec::new());

fn running() -> std::sync::MutexGuard<'static, Vec<Running>> {
    RUNNING.lock().unwrap_or_else(|broken| broken.into_inner())
}

/// On the list of what runs, until it is dropped
struct Listed(u32);

impl Listed {
    fn new(pid: u32, log: Option<&Path>) -> Option<Self> {
        let work = WORK.try_with(Work::clone).ok()?;
        let log = log.map(Path::to_owned);
        running().push(Running { pid, work, log });
        Some(Listed(pid))
    }
}

impl Drop for Listed {
    fn drop(&mut self) {
        running().retain(|it| it.pid != self.0);
    }
}

/// Runs a program to its end, `input` on its standard input when given. What
/// it says on its error output goes through a file: once the window is closed
/// nobody would read a pipe, which would end the program at its next message
pub async fn output(
    mut command: tokio::process::Command,
    input: Option<String>,
) -> std::io::Result<Output> {
    use tokio::io::AsyncWriteExt;
    let (log, file) = failure::launch_log().unzip();
    let mut child = command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stderr(file.map_or_else(Stdio::piped, Stdio::from))
        .spawn()
        .inspect_err(|_| _ = failure::log_said(log.as_deref()))?;
    let _listed = child.id().map(|pid| Listed::new(pid, log.as_deref()));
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
    let left: Vec<Value> = running()
        .iter()
        .map(|it| {
            json!({ "pid": it.pid, "title": it.work.title, "more": it.work.more, "log": it.log })
        })
        .collect();
    if left.is_empty() {
        return;
    }
    let mut program = host::program(notice::PROGRAM);
    program.arg(OPTION).env(LEFT, Value::from(left).to_string());
    let error = host::replaced_by(&mut program);
    eprintln!("{}: {error}", notice::PROGRAM);
}

/// How what was left ended
pub struct Ended {
    pub title: String,
    /// It had more to do, which did not start
    pub more: bool,
    /// How long it lasted without its window
    pub after: Duration,
    pub outcome: Outcome,
}

/// In sterenn-notify: the end of all that the app left
pub fn each_end(mut tells: impl FnMut(Ended)) {
    let start = Instant::now();
    let left = host::env(LEFT).unwrap_or_default();
    let left: Vec<Value> = serde_json::from_str(&left).unwrap_or_default();
    for (at, it) in left.iter().enumerate() {
        let pid = it["pid"].as_u64().and_then(|pid| u32::try_from(pid).ok());
        let Some(status) = pid.and_then(host::waited) else {
            continue;
        };
        let said = failure::log_said(it["log"].as_str().map(Path::new)).unwrap_or_default();
        let title = it["title"].as_str().unwrap_or_default().to_owned();
        let outcome = failure::outcome(&title, status, &said);
        // (two programs for one button: the last one says it)
        let beside = left[at + 1..].iter().any(|next| next["title"] == *title);
        if beside && outcome == Some(Ok(())) {
            continue;
        }
        tells(Ended {
            outcome,
            title,
            more: it["more"] == true,
            after: start.elapsed(),
        });
    }
}

#[cfg(test)]
#[path = "after_close_tests.rs"]
mod tests;
