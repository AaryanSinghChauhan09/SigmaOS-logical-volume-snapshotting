#![forbid(unsafe_code)]
//! SigmaOS-logical-volume-snapshotting — LVM2 snapshot CLI.
//!
//! Commands:
//!   list [--snapshots]              — list LVs (or only snapshots)
//!   info <vg/lv>                    — show one LV
//!   create <vg/lv-origin> <snap> <size>   — lvcreate --snapshot
//!   remove <vg/lv-snap>             — lvremove
//!   activate <vg/lv> | deactivate <vg/lv> — lvchange -ay/-an

use std::process::ExitCode;

use logical_volume_snapshotting::{
    create_snapshot, find_volume, list_volumes, remove_snapshot, set_active,
};

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("sigmaos-lvs-snapshot: {msg}");
    ExitCode::FAILURE
}

const USAGE: &str = "usage: sigmaos-lvs-snapshot <command>\n\
         \n\
         commands:\n\
         \x20 list [--snapshots]\n\
         \x20 info <vg/lv>\n\
         \x20 create <vg/lv-origin> <snap-name> <size>\n\
         \x20 remove <vg/lv-snap>\n\
         \x20 activate <vg/lv>\n\
         \x20 deactivate <vg/lv>";

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

fn help() -> ! {
    println!("{USAGE}");
    std::process::exit(0);
}

fn print_lv(v: &logical_volume_snapshotting::LogicalVolume) {
    let kind = if v.is_snapshot() { "snap" } else { "lv  " };
    let usage = v
        .snap_percent
        .or(v.data_percent)
        .map(|p| format!("{p:.1}%"))
        .unwrap_or_else(|| "-".into());
    let origin = v.origin.as_deref().unwrap_or("-");
    println!(
        "{} {:<20} {:>10} {:>6} origin={}",
        kind,
        v.id(),
        v.size_human(),
        usage,
        origin
    );
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        help();
    }
    let Some((cmd, rest)) = args.split_first() else {
        usage();
    };
    // `create` works without a prior listing; everything else needs vols.
    let needs_list = !matches!(cmd.as_str(), "create" | "--help" | "-h");
    let vols = if needs_list {
        match list_volumes() {
            Ok(v) => Some(v),
            Err(e) => return fail(format!("lvs failed: {e}")),
        }
    } else {
        None
    };
    let vols = vols.as_deref().unwrap_or(&[]);
    match cmd.as_str() {
        "list" => {
            let snaps_only = rest.iter().any(|a| a == "--snapshots");
            let mut n = 0;
            for v in vols {
                if snaps_only && !v.is_snapshot() {
                    continue;
                }
                print_lv(v);
                n += 1;
            }
            if n == 0 {
                println!("no logical volumes found");
            }
            ExitCode::SUCCESS
        }
        "info" => {
            let Some(id) = rest.first() else {
                return fail("usage: info <vg/lv>");
            };
            match find_volume(vols, id) {
                Some(v) => {
                    print_lv(v);
                    println!("attrs: {}", v.attrs);
                    ExitCode::SUCCESS
                }
                None => fail(format!("no such LV: {id}")),
            }
        }
        "create" => {
            let (Some(origin), Some(snap), Some(size)) = (rest.first(), rest.get(1), rest.get(2))
            else {
                return fail("usage: create <vg/lv-origin> <snap-name> <size>");
            };
            // Snap name lands in the same VG as the origin.
            let vg = origin.split('/').next().unwrap_or("");
            match create_snapshot(origin, snap, size) {
                Ok(()) => {
                    println!("created snapshot {vg}/{snap} of {origin}");
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        "remove" => {
            let Some(id) = rest.first() else {
                return fail("usage: remove <vg/lv-snap>");
            };
            match find_volume(vols, id) {
                Some(v) if v.is_snapshot() => match remove_snapshot(id) {
                    Ok(()) => {
                        println!("removed snapshot {id}");
                        ExitCode::SUCCESS
                    }
                    Err(e) => fail(e),
                },
                Some(_) => fail(format!("{id} is not a snapshot — refusing")),
                None => fail(format!("no such LV: {id}")),
            }
        }
        "activate" | "deactivate" => {
            let Some(id) = rest.first() else {
                return fail(format!("usage: {cmd} <vg/lv>"));
            };
            match find_volume(vols, id) {
                Some(_) => match set_active(id, cmd == "activate") {
                    Ok(()) => {
                        println!("{cmd} {id}");
                        ExitCode::SUCCESS
                    }
                    Err(e) => fail(e),
                },
                None => fail(format!("no such LV: {id}")),
            }
        }
        _ => usage(),
    }
}
