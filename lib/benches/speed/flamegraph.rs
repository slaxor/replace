//! Flame graphs for `--profile-time`.

use std::fs::{self, File};
use std::path::Path;

use criterion::profiler::Profiler;
use pprof::ProfilerGuard;

/// Samples a second. Not a round number, to not run in step with
/// something periodic.
const FREQUENCY: i32 = 997;

/// Writes `flamegraph.svg` to the folder of each benchmark.
#[derive(Default)]
pub struct Flamegraph(Option<ProfilerGuard<'static>>);

impl Profiler for Flamegraph {
    fn start_profiling(&mut self, _id: &str, _folder: &Path) {
        self.0 = Some(ProfilerGuard::new(FREQUENCY).expect("a timer"));
    }

    fn stop_profiling(&mut self, _id: &str, folder: &Path) {
        let guard = self.0.take().expect("a profile that was started");
        let report = guard.report().build().expect("a report");
        fs::create_dir_all(folder).expect("mkdir");
        let path = folder.join("flamegraph.svg");
        let file = File::create(&path).expect("a file");
        report.flamegraph(file).expect("a flame graph");
        println!("{}", path.display());
    }
}
