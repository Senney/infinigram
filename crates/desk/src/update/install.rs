//! Putting the new version in place, as the app closes.

use super::updater;
use std::ffi::OsString;

use super::updater::Updater;
use super::{Launch, Phase, Platform};

/// Waits until the app is closed, then swaps the two. If the new one cannot be put in place, the old one goes back.
/// Its arguments are the app's process id, the app, the new app, a place for the old one, and "1" to open it again.
pub const SWAP: &str = r#"
while kill -0 "$1" 2>/dev/null; do sleep 0.2; done
rm -rf "$4"
if mv "$2" "$4"; then
  if mv "$3" "$2"; then rm -rf "$4"; else rm -rf "$2"; mv "$4" "$2"; fi
fi
if [ "$5" = 1 ]; then open "$2"; fi
"#;

impl Updater {
    /// Call when the app is about to end.
    pub fn install(&self) {
        if self.status().phase != Phase::Ready {
            return;
        }
        let setup = &self.0.setup;
        let (ready, restarting) = {
            let mut state = updater::lock(&self.0.state);
            if state.shutting_down {
                return;
            }
            let Some(ready) = state.saved.ready.as_mut() else {
                return;
            };
            ready.tries += 1;
            let ready = ready.clone();
            // Without a count, an update that never works would be tried forever.
            if self.keep(&state.saved).is_err() {
                return;
            }
            (ready, state.restarting)
        };
        let folder = self.folder();
        let launch = if setup.platform == Platform::Windows {
            // The installer wants its folder last and without quotes, even when it has spaces.
            let mut args: Vec<OsString> = vec!["/S".into(), "/UPDATE".into()];
            if restarting {
                args.push("/RELAUNCH".into());
            }
            let mut to = OsString::from("/D=");
            to.push(setup.home());
            args.push(to);
            Launch {
                program: ready.path,
                args,
                cwd: folder,
                verbatim: true,
            }
        } else {
            let old = folder.join("old.app");
            let args = vec![
                "-c".into(),
                SWAP.into(),
                "sh".into(),
                setup.pid.to_string().into(),
                setup.home().into(),
                ready.path.into(),
                old.into(),
                if restarting { "1" } else { "0" }.into(),
            ];
            Launch {
                program: "/bin/sh".into(),
                args,
                cwd: folder,
                verbatim: false,
            }
        };
        if let Err(why) = self.0.system.start(&launch) {
            updater::lock(&self.0.state).error = Some(why.to_string());
        }
    }
}
