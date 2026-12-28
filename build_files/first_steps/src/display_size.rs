// "Display: Normal | Large", on the tour's welcome page (tour_view.rs) and
// in Tools' "Make it yours" (more_views.rs). Large makes the text, the
// pointer and the windows bigger at once: the scale of the main screen goes
// up one step of COSMIC Settings' Displays (25%), the other screens' in
// proportion, and their positions too, so that they still touch. Normal
// takes it back. Applied with cosmic-randr, which COSMIC keeps like a change
// made in Settings.
//
// The factor applied is kept (~/.local/state/sterenn/display-large), so that
// Large shows as on later, and Normal undoes that and nothing else. Large is
// offered only when the screens stay big enough for the windows (the tour's
// is 720 high, plus the panel): at least 1024 x 800 points.

use crate::host;
use std::io::Write;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Mutex;

/// One step of COSMIC Settings' scales
const STEP: f64 = 0.25;
/// The smallest screen Large leaves, in points (logical pixels)
const MIN_WIDTH: f64 = 1024.0;
const MIN_HEIGHT: f64 = 800.0;

/// The screens, as `cosmic-randr list --kdl` gives them
pub struct Screens {
    kdl: String,
    outputs: Vec<Output>,
}

#[derive(Debug, PartialEq)]
struct Output {
    enabled: bool,
    x: i32,
    y: i32,
    scale: f64,
    /// The current mode, turned like the screen, in pixels
    width: f64,
    height: f64,
}

/// What the page shows: Some(true) when Large is on, Some(false) when it
/// can be turned on, None when the screens are too small for it (or
/// cosmic-randr does not answer: not a COSMIC session)
pub fn state() -> Option<bool> {
    if large().is_some() {
        return Some(true);
    }
    factor(&read()?).map(|_| false)
}

/// Large (true) or Normal, one after the other (a double click asks twice)
pub fn set(on: bool) -> Result<(), String> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|error| error.into_inner());
    // Already so (a second press on the choice picked): one more step
    // would be one Normal does not take back
    if on == large().is_some() {
        return Ok(());
    }
    let screens = read().ok_or("cosmic-randr list: no screens")?;
    let path = state_path().ok_or("no home folder")?;
    if on {
        let factor = factor(&screens).ok_or("the screens are too small")?;
        apply(&screens, factor)?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        crate::system::write_whole(&path, format!("{factor}\n")).map_err(|e| e.to_string())
    } else {
        apply(&screens, 1.0 / large().unwrap_or(1.0))?;
        match std::fs::remove_file(&path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.to_string()),
            _ => Ok(()),
        }
    }
}

/// `--display large|normal` (Tools), without the window: Some(exit code)
/// when the option is given. The image's tests set it so in a real session.
pub fn command_line(args: &[String]) -> Option<i32> {
    let at = args.iter().position(|arg| arg == "--display")?;
    let done = match args.get(at + 1).map(String::as_str) {
        Some("large") => set(true),
        Some("normal") => set(false),
        _ => Err("Usage: --display large | normal".to_owned()),
    };
    Some(match done {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("{error}");
            1
        }
    })
}

