use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fs::{self, DirEntry, Metadata};
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

use chrono::{NaiveDate, NaiveTime};

use super::{
    EvidenceFile, EvidenceKind, EvidenceSize, HistoryEntry, HistoryError, HistoryVerdict, Record,
    Scan, ScanRange,
};
use crate::timeline::SessionTimeline;

/// Reads the newest sessions first. A missing root is empty, and symlinks are ignored.
/// Only the root itself can fail: a folder or file below it that can't be read is skipped,
/// so one damaged session never hides the others.
pub fn scan(keek_root: &Path, range: ScanRange) -> Result<Scan, HistoryError> {
    let mut scan = Scan::default();
    let root = match fs::symlink_metadata(keek_root) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(scan),
        Err(source) => return Err(read_error(keek_root, source)),
    };
    if matches!(range, ScanRange::Newest(0)) || root.is_symlink() {
        return Ok(scan);
    }

    let mut days = BTreeMap::<NaiveDate, Vec<(String, PathBuf)>>::new();
    let projects = fs::read_dir(keek_root).map_err(|source| read_error(keek_root, source))?;
    for project_dir in projects.flatten() {
        let Ok(project) = project_dir.file_name().into_string() else {
            continue;
        };
        let project_path = project_dir.path();
        if !metadata(&project_path).is_some_and(|metadata| metadata.is_dir()) {
            continue;
        }
        for day_dir in listing(&project_path) {
            let name = day_dir.file_name();
            let Some(name) = name.to_str() else { continue };
            let Ok(date) = NaiveDate::parse_from_str(name, "%Y-%m-%d") else {
                continue;
            };
            let path = day_dir.path();
            if name.len() != 10
                || name != date.format("%Y-%m-%d").to_string()
                || !metadata(&path).is_some_and(|metadata| metadata.is_dir())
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
            day.extend(groups(&project, date, &folder));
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
                    file.size = EvidenceSize::Files(count_files(&file.path));
                }
            }
            entry.evidence.sort_by_key(|file| file.kind);
            entry.record = read_record(
                entry.file(EvidenceKind::SessionTimeline),
                entry.file(EvidenceKind::VerdictReport),
            );
            scan.entries.push(entry);
        }
        if matches!(range, ScanRange::Newest(limit) if scan.entries.len() == limit) {
            break;
        }
    }
    Ok(scan)
}

fn groups(project: &str, date: NaiveDate, folder: &Path) -> Vec<HistoryEntry> {
    let mut groups = BTreeMap::new();
    for file in listing(folder) {
        let name = file.file_name();
        let Some(name) = name.to_str() else { continue };
        let Some(parts) = parse_name(project, name) else {
            continue;
        };
        let path = file.path();
        let Some(metadata) = metadata(&path) else {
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
                record: Record::NamesOnly { branch: None },
                sort_key: (parts.time, parts.number),
            });
        entry.evidence.push(EvidenceFile {
            kind: parts.kind,
            path,
            size,
        });
    }
    groups.into_values().collect()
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

fn read_record(timeline: Option<&EvidenceFile>, report: Option<&EvidenceFile>) -> Record {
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
            None => Record::NamesOnly {
                branch: report_branch(report),
            },
        },
        Err(error) => Record::Unreadable {
            reason: error.to_string(),
        },
    }
}

/// A session filed before the close record names its branch only in its Verdict Report, whose
/// third line keek writes as `Verified <branch> at <commit>`. A line the developer edited gives none.
fn report_branch(report: Option<&EvidenceFile>) -> Option<String> {
    let file = fs::File::open(&report?.path).ok()?;
    let line = BufReader::new(file).lines().nth(2)?.ok()?;
    let revision = line.strip_prefix("Verified ")?;
    let revision = revision
        .strip_suffix(" + uncommitted changes")
        .unwrap_or(revision);
    let (branch, commit) = revision.rsplit_once(" at ")?;
    let is_commit = commit.len() >= 7 && commit.bytes().all(|byte| byte.is_ascii_hexdigit());
    let is_branch =
        !branch.is_empty() && branch != "detached HEAD" && !branch.contains(char::is_whitespace);
    (is_commit && is_branch).then(|| branch.to_owned())
}

/// Counts the files keek can read; an unreadable turn folder counts as none.
fn count_files(folder: &Path) -> u64 {
    listing(folder)
        .map(|entry| entry.path())
        .map(|path| match metadata(&path) {
            Some(metadata) if metadata.is_file() => 1,
            Some(metadata) if metadata.is_dir() => count_files(&path),
            Some(_) | None => 0,
        })
        .sum()
}

fn metadata(path: &Path) -> Option<Metadata> {
    fs::symlink_metadata(path).ok()
}

/// The readable entries of `folder`, or none when it can't be read.
fn listing(folder: &Path) -> impl Iterator<Item = DirEntry> {
    fs::read_dir(folder).into_iter().flatten().flatten()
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
