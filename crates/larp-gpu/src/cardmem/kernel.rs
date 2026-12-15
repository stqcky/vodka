//! The card's memory as the Linux kernel counts it for this process, under
//! Wine: where the driver's memory lies (the card's or the PC's) and how
//! much of what was asked of the card was moved out of it.
//!
//! The system's count (`figures`) is what the driver asked for, wherever
//! the kernel keeps it. When the card is full, the kernel moves memory to
//! the PC's and the card reads it from there, which is slow, and only the
//! kernel's count shows that. It is read from `/proc/<pid>/fdinfo` (drive
//! Z: under Wine): one entry per open file, the card's with `drm-driver`
//! and a `drm-client-id`; a client opened by more than one file is counted
//! once. Not `/proc/self`: under Wine the wine server opens files for the
//! processes it serves, so `self` there is the server ([`own_fdinfo`]).

use std::collections::BTreeMap;

/// The memory counts of one fdinfo entry of a card: its client id and each
/// count of memory (a key naming vram, gtt or cpu memory) in bytes.
fn parse(text: &str) -> Option<(String, Vec<(String, u64)>)> {
    let mut driver = false;
    let mut client = None;
    let mut counts = Vec::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        match key {
            "drm-driver" => driver = true,
            "drm-client-id" => client = Some(value.to_owned()),
            _ if key.contains("vram")
                || key.contains("gtt")
                || (key.contains("cpu") && key.contains("memory")) =>
            {
                let mut words = value.split_whitespace();
                let Some(n) = words.next().and_then(|n| n.parse::<u64>().ok()) else {
                    continue;
                };
                let scale = match words.next() {
                    Some("KiB") => 1 << 10,
                    Some("MiB") => 1 << 20,
                    Some("GiB") => 1 << 30,
                    None => 1,
                    Some(_) => continue,
                };
                counts.push((key.to_owned(), n * scale));
            }
            _ => {}
        }
    }
    (driver && !counts.is_empty()).then(|| (client.unwrap_or_default(), counts))
}

/// Sums each count over the clients in `entries`, each client once.
fn total<'a>(entries: impl IntoIterator<Item = &'a str>) -> BTreeMap<String, u64> {
    let mut seen = std::collections::HashSet::new();
    let mut sums = BTreeMap::new();
    for (client, counts) in entries.into_iter().filter_map(parse) {
        if !seen.insert(client) {
            continue;
        }
        for (key, bytes) in counts {
            *sums.entry(key).or_insert(0) += bytes;
        }
    }
    sums
}

/// Logs the counts from a thread of its own (reading a few hundred files
/// through Wine takes milliseconds), one at a time.
pub(super) fn log() {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Relaxed) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("larp card memory".into())
        .spawn(|| {
            match line() {
                Ok(kernel) => tracing::info!(kernel = %kernel, "card memory, as the kernel counts it (MB)"),
                Err(why) => {
                    static SAID: AtomicBool = AtomicBool::new(false);
                    if !SAID.swap(true, Relaxed) {
                        tracing::info!(why = %why, "card memory, as the kernel counts it: nothing read (said once)");
                    }
                }
            }
            BUSY.store(false, Relaxed);
        });
    if spawned.is_err() {
        BUSY.store(false, Relaxed);
    }
}

/// "key MB, key MB" for the log, or why nothing is read (not under Wine
/// on Linux, or no card's entry).
fn line() -> Result<String, String> {
    let texts = own_fdinfo()?;
    let sums = total(texts.iter().map(String::as_str));
    if sums.is_empty() {
        let drm = texts.iter().filter(|t| t.contains("drm-driver")).count();
        return Err(format!(
            "{} entries read, {drm} of a card, none with a memory count",
            texts.len()
        ));
    }
    Ok(sums
        .iter()
        .map(|(k, v)| format!("{k} {}", v >> 20))
        .collect::<Vec<_>>()
        .join(", "))
}

/// The fdinfo entries of each file open in process `pid`.
fn fdinfo_of(pid: u32) -> Result<Vec<String>, String> {
    let path = format!(r"Z:\proc\{pid}\fdinfo");
    let dir = std::fs::read_dir(&path).map_err(|e| format!("{path}: {e}"))?;
    Ok(dir.flatten().filter_map(|e| std::fs::read_to_string(e.path()).ok()).collect())
}

/// Whether a `/proc/<pid>/cmdline` starts with a path to the file `name`,
/// in any case: Wine puts a Windows program's path first, with `/` or `\`.
fn runs(cmdline: &[u8], name: &str) -> bool {
    let first = cmdline.split(|&b| b == 0).next().unwrap_or_default();
    let first = String::from_utf8_lossy(first);
    first.rsplit(['/', '\\']).next().is_some_and(|file| file.eq_ignore_ascii_case(name))
}

