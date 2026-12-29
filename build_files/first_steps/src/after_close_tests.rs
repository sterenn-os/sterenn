use super::*;
use crate::host::{Host, wait_for};

/// Runs `work` until its program has written that it started, and closes the
/// window then. What sterenn-notify is given to wait for
fn closed_during(host: &Host, work: impl Future<Output = Outcome>) -> Value {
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

/// A program that goes on writing once its window is closed, then `ends`
fn works(host: &Host, ends: &str) {
    let script = format!(
        "touch \"$ROOT/started\"\n\
         while [ -d \"$ROOT\" ] && [ ! -e \"$ROOT/go\" ]; do sleep 0.01; done\n{ends}"
    );
    host.program("works", &script);
}

/// The ends told for what was left
fn ends(host: &Host, left: &Value) -> Vec<Ended> {
    host.set_env(LEFT, &left.to_string());
    host.write("/go", "");
    let mut ends = Vec::new();
    each_end(|ended| ends.push(ended));
    std::fs::remove_file(host.path("/go")).unwrap();
    ends
}

#[test]
fn the_end_comes_after_the_window() {
    let host = Host::new("after-close");
    let run = || failure::run("works", Vec::new(), None);
    // Its messages go somewhere, and say why it did not work
    works(
        &host,
        "echo one >&2; echo 'No space left on device' >&2; exit 1",
    );
    let left = closed_during(&host, told("Clean up", run()));
    assert_eq!(
        (&left[0]["title"], &left[0]["more"]),
        (&json!("Clean up"), &json!(false))
    );
    let log = PathBuf::from(left[0]["log"].as_str().unwrap());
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
    // The password not given: nothing to tell
    works(&host, "echo 'Error: Request dismissed' >&2; exit 126");
    let left = closed_during(&host, told("Clean up", run()));
    assert!(ends(&host, &left)[0].outcome.is_none());
    // Other steps came after it, which nobody starts
    works(&host, "");
    let steps = async {
        step(true, run()).await;
        step(false, run()).await
    };
    let left = closed_during(&host, told("Install", steps));
    let ended = ends(&host, &left);
    assert!(ended[0].more && ended[0].outcome == Some(Ok(())));
    // Two for one button, one end
    let left = closed_during(&host, told("Install", run()));
    let again = closed_during(&host, told("Install", run()));
    assert_eq!(ends(&host, &json!([left[0], again[0]])).len(), 1);
    // What has no name is not waited for
    works(&host, "");
    assert_eq!(closed_during(&host, run()), Value::Null);
    host.write("/go", "");
}