fn state_path() -> Option<PathBuf> {
    let dir = host::env("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| host::env("HOME").map(|home| PathBuf::from(home).join(".local/state")))?;
    Some(dir.join("sterenn/display-large"))
}

/// The factor Large applied, if it is on
fn large() -> Option<f64> {
    let text = std::fs::read_to_string(state_path()?).ok()?;
    text.trim()
        .parse()
        .ok()
        .filter(|f: &f64| *f > 1.0 && *f < 4.0)
}

fn read() -> Option<Screens> {
    let output = host::program("cosmic-randr")
        .args(["list", "--kdl"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let kdl = String::from_utf8(output.stdout).ok()?;
    let outputs = parse(&kdl);
    (!outputs.is_empty()).then_some(Screens { kdl, outputs })
}

/// The screens of a listing: position, scale and current mode of each
fn parse(kdl: &str) -> Vec<Output> {
    let mut outputs: Vec<Output> = Vec::new();
    let mut turned = false;
    for line in kdl.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.as_slice() {
            ["output", .., "{"] => {
                turned = false;
                outputs.push(Output {
                    enabled: line.contains("enabled=#true"),
                    x: 0,
                    y: 0,
                    scale: 1.0,
                    width: 0.0,
                    height: 0.0,
                });
            }
            ["position", x, y] => {
                if let (Some(output), Ok(x), Ok(y)) = (outputs.last_mut(), x.parse(), y.parse()) {
                    (output.x, output.y) = (x, y);
                }
            }
            ["scale", scale] => {
                if let (Some(output), Ok(scale)) = (outputs.last_mut(), scale.parse()) {
                    output.scale = scale;
                }
            }
            // A quarter turn either way: the width is the mode's height
            ["transform", transform] => {
                turned = transform.contains("90") || transform.contains("270");
            }
            ["mode", width, height, _, flags @ ..] if flags.contains(&"current=#true") => {
                if let (Some(output), Ok(w), Ok(h)) = (
                    outputs.last_mut(),
                    width.parse::<f64>(),
                    height.parse::<f64>(),
                ) {
                    (output.width, output.height) = if turned { (h, w) } else { (w, h) };
                }
            }
            _ => {}
        }
    }
    outputs
}

/// The factor that takes the main screen (the one at the top left) one
/// step up, if every screen stays big enough with it
fn factor(screens: &Screens) -> Option<f64> {
    let enabled = || {
        screens
            .outputs
            .iter()
            .filter(|o| o.enabled && o.width > 0.0)
    };
    let main = enabled().min_by_key(|o| (o.x, o.y))?;
    let factor = (main.scale + STEP) / main.scale;
    enabled()
        .all(|o| {
            let scale = o.scale * factor;
            o.width / scale >= MIN_WIDTH && o.height / scale >= MIN_HEIGHT
        })
        .then_some(factor)
}

/// The listing with every screen's scale times the factor and its position
/// divided by it (the screens keep touching), the rest as it was
fn scaled(kdl: &str, factor: f64) -> String {
    let mut out = String::with_capacity(kdl.len());
    let mut enabled = false;
    for line in kdl.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let indent = &line[..line.len() - line.trim_start().len()];
        match words.as_slice() {
            ["output", .., "{"] => {
                enabled = line.contains("enabled=#true");
                out.push_str(line);
            }
            ["position", x, y] if enabled => match (x.parse::<f64>(), y.parse::<f64>()) {
                (Ok(x), Ok(y)) => out.push_str(&format!(
                    "{indent}position {} {}",
                    (x / factor).round(),
                    (y / factor).round()
                )),
                _ => out.push_str(line),
            },
            ["scale", scale] if enabled => match scale.parse::<f64>() {
                // (COSMIC's scales are 1/120 steps)
                Ok(scale) => out.push_str(&format!(
                    "{indent}scale {:.4}",
                    (scale * factor * 120.0).round() / 120.0
                )),
                Err(_) => out.push_str(line),
            },
            _ => out.push_str(line),
        }
        out.push('\n');
    }
    out
}

fn apply(screens: &Screens, factor: f64) -> Result<(), String> {
    let mut child = host::program("cosmic-randr")
        .arg("kdl")
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cosmic-randr: {e}"))?;
    let sent = child
        .stdin
        .take()
        .ok_or("cosmic-randr: no input")?
        .write_all(scaled(&screens.kdl, factor).as_bytes());
    let output = child
        .wait_with_output()
        .map_err(|e| format!("cosmic-randr: {e}"))?;
    if !output.status.success() {
        // Why it refused, also when it ended before it read everything
        return Err(format!(
            "cosmic-randr kdl: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    sent.map_err(|e| format!("cosmic-randr: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two screens side by side, as cosmic-randr lists them (cli/src/main.rs,
    /// list_kdl), and one turned off
    const KDL: &str = r#"output "eDP-1" enabled=#true {
  description make="BOE" model="0x0BCA"
  physical 309 174
  position 0 0
  scale 1.00
  adaptive_sync_support #false
  adaptive_sync #false
  modes {
    mode 1920 1080 60008 current=#true preferred=#true
    mode 1680 1050 59954
  }
}
output "DP-1" enabled=#true {
  description make="Dell Inc." model="DELL U2720Q"
  physical 597 336
  position 1920 0
  scale 1.50
  transform "normal"
  serial_number "ABC\"123"
  modes {
    mode 3840 2160 59997 current=#true
  }
}
output "HDMI-A-1" enabled=#false {
  description model="TV"
  physical 0 0
  position 0 0
  scale 2.00
  modes {
    mode 1280 720 60000
  }
}
"#;

    fn screens(kdl: &str) -> Screens {
        Screens {
            kdl: kdl.to_owned(),
            outputs: parse(kdl),
        }
    }

    #[test]
    fn screens_of_a_listing() {
        let outputs = parse(KDL);
        assert_eq!(outputs.len(), 3);
        assert_eq!(
            outputs[1],
            Output {
                enabled: true,
                x: 1920,
                y: 0,
                scale: 1.5,
                width: 3840.0,
                height: 2160.0
            }
        );
        assert!(!outputs[2].enabled);
        // A screen turned a quarter
        let turned = KDL.replace("transform \"normal\"", "transform \"rotate90\"");
        assert_eq!(
            (parse(&turned)[1].width, parse(&turned)[1].height),
            (2160.0, 3840.0)
        );
    }

    #[test]
    fn one_step_for_the_main_screen() {
        // 1920 x 1080 at 100%: 125%, 1536 x 864 points
        assert_eq!(factor(&screens(KDL)), Some(1.25));
        // 1366 x 768: too small for Large
        let small = KDL.replace(
            "mode 1920 1080 60008 current",
            "mode 1366 768 60008 current",
        );
        assert_eq!(factor(&screens(&small)), None);
        // 1600 x 900 too (720 points high)
        let laptop = KDL.replace(
            "mode 1920 1080 60008 current",
            "mode 1600 900 60008 current",
        );
        assert_eq!(factor(&screens(&laptop)), None);
        // Nothing turned on: nothing to make larger
        assert_eq!(factor(&screens("")), None);
    }

    /// cosmic-randr: lists the host's screens.kdl, and applies a listing
    /// (kept in applied.kdl too)
    const RANDR: &str = r#"case "$1" in
  list) cat "$ROOT/screens.kdl" ;;
  kdl) cat > "$ROOT/applied.kdl" && cp "$ROOT/applied.kdl" "$ROOT/screens.kdl" ;;
esac"#;

    #[test]
    fn large_then_normal_again() {
        let host = host::Host::new("display");
        host.set_env("HOME", &host.path("/home/lea").to_string_lossy());
        host.write("/screens.kdl", KDL);
        host.program("cosmic-randr", RANDR);
        let applied = || parse(&std::fs::read_to_string(host.path("/applied.kdl")).unwrap());
        let kept = "/home/lea/.local/state/sterenn/display-large";
        assert_eq!(state(), Some(false));
        set(true).unwrap();
        assert_eq!(applied()[0].scale, 1.25);
        assert_eq!(std::fs::read_to_string(host.path(kept)).unwrap(), "1.25\n");
        assert_eq!(state(), Some(true));
        // On already: nothing to do
        let calls = host.calls().len();
        assert_eq!(command_line(&["--display".into(), "large".into()]), Some(0));
        assert_eq!(host.calls().len(), calls);
        // Normal undoes what Large did
        set(false).unwrap();
        assert_eq!(applied(), parse(KDL));
        assert!(!host.exists(kept));
        assert_eq!(state(), Some(false));
        // Screens too small for it
        let small = KDL.replace(
            "mode 1920 1080 60008 current",
            "mode 1366 768 60008 current",
        );
        host.write("/screens.kdl", &small);
        assert_eq!(state(), None);
        assert_eq!(set(true), Err("the screens are too small".into()));
        // Refused by cosmic-randr: nothing kept
        host.write("/screens.kdl", KDL);
        host.program(
            "cosmic-randr",
            r#"[ "$1" = list ] && exec cat "$ROOT/screens.kdl"
echo 'No such output' >&2; exit 1"#,
        );
        assert_eq!(set(true), Err("cosmic-randr kdl: No such output".into()));
        assert!(!host.exists(kept));
        // Not a COSMIC session
        host.program("cosmic-randr", "exit 1");
        assert_eq!(state(), None);
        assert_eq!(set(true), Err("cosmic-randr list: no screens".into()));
        assert_eq!(command_line(&["--display".into(), "large".into()]), Some(1));
        assert_eq!(command_line(&["--display".into(), "huge".into()]), Some(1));
        assert_eq!(command_line(&["--other".into()]), None);
    }

    #[test]
    fn scales_up_and_back() {
        let large = scaled(KDL, 1.25);
        let outputs = parse(&large);
        assert_eq!((outputs[0].scale, outputs[0].x), (1.25, 0));
        // The other screen in proportion, still touching the first: 1920
        // points at 100% were 1536 at 125%
        assert_eq!((outputs[1].scale, outputs[1].x), (1.875, 1536));
        // The screen turned off, and every other line, as they were
        assert_eq!(outputs[2], parse(KDL)[2]);
        assert!(large.contains("  serial_number \"ABC\\\"123\"\n"));
        assert!(large.contains("    mode 1920 1080 60008 current=#true preferred=#true\n"));
        assert_eq!(large.lines().count(), KDL.lines().count());
        // Normal: the listing as it was
        assert_eq!(parse(&scaled(&large, 1.0 / 1.25)), parse(KDL));
    }
}