/// This process's id under Linux, once [`own_fdinfo`] found it.
static OWN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// This process's fdinfo entries. Under Wine `/proc/self` names the wine
/// server, which opens files for the processes it serves, so this process
/// is looked for among those whose command line starts with this
/// executable: the one, or the one of them with a card open. Once found it
/// is kept.
fn own_fdinfo() -> Result<Vec<String>, String> {
    use std::sync::atomic::Ordering::Relaxed;
    let known = OWN.load(Relaxed);
    if known != 0 {
        return fdinfo_of(known);
    }
    let exe = std::env::current_exe().map_err(|e| format!("this executable's path: {e}"))?;
    let name = exe.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let procs = std::fs::read_dir(r"Z:\proc").map_err(|e| format!("Z:\\proc: {e}"))?;
    let mut ours: Vec<(u32, Vec<String>)> = procs
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
        .filter(|&pid| std::fs::read(format!(r"Z:\proc\{pid}\cmdline")).is_ok_and(|c| runs(&c, &name)))
        .filter_map(|pid| Some((pid, fdinfo_of(pid).ok()?)))
        .collect();
    if ours.len() > 1 {
        ours.retain(|(_, texts)| texts.iter().any(|t| t.contains("drm-driver")));
    }
    match ours.len() {
        1 => {
            let (pid, texts) = ours.pop().unwrap_or_default();
            OWN.store(pid, Relaxed);
            Ok(texts)
        }
        0 => Err(format!("no process found running {name}")),
        n => Err(format!("{n} processes run {name} with a card open")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENTRY: &str = "pos:\t0\nflags:\t02100002\nmnt_id:\t26\ndrm-driver:\tamdgpu\ndrm-client-id:\t71\n\
        drm-pdev:\t0000:03:00.0\npasid:\t32770\ndrm-memory-vram:\t16252928 KiB\ndrm-memory-gtt: \t2097152 KiB\n\
        drm-memory-cpu:\t0 KiB\namd-evicted-vram:\t1048576 KiB\ndrm-engine-gfx:\t123 ns\n";

    #[test]
    fn a_card_counted_once_per_client() {
        let other = "pos:\t0\nflags:\t02\n";
        let sums = total([ENTRY, ENTRY, other]);
        assert_eq!(sums["drm-memory-vram"], 16252928 << 10);
        assert_eq!(sums["drm-memory-gtt"], 2 << 30);
        assert_eq!(sums["amd-evicted-vram"], 1 << 30);
        assert_eq!(sums["drm-memory-cpu"], 0);
        assert!(!sums.contains_key("drm-engine-gfx"));
    }

    #[test]
    fn newer_kernels_counts_are_read_too() {
        let entry = "drm-driver:\tamdgpu\ndrm-client-id:\t5\ndrm-total-vram:\t3 GiB\ndrm-resident-vram:\t2 GiB\n\
            drm-total-gtt:\t512 MiB\n";
        let sums = total([entry]);
        assert_eq!(sums["drm-resident-vram"], 2 << 30);
        assert_eq!(sums["drm-total-gtt"], 512 << 20);
    }

    #[test]
    fn a_command_line_is_matched_by_its_first_word_only() {
        let name = "vodka.exe";
        assert!(runs(b"/home/me/vodka/VODKA.exe\0--console\0", name));
        assert!(runs(b"Z:\\games\\vodka.exe\0", name));
        assert!(runs(b"vodka.exe", name));
        assert!(!runs(b"bash\0-c\0wine /home/me/vodka.exe\0", name));
        assert!(!runs(b"/usr/bin/wineserver\0", name));
        assert!(!runs(b"/home/me/not-vodka.exe\0", name));
        assert!(!runs(b"", name));
    }

    #[test]
    fn the_open_files_are_listed_and_read_under_wine() {
        if std::fs::metadata(r"Z:\proc\self").is_err() {
            return;
        }
        // Under Wine `self` is the server; this test's process is found.
        let texts = own_fdinfo().expect("this process under Z:\\proc");
        let pid = OWN.load(std::sync::atomic::Ordering::Relaxed);
        let comm = std::fs::read_to_string(format!(r"Z:\proc\{pid}\comm")).unwrap_or_default();
        assert_ne!(comm.trim(), "wineserver", "pid {pid}");
        assert!(
            texts.iter().any(|t| t.contains("flags:")),
            "{} entries",
            texts.len()
        );
        // No card here: nothing to log.
        eprintln!("{:?}", line());
    }
}
