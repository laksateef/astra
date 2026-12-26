//! Memory and processor use of the application and all its processes, for the title bar.
//! Linux only; elsewhere the title bar shows a dash.

#[cfg(target_os = "linux")]
use serde_json::json;
use serde_json::Value;

/// Total processor time and moment of the previous reading.
#[derive(Default)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct Meter(std::sync::Mutex<Option<(f64, std::time::Instant)>>);

#[cfg(not(target_os = "linux"))]
impl Meter {
    pub fn read(&self) -> Result<Value, String> {
        Err("Only available on Linux".into())
    }
}

#[cfg(target_os = "linux")]
impl Meter {
    pub fn read(&self) -> Result<Value, String> {
        use std::fs;

        // Fields after the process name, which may itself contain spaces and parentheses.
        let stat = |pid: u32| -> Option<Vec<String>> {
            let text = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
            Some(text.rsplit_once(')')?.1.split_whitespace().map(String::from).collect())
        };
        let parents: Vec<(u32, u32)> = fs::read_dir("/proc")
            .map_err(|e| e.to_string())?
            .flatten()
            .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
            .filter_map(|pid| Some((pid, stat(pid)?.get(1)?.parse().ok()?)))
            .collect();
        let mut pids = vec![std::process::id()];
        let mut index = 0;
        while index < pids.len() {
            let parent = pids[index];
            pids.extend(parents.iter().filter(|(_, p)| *p == parent).map(|(pid, _)| *pid));
            index += 1;
        }

        let (mut pss_kb, mut rss_kb, mut ticks) = (0u64, 0u64, 0u64);
        let mut failed = Vec::new();
        for pid in &pids {
            let rollup = fs::read_to_string(format!("/proc/{pid}/smaps_rollup")).unwrap_or_default();
            let field = |name: &str| -> Option<u64> {
                rollup.lines().find_map(|line| line.strip_prefix(name)?.split_whitespace().next()?.parse().ok())
            };
            match (field("Pss:"), field("Rss:")) {
                (Some(pss), Some(rss)) => {
                    pss_kb += pss;
                    rss_kb += rss;
                }
                _ => failed.push(*pid),
            }
            if let Some(fields) = stat(*pid) {
                ticks += [11, 12].iter().filter_map(|i| fields.get(*i)?.parse::<u64>().ok()).sum::<u64>();
            }
        }

        // The kernel reports these times in hundredths of a second on every Linux platform.
        let (seconds, now) = (ticks as f64 / 100.0, std::time::Instant::now());
        let previous = self.0.lock().unwrap().replace((seconds, now));
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        // Share of the whole processor, like the Electron version.
        let cpu = previous.map_or(0.0, |(before, at)| {
            (seconds - before).max(0.0) / now.duration_since(at).as_secs_f64().max(0.001) / cores * 100.0
        });
        let pss_mb = pss_kb as f64 / 1024.0;
        Ok(json!({
            "cpuPercent": cpu, "workingSetMb": rss_kb as f64 / 1024.0,
            "footprintMb": pss_mb, "appProcessFootprintMb": pss_mb, "childProcessFootprintMb": 0,
            "footprintSource": "linux-pss", "footprintComplete": failed.is_empty(), "footprintFailedPids": failed,
            "footprintProcessCount": pids.len(), "footprintAppProcessCount": pids.len(),
            "footprintChildProcessCount": 0, "privateMemoryExcludingCallerMb": null,
            "mainProcessMemoryMb": null, "helperProcessesMemoryMb": null
        }))
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    #[test]
    fn measures_this_process() {
        let usage = super::Meter::default().read().unwrap();
        assert!(usage["footprintMb"].as_f64().unwrap() > 0.5);
        assert_eq!(usage["footprintComplete"], true);
    }
}
