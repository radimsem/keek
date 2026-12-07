use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fs::{self, DirEntry, Metadata};
use std::io;
use std::path::{Path, PathBuf};

use chrono::{NaiveDate, NaiveTime};

use super::{
    EvidenceFile, EvidenceKind, EvidenceSize, HistoryEntry, HistoryError, HistoryVerdict, Record,
    Scan, ScanRange,
};
use crate::timeline::SessionTimeline;

/// Reads the newest sessions first. A missing root is empty, and symlinks are ignored.
pub fn scan(keek_root: &Path, range: ScanRange) -> Result<Scan, HistoryError> {
    let mut scan = Scan::default();
    if matches!(range, ScanRange::Newest(0))
        || metadata(keek_root)?.is_none_or(|metadata| metadata.is_symlink())
    {
        return Ok(scan);
    }

    let mut days = BTreeMap::<NaiveDate, Vec<(String, PathBuf)>>::new();
    for project_dir in read_dir(keek_root)? {
        let project_dir = project_dir?;
        let Ok(project) = project_dir.file_name().into_string() else {
            continue;
        };
        let project_path = project_dir.path();
        if !metadata(&project_path)?.is_some_and(|metadata| metadata.is_dir()) {
            continue;
        }
        for day_dir in read_dir(&project_path)? {
            let day_dir = day_dir?;
            let name = day_dir.file_name();
            let Some(name) = name.to_str() else { continue };
            let Ok(date) = NaiveDate::parse_from_str(name, "%Y-%m-%d") else {
                continue;
            };
            let path = day_dir.path();
            if name.len() != 10
                || name != date.format("%Y-%m-%d").to_string()
                || !metadata(&path)?.is_some_and(|metadata| metadata.is_dir())
            {
                continue;
            }
            if matches!(range, ScanRange::Since(since) if date < since) {
                scan.has_older = true;
            } else {
                days.entry(date).or_default().push((project.clone(), path));
            }
        }
    }

    for (date, folders) in days.into_iter().rev() {
        let mut day = Vec::new();
        for (project, folder) in folders {
            day.extend(groups(&project, date, &folder)?);
        }
        day.sort_by(|left, right| {
            Reverse(left.sort_key)
                .cmp(&Reverse(right.sort_key))
                .then_with(|| left.stem.cmp(&right.stem))
        });
        if let ScanRange::Newest(limit) = range {
            day.truncate(limit - scan.entries.len());
        }
        for mut entry in day {
            for file in &mut entry.evidence {
                if file.kind == EvidenceKind::ActionLog {
                    file.size = EvidenceSize::Files(count_files(&file.path)?);
                }
            }
            entry.evidence.sort_by_key(|file| file.kind);
            entry.record = read_record(entry.file(EvidenceKind::SessionTimeline));
            scan.entries.push(entry);
        }
        if matches!(range, ScanRange::Newest(limit) if scan.entries.len() == limit) {
            break;
        }
    }
    Ok(scan)
}

fn groups(
    project: &str,
    date: NaiveDate,
    folder: &Path,
) -> Result<Vec<HistoryEntry>, HistoryError> {
    let mut groups = BTreeMap::new();
    for file in read_dir(folder)? {
        let file = file?;
        let name = file.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some(parts) = parse_name(project, name) else {
            continue;
        };
        let path = file.path();
        let Some(metadata) = metadata(&path)? else {
            continue;
        };
        let size = match parts.kind {
            EvidenceKind::ActionLog if metadata.is_dir() => EvidenceSize::Files(0),
            EvidenceKind::VerificationVideo
            | EvidenceKind::RawRecording
            | EvidenceKind::VerdictReport
            | EvidenceKind::SessionTimeline
                if metadata.is_file() =>
            {
                EvidenceSize::Bytes(metadata.len())
            }
            EvidenceKind::ActionLog
            | EvidenceKind::VerificationVideo
            | EvidenceKind::RawRecording
            | EvidenceKind::VerdictReport
            | EvidenceKind::SessionTimeline => continue,
        };
        let entry = groups
            .entry(parts.stem.to_owned())
            .or_insert_with(|| HistoryEntry {
                project: project.to_owned(),
                date,
                stem: parts.stem.to_owned(),
                verdict: parts.verdict,
                folder: folder.to_owned(),
                evidence: Vec::new(),
                record: Record::NamesOnly,
                sort_key: (parts.time, parts.number),
            });
        entry.evidence.push(EvidenceFile {
            kind: parts.kind,
            path,
            size,
        });
    }
    Ok(groups.into_values().collect())
}

