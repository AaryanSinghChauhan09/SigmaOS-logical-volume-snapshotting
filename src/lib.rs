#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-logical-volume-snapshotting: LVM2 snapshot management.
//!
//! Real implementation over the `lvs`/`lvcreate`/`lvremove`/`lvchange`
//! toolchain: enumerate logical volumes, create thin COW snapshots of an
//! origin LV, remove them, and activate/deactivate. Snapshot usage comes
//! from `lvs` `snap_percent`/`data_percent` fields, not estimates.
//!
//! Binaries are env-overridable: `SIGMAOS_LVS`, `SIGMAOS_LVCREATE`,
//! `SIGMAOS_LVREMOVE`, `SIGMAOS_LVCHANGE`.

use std::io;
use std::process::{Command, Stdio};

/// One row of `lvs` output.
#[derive(Debug, Clone, PartialEq)]
pub struct LogicalVolume {
    /// Volume group name.
    pub vg: String,
    /// Logical volume name.
    pub lv: String,
    /// Size in bytes (from `--units b --nosuffix`).
    pub size_bytes: u64,
    /// `lv_attr` string, e.g. `-wi-a-----`; snapshot LVs carry `s`.
    pub attrs: String,
    /// Data usage percent (empty when not reported).
    pub data_percent: Option<f64>,
    /// Snapshot usage percent for snap LVs.
    pub snap_percent: Option<f64>,
    /// Origin LV for snapshots (`vg/lv` form or empty).
    pub origin: Option<String>,
}

impl LogicalVolume {
    /// `vg/lv` identifier.
    pub fn id(&self) -> String {
        format!("{}/{}", self.vg, self.lv)
    }

    /// Whether this LV is a snapshot: `lv_attr` state char is `s`, or an
    /// origin is recorded.
    pub fn is_snapshot(&self) -> bool {
        self.attrs.chars().nth(4) == Some('s') || self.origin.is_some()
    }

    /// Human size.
    pub fn size_human(&self) -> String {
        const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
        let mut v = self.size_bytes as f64;
        let mut u = 0;
        while v >= 1024.0 && u < UNITS.len() - 1 {
            v /= 1024.0;
            u += 1;
        }
        format!("{v:.1}{}", UNITS[u])
    }
}

fn tool(env: &str, default: &str) -> String {
    std::env::var(env)
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| default.to_string())
}

fn run(args: &[String]) -> io::Result<std::process::Output> {
    let prog = args[0].clone();
    Command::new(prog)
        .args(&args[1..])
        .stdin(Stdio::null())
        .output()
}

/// Parse `lvs -o lv_name,vg_name,lv_size,lv_attr,data_percent,snap_percent,origin
/// --units b --nosuffix` output. Columns are whitespace-separated; LV/VG
/// names cannot contain spaces so `split_whitespace` is safe. `-` fields
/// (lvm's empty marker) become `None`.
pub fn parse_lvs(out: &str) -> Vec<LogicalVolume> {
    let mut vols = Vec::new();
    for line in out.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with("WARNING") {
            continue;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 4 {
            continue;
        }
        let pct = |s: &str| {
            if s == "-" || s.is_empty() {
                None
            } else {
                s.trim_end_matches('%').parse::<f64>().ok()
            }
        };
        vols.push(LogicalVolume {
            lv: f[0].to_string(),
            vg: f[1].to_string(),
            size_bytes: f[2].parse::<u64>().unwrap_or(0),
            attrs: f[3].to_string(),
            data_percent: f.get(4).and_then(|s| pct(s)),
            snap_percent: f.get(5).and_then(|s| pct(s)),
            origin: f.get(6).and_then(|s| {
                if *s == "-" || s.is_empty() {
                    None
                } else {
                    Some((*s).to_string())
                }
            }),
        });
    }
    vols
}

