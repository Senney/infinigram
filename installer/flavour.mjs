// The two kinds of build. A release is the real Infinigram, with today's names, so that installed copies of the Electron
// version update themselves to it. Anything else is a preview, which has names of its own everywhere and so leaves an
// installed Infinigram alone.

/** The names that a release (or a preview) goes by. */
export function flavour(release) {
  const name = release ? 'Infinigram' : 'Infinigram Rust preview';
  return {
    release,
    name,
    // The installer's and the disk image's file names start with these. Today's updater looks for the release's.
    setup: release ? 'Infinigram-Setup' : 'Infinigram-Rust-preview-Setup',
    dmg: release ? 'Infinigram' : 'Infinigram-Rust-preview',
    progid: release ? 'Infinigram.izd' : 'InfinigramRustPreview.izd',
    bundle: release ? 'app.infinigram' : 'app.infinigram.rustpreview',
    // Held by the window app while it runs: crates/desk/src/running/mutex.rs names the same.
    appMutex: release ? 'Local\\InfinigramRunning' : 'Local\\InfinigramRustPreviewRunning',
    // Held by an installer that updates, so that there is only one.
    updateMutex: release ? 'InfinigramUpdate' : 'InfinigramRustPreviewUpdate',
  };
}

/** Whether this is to be a release, as the Rust build decides it too. */
export const isRelease = (env = process.env) => env.INFINIGRAM_RELEASE === '1';
