use super::*;
use crate::host::{Host, wait_for};

/// Runs `work` until its program has written that it started, and closes the
/// window then. What sterenn-notify is given to wait for
fn closed_during(host: &Host, work: impl Future<Output = Outcome>) -> Value {
    // (what runs is the list of the whole program: one window at a time)
    static WINDOW: Mutex<()> = Mutex::new(());
    let _window = WINDOW.lock().unwrap_or_else(|broken| broken.into_inner());
    host.program(
        "sterenn-notify",
        "echo \"$STERENN_LEFT_RUNNING\" > \"$ROOT/left.new\"; mv \"$ROOT/left.new\" \"$ROOT/left\"",
    );
    let _ = std::fs::remove_file(host.path("/started"));
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let waits = runtime.block_on(async {
        let mut work = Box::pin(work);
        let started = async {
            while !host.path("/started").exists() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::select! {
            _ = &mut work => panic!("it did not wait"),
            () = started => {}
        }
        leaves();
        // (never dropped, as in an app that gives its place: tokio would
        // wait for its program in the runtime of another test)
        std::mem::forget(work);
        !std::mem::take(&mut *running()).is_empty()
    });
    if !waits {
        return Value::Null;
    }
    let file = host.path("/left");
    wait_for("sterenn-notify", || file.exists());
    let left = std::fs::read_to_string(&file).unwrap();
    std::fs::remove_file(file).unwrap();
    serde_json::from_str(&left).unwrap()
}

/// A program that goes on once its window is closed, until the file "go" is
/// there or the one of its first argument, then `ends`
fn works(host: &Host, ends: &str) {
    let script = format!(
        "touch \"$ROOT/started\"\n\
         while [ -d \"$ROOT\" ] && [ ! -e \"$ROOT/go\" ] && [ ! -e \"$ROOT/$1\" ]\n\
         do sleep 0.01; done\n{ends}"
    );
    host.program("works", &script);
}

fn runs(what: &str) -> impl Future<Output = Outcome> + use<> {
    failure::run("works", vec![what.to_owned()], None)
}

/// What was left by several closed windows, as by one
fn together(left: &[Value]) -> Value {
    let running = left.iter().flat_map(|it| it["running"].as_array().cloned());
    json!({ "running": running.flatten().collect::<Vec<_>>() })
}

fn each_end(host: &Host, left: &Value, tells: impl FnMut(Ended)) {
    host.set_env(LEFT, &left.to_string());
    Left::read().each_end(tells);
}

/// The ends told for what was left
fn ends(host: &Host, left: &Value) -> Vec<Ended> {
    let go = host.write("/go", "");
    let mut ends = Vec::new();
    each_end(host, left, |ended| ends.push(ended));
    std::fs::remove_file(go).unwrap();
    ends
}

#[test]
fn the_end_comes_after_the_window() {
    let host = Host::new("after-close");
    // Its messages go somewhere, and say why it did not work
    works(
        &host,
        "echo one >&2; echo 'No space left on device' >&2; exit 1",
    );
    let left = closed_during(&host, told("Clean up", runs("it")));
    let work = &left["running"][0];
    assert_eq!(
        (&work["title"], &work["more"]),
        (&json!("Clean up"), &json!(false))
    );
    let log = PathBuf::from(work["log"].as_str().unwrap());
    let ended = ends(&host, &left);
    assert_eq!(
        (ended.len(), ended[0].title.as_str(), ended[0].more),
        (1, "Clean up", false)
    );
    let Some(Err(failure)) = &ended[0].outcome else {
        panic!("{:?}", ended[0].outcome);
    };
    assert!(matches!(failure.cause, failure::Cause::DiskFull(_)));
    assert!(!log.exists());
    // The password not given, or its question closed with the window
    for ends_so in [
        "echo 'Error: Request dismissed' >&2; exit 126",
        "kill -TERM $$",
    ] {
        works(&host, ends_so);
        let left = closed_during(&host, told("Clean up", runs("it")));
        assert_eq!(ends(&host, &left)[0].outcome, None, "{ends_so}");
    }
    // Other steps came after it, which nobody starts
    works(&host, "");
    let steps = async {
        step(true, runs("it")).await;
        step(false, runs("it")).await
    };
    from("First steps", "sterenn-welcome");
    let left = closed_during(&host, told_done("Install", "All there.", steps));
    host.set_env(LEFT, &left.to_string());
    let app = Left::read().app.unwrap();
    assert_eq!((&*app.0, &*app.1), ("First steps", "sterenn-welcome"));
    let ended = ends(&host, &left);
    assert!(ended[0].more && ended[0].outcome == Some(Ok(())));
    assert_eq!(ended[0].done, "All there.");
}

/// Several programs for one button: one end, the one with the most to tell
#[test]
fn a_work_of_several_programs_ends_once() {
    let host = Host::new("after-close-several");
    works(&host, "[ \"$1\" != fails ]");
    let left =
        |what: &'static str, more| closed_during(&host, told("Install", step(more, runs(what))));
    let says = |all: &[Value]| {
        let ended = ends(&host, &together(all));
        assert_eq!(ended.len(), 1);
        match ended[0].outcome {
            Some(Err(_)) => "failed",
            Some(Ok(())) if ended[0].more => "not finished",
            _ => "done",
        }
    };
    assert_eq!(says(&[left("a", false), left("b", false)]), "done");
    assert_eq!(says(&[left("a", true), left("b", false)]), "not finished");
    assert_eq!(says(&[left("b", false), left("a", true)]), "not finished");
    assert_eq!(says(&[left("fails", false), left("a", true)]), "failed");
    assert_eq!(says(&[left("a", true), left("fails", false)]), "failed");
}

/// What ends first is told first, whatever was started before it
#[test]
fn an_end_waits_for_no_other() {
    let host = Host::new("after-close-order");
    works(&host, "");
    let slow = closed_during(&host, told("Slow", runs("slow")));
    let soon = closed_during(&host, told("Soon", runs("soon")));
    host.write("/soon", "");
    let mut order = Vec::new();
    each_end(&host, &together(&[slow, soon]), |ended| {
        order.push(ended.title);
        host.write("/slow", "");
    });
    assert_eq!(order, ["Soon", "Slow"]);
}

/// What has no name is not waited for, and leaves no file behind it
#[test]
fn what_has_no_name_leaves_nothing() {
    let host = Host::new("after-close-unnamed");
    let script = "readlink /proc/$$/fd/2 > \"$ROOT/errors\"\ntouch \"$ROOT/started\"\n\
                  while [ -d \"$ROOT\" ] && [ ! -e \"$ROOT/go\" ]; do sleep 0.01; done";
    host.program("works", script);
    let errors = || std::fs::read_to_string(host.path("/errors")).unwrap();
    assert_eq!(closed_during(&host, runs("it")), Value::Null);
    assert!(errors().starts_with("pipe:"), "{}", errors());
    let left = closed_during(&host, told("Clean up", runs("it")));
    assert!(errors().trim_end().ends_with(".log"), "{}", errors());
    assert_eq!(ends(&host, &left).len(), 1);
    host.write("/go", "");
}

/// One step did not work and the others go on: the end says it, however well
/// they end. The same button pressed again starts afresh
#[test]
fn a_step_that_failed_before_is_told() {
    let host = Host::new("after-close-failed");
    works(&host, "");
    let install = |fails: bool| {
        told("Install", async move {
            if fails {
                step_failed(&failure::known("No room.".to_owned()));
            }
            runs("it").await
        })
    };
    let left = closed_during(&host, install(true));
    let Some(Err(failure)) = &ends(&host, &left)[0].outcome else {
        panic!("{left}");
    };
    assert_eq!(failure.reason(), "No room.");
    let left = closed_during(&host, install(false));
    assert_eq!(ends(&host, &left)[0].outcome, Some(Ok(())));
}