/// Enumerate all logical volumes.
pub fn list_volumes() -> io::Result<Vec<LogicalVolume>> {
    let lvs = tool("SIGMAOS_LVS", "lvs");
    let out = run(&[
        lvs,
        "-o".into(),
        "lv_name,vg_name,lv_size,lv_attr,data_percent,snap_percent,origin".into(),
        "--units".into(),
        "b".into(),
        "--nosuffix".into(),
        "--noheadings".into(),
    ])?;
    if !out.status.success() {
        return Err(io::Error::other(format!(
            "lvs failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(parse_lvs(&String::from_utf8_lossy(&out.stdout)))
}

/// Find one LV by `vg/lv` id.
pub fn find_volume<'a>(vols: &'a [LogicalVolume], id: &str) -> Option<&'a LogicalVolume> {
    vols.iter().find(|v| v.id() == id)
}

/// Create a snapshot of `origin` (`vg/lv`) named `snap` with size spec
/// like `1G`, `10%ORIGIN`, or `-l 100` extents passed verbatim as `size`.
pub fn create_snapshot(origin: &str, snap: &str, size: &str) -> io::Result<()> {
    if !valid_lv_component(snap) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("invalid snapshot name {snap:?}"),
        ));
    }
    let lvcreate = tool("SIGMAOS_LVCREATE", "lvcreate");
    let out = run(&[
        lvcreate,
        "--snapshot".into(),
        "--name".into(),
        snap.to_string(),
        "--size".into(),
        size.to_string(),
        origin.to_string(),
    ])?;
    if out.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "lvcreate failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )))
    }
}

/// Remove a snapshot LV by `vg/lv` id.
pub fn remove_snapshot(id: &str) -> io::Result<()> {
    let lvremove = tool("SIGMAOS_LVREMOVE", "lvremove");
    let out = run(&[lvremove, "--force".into(), id.to_string()])?;
    if out.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "lvremove failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )))
    }
}

/// Activate (`true`) or deactivate an LV.
pub fn set_active(id: &str, active: bool) -> io::Result<()> {
    let lvchange = tool("SIGMAOS_LVCHANGE", "lvchange");
    let flag = if active { "-ay" } else { "-an" };
    let out = run(&[lvchange, flag.into(), id.to_string()])?;
    if out.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "lvchange failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )))
    }
}

/// LVM names: alnum plus `+_.-`, must start alnum.
fn valid_lv_component(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 127
        && name
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '_' | '.' | '-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_lvs_real_shape() {
        let out = "  root    ubuntu-vg  53687091200 -wi-ao----     4.20         -             -\n\
                     snap1   ubuntu-vg   4294967296 -wi-s-----         -       12.50      ubuntu-vg/root\n\
                     WARNING: Running as a non-root user.\n";
        let vols = parse_lvs(out);
        assert_eq!(vols.len(), 2);
        assert_eq!(vols[0].id(), "ubuntu-vg/root");
        assert!(!vols[0].is_snapshot());
        assert_eq!(vols[0].data_percent, Some(4.2));
        assert!(vols[1].is_snapshot());
        assert_eq!(vols[1].snap_percent, Some(12.5));
        assert_eq!(vols[1].origin.as_deref(), Some("ubuntu-vg/root"));
    }

    #[test]
    fn snapshot_create_invokes_lvcreate() {
        let dir = std::env::temp_dir().join(format!("siglvm-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("args.log");
        for (env, name) in [("SIGMAOS_LVCREATE", "lvcreate"), ("SIGMAOS_LVS", "lvs")] {
            let stub = dir.join(name);
            std::fs::write(
                &stub,
                format!("#!/bin/sh\necho \"$@\" >> {}\nexit 0\n", log.display()),
            )
            .unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            std::env::set_var(env, &stub);
        }
        create_snapshot("vg0/root", "snap1", "1G").unwrap();
        let args = std::fs::read_to_string(&log).unwrap();
        assert!(args.contains("--snapshot"));
        assert!(args.contains("snap1"));
        assert!(args.contains("vg0/root"));
        std::env::remove_var("SIGMAOS_LVCREATE");
        std::env::remove_var("SIGMAOS_LVS");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_bad_snapshot_name() {
        assert!(create_snapshot("vg0/root", "bad name", "1G").is_err());
        assert!(create_snapshot("vg0/root", "../evil", "1G").is_err());
    }
}
