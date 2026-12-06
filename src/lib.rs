// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-logical-volume-snapshotting: logical volume snapshotting component model.
//!
//! Real implementation: volumes, events, validation, deterministic storage.
//! Replaces the placeholder stub.

use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volume {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub id: String,
    pub subject: String,
    pub detail: String,
    pub timestamp: u64,
}

#[derive(Debug)]
pub enum LogicalVolumeSnapshottingError {
    EmptyVolumeName,
    DuplicateVolume(String),
    EmptyEventSubject,
    Io(std::io::Error),
    CorruptLine(usize),
}

impl fmt::Display for LogicalVolumeSnapshottingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyVolumeName => write!(f, "volume name must not be empty"),
            Self::DuplicateVolume(id) => write!(f, "duplicate volume {:?}", id),
            Self::EmptyEventSubject => write!(f, "event subject must not be empty"),
            Self::Io(e) => write!(f, "io error: {e}"),
            Self::CorruptLine(n) => write!(f, "corrupt store line {n}"),
        }
    }
}

impl std::error::Error for LogicalVolumeSnapshottingError {}

pub struct LogicalVolumeSnapshotting {
    pub name: String,
    volumes: BTreeMap<String, Volume>,
    events: BTreeMap<String, Event>,
}

impl LogicalVolumeSnapshotting {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            volumes: BTreeMap::new(),
            events: BTreeMap::new(),
        }
    }

    pub fn add_volume(&mut self, item: Volume) -> Result<(), LogicalVolumeSnapshottingError> {
        if item.name.trim().is_empty() {
            return Err(LogicalVolumeSnapshottingError::EmptyVolumeName);
        }
        let id = item.id.clone();
        if self.volumes.contains_key(&id) {
            return Err(LogicalVolumeSnapshottingError::DuplicateVolume(id.clone()));
        }
        self.volumes.insert(id, item);
        Ok(())
    }

    pub fn volume_count(&self) -> usize {
        self.volumes.len()
    }

    pub fn get_volume(&self, id: &str) -> Option<&Volume> {
        self.volumes.get(id)
    }

    pub fn add_event(&mut self, event: Event) -> Result<(), LogicalVolumeSnapshottingError> {
        if event.subject.trim().is_empty() {
            return Err(LogicalVolumeSnapshottingError::EmptyEventSubject);
        }
        self.events.insert(event.id.clone(), event);
        Ok(())
    }

    pub fn event_count(&self) -> usize {
        self.events.len()
    }

    pub fn get_event(&self, id: &str) -> Option<&Event> {
        self.events.get(id)
    }
    /// Iterate all items in deterministic (id-sorted) order.
    pub fn volumes(&self) -> impl Iterator<Item = &Volume> {
        self.volumes.values()
    }

    /// Iterate all events in deterministic (id-sorted) order.
    pub fn events(&self) -> impl Iterator<Item = &Event> {
        self.events.values()
    }

    /// Persist items and events to `path` in a tab-separated text format.
    /// Field tabs/newlines are flattened to spaces on write.
    pub fn save_to(&self, path: &std::path::Path) -> std::io::Result<()> {
        let flat = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        let mut out = String::new();
        for it in self.volumes.values() {
            out.push_str(&format!(
                "M\t{}\t{}\t{}\t{}\n",
                flat(&it.id),
                flat(&it.name),
                flat(&it.kind),
                flat(&it.detail)
            ));
        }
        for e in self.events.values() {
            out.push_str(&format!(
                "E\t{}\t{}\t{}\t{}\n",
                flat(&e.id),
                flat(&e.subject),
                flat(&e.detail),
                e.timestamp
            ));
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, out)
    }

    /// Load items and events previously written by `save_to`.
    /// Missing files yield an empty store; malformed lines are rejected.
    pub fn load_from(path: &std::path::Path) -> Result<Self, LogicalVolumeSnapshottingError> {
        let mut store = Self::new("default");
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(store),
            Err(e) => return Err(LogicalVolumeSnapshottingError::Io(e)),
        };
        for (lineno, line) in text.lines().enumerate() {
            let bad = || LogicalVolumeSnapshottingError::CorruptLine(lineno + 1);
            let fields: Vec<&str> = line.split('\t').collect();
            match fields.as_slice() {
                ["M", id, name, kind, detail] => {
                    store
                        .add_volume(Volume {
                            id: (*id).into(),
                            name: (*name).into(),
                            kind: (*kind).into(),
                            detail: (*detail).into(),
                        })
                        .map_err(|_| bad())?;
                }
                ["E", id, subject, detail, ts] => {
                    let timestamp = ts.parse::<u64>().map_err(|_| bad())?;
                    store
                        .add_event(Event {
                            id: (*id).into(),
                            subject: (*subject).into(),
                            detail: (*detail).into(),
                            timestamp,
                        })
                        .map_err(|_| bad())?;
                }
                _ => return Err(bad()),
            }
        }
        Ok(store)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_volume(id: &str, name: &str) -> Volume {
        Volume {
            id: id.into(),
            name: name.into(),
            kind: "default".into(),
            detail: String::new(),
        }
    }

    #[test]
    fn test_create() {
        let m = LogicalVolumeSnapshotting::new("LogicalVolumeSnapshotting");
        assert_eq!(m.name, "LogicalVolumeSnapshotting");
        assert_eq!(m.volume_count(), 0);
        assert_eq!(m.event_count(), 0);
    }

    #[test]
    fn test_add_volume() {
        let mut m = LogicalVolumeSnapshotting::new("LogicalVolumeSnapshotting");
        m.add_volume(sample_volume("a1", "Alpha")).unwrap();
        assert_eq!(m.volume_count(), 1);
        assert!(m.get_volume("a1").is_some());
    }

    #[test]
    fn test_empty_name_rejected() {
        let mut m = LogicalVolumeSnapshotting::new("LogicalVolumeSnapshotting");
        assert!(m.add_volume(sample_volume("x", "   ")).is_err());
    }

    #[test]
    fn test_duplicate_rejected() {
        let mut m = LogicalVolumeSnapshotting::new("LogicalVolumeSnapshotting");
        m.add_volume(sample_volume("x", "One")).unwrap();
        assert!(m.add_volume(sample_volume("x", "Two")).is_err());
    }

    #[test]
    fn test_event_validation() {
        let mut m = LogicalVolumeSnapshotting::new("LogicalVolumeSnapshotting");
        let bad = Event {
            id: "e1".into(),
            subject: "".into(),
            detail: String::new(),
            timestamp: 0,
        };
        assert!(m.add_event(bad).is_err());
        let good = Event {
            id: "e1".into(),
            subject: "boot".into(),
            detail: String::new(),
            timestamp: 1,
        };
        m.add_event(good).unwrap();
        assert_eq!(m.event_count(), 1);
    }
}