struct FileName<'a> {
    stem: &'a str,
    time: NaiveTime,
    number: u64,
    verdict: HistoryVerdict,
    kind: EvidenceKind,
}

fn parse_name<'a>(project: &str, name: &'a str) -> Option<FileName<'a>> {
    let (stem, suffix) = name.rsplit_once('_')?;
    let kind = match suffix {
        "verification.mp4" => EvidenceKind::VerificationVideo,
        "raw.mp4" => EvidenceKind::RawRecording,
        "report.md" => EvidenceKind::VerdictReport,
        "timeline.json" => EvidenceKind::SessionTimeline,
        "actions" => EvidenceKind::ActionLog,
        _ => return None,
    };
    let (clock, word) = stem
        .strip_prefix(project)?
        .strip_prefix('_')?
        .split_once('_')?;
    let verdict = HistoryVerdict::from_file_word(word)?;
    let time_text = clock.get(..8)?;
    let time = NaiveTime::parse_from_str(time_text, "%H-%M-%S").ok()?;
    if time_text != time.format("%H-%M-%S").to_string() {
        return None;
    }
    let number = match clock.get(8..)? {
        "" => 1,
        suffix => {
            let digits = suffix.strip_prefix('-')?;
            if !digits.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            digits.parse::<u64>().ok().filter(|&number| number > 0)?
        }
    };
    Some(FileName {
        stem,
        time,
        number,
        verdict,
        kind,
    })
}

fn read_record(timeline: Option<&EvidenceFile>) -> Record {
    let Some(timeline) = timeline else {
        return Record::Unreadable {
            reason: "the Session Timeline is missing".into(),
        };
    };
    let text = match fs::read_to_string(&timeline.path) {
        Ok(text) => text,
        Err(error) => {
            return Record::Unreadable {
                reason: error.to_string(),
            };
        }
    };
    match SessionTimeline::parse(&text) {
        Ok(timeline) => match timeline.close_record() {
            Some(close) => Record::Full {
                close: Box::new(close.clone()),
                ran_ms: close.ran(),
            },
            None => Record::NamesOnly,
        },
        Err(error) => Record::Unreadable {
            reason: error.to_string(),
        },
    }
}

fn count_files(folder: &Path) -> Result<u64, HistoryError> {
    let mut count = 0;
    for entry in read_dir(folder)? {
        let path = entry?.path();
        if let Some(metadata) = metadata(&path)? {
            if metadata.is_file() {
                count += 1;
            } else if metadata.is_dir() {
                count += count_files(&path)?;
            }
        }
    }
    Ok(count)
}

fn metadata(path: &Path) -> Result<Option<Metadata>, HistoryError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(read_error(path, source)),
    }
}

fn read_dir(
    folder: &Path,
) -> Result<impl Iterator<Item = Result<DirEntry, HistoryError>> + '_, HistoryError> {
    fs::read_dir(folder)
        .map(|entries| entries.map(|entry| entry.map_err(|source| read_error(folder, source))))
        .map_err(|source| read_error(folder, source))
}

fn read_error(path: &Path, source: io::Error) -> HistoryError {
    HistoryError::Read {
        path: path.to_owned(),
        source,
    }
}

#[cfg(test)]
#[path = "scan_tests.rs"]
mod tests;
