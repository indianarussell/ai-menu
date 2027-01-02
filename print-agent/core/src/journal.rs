//! What was printed in the last 24 hours. A line is written before a slip goes
//! to the printer and another one after it, so that after a crash the program
//! knows which slip it was busy with.

use std::{
    fs::{File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

use chrono::{DateTime, Duration, Utc};
use print_protocol::agent::{Job, Outcome, PrinterState};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Serialize, Deserialize)]
#[serde(tag = "what", rename_all = "snake_case")]
enum Entry {
    Start {
        job: Job,
        printer: String,
        at: DateTime<Utc>,
    },
    End {
        id: Uuid,
        outcome: Outcome,
        state: Option<PrinterState>,
        at: DateTime<Utc>,
    },
    /// The server has confirmed the answer.
    Told {
        id: Uuid,
    },
}

#[derive(Clone, Debug)]
pub struct Record {
    pub job: Job,
    /// Its name then. It may be gone by now.
    pub printer: String,
    pub started_at: DateTime<Utc>,
    pub end: Option<(Outcome, Option<PrinterState>, DateTime<Utc>)>,
    pub is_told: bool,
}

pub struct Journal {
    file: PathBuf,
    out: File,
    records: Vec<Record>,
}

/// Slips hold what guests ate, and nobody needs that tomorrow.
const KEEP: Duration = Duration::hours(24);

impl Journal {
    /// Reads what is there. A slip that was being printed when the program
    /// stopped is now one that stopped part-way.
    pub fn open(folder: &Path, now: DateTime<Utc>) -> io::Result<Self> {
        let file = folder.join("journal.jsonl");
        let text = match std::fs::read(&file) {
            Ok(data) => String::from_utf8_lossy(&data).into_owned(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(error),
        };
        let mut records = vec![];
        // The last line may be half written. It is skipped.
        for entry in text.lines().filter_map(|line| serde_json::from_str(line).ok()) {
            apply(&mut records, entry);
        }
        let out = OpenOptions::new().create(true).append(true).open(&file)?;
        let mut journal = Self { file, out, records };
        journal.forget_old(now)?;
        let cut_short: Vec<Uuid> =
            journal.records.iter().filter(|r| r.end.is_none()).map(|r| r.job.id).collect();
        for id in cut_short {
            journal.end(id, Outcome::PartWay, None, now)?;
        }
        Ok(journal)
    }

    fn write(&mut self, entry: Entry) -> io::Result<()> {
        let mut line = serde_json::to_vec(&entry)?;
        line.push(b'\n');
        self.out.write_all(&line)?;
        // On the disk, and not only on its way there.
        self.out.sync_data()?;
        apply(&mut self.records, entry);
        Ok(())
    }

    pub fn start(&mut self, job: Job, printer: &str, at: DateTime<Utc>) -> io::Result<()> {
        self.write(Entry::Start { job, printer: printer.into(), at })
    }

    pub fn end(
        &mut self,
        id: Uuid,
        outcome: Outcome,
        state: Option<PrinterState>,
        at: DateTime<Utc>,
    ) -> io::Result<()> {
        self.write(Entry::End { id, outcome, state, at })
    }

    pub fn told(&mut self, id: Uuid) -> io::Result<()> {
        self.write(Entry::Told { id })
    }

    /// Answers the server hasn't confirmed yet, oldest first.
    pub fn untold(&self) -> Vec<(Uuid, Outcome, Option<PrinterState>)> {
        let open = self.records.iter().filter(|record| !record.is_told);
        open.filter_map(|r| r.end.map(|(outcome, state, _)| (r.job.id, outcome, state))).collect()
    }

    pub fn knows(&self, id: Uuid) -> bool {
        self.records.iter().any(|record| record.job.id == id)
    }

    pub fn find(&self, id: Uuid) -> Option<&Record> {
        self.records.iter().find(|record| record.job.id == id)
    }

    /// Oldest first.
    pub fn records(&self) -> &[Record] {
        &self.records
    }

    /// Writes the file again without slips older than a day. What the server
    /// hasn't heard yet stays.
    pub fn forget_old(&mut self, now: DateTime<Utc>) -> io::Result<()> {
        self.records.retain(|r| now - r.started_at < KEEP || (r.end.is_some() && !r.is_told));
        self.rewrite()
    }

    /// For a program that has been disconnected.
    pub fn clear(&mut self) -> io::Result<()> {
        self.records.clear();
        self.rewrite()
    }

    fn rewrite(&mut self) -> io::Result<()> {
        let mut data = vec![];
        for r in &self.records {
            let start =
                Entry::Start { job: r.job.clone(), printer: r.printer.clone(), at: r.started_at };
            serde_json::to_writer(&mut data, &start)?;
            data.push(b'\n');
            if let Some((outcome, state, at)) = r.end {
                serde_json::to_writer(&mut data, &Entry::End { id: r.job.id, outcome, state, at })?;
                data.push(b'\n');
            }
            if r.is_told {
                serde_json::to_writer(&mut data, &Entry::Told { id: r.job.id })?;
                data.push(b'\n');
            }
        }
        crate::settings::write_whole(&self.file, &data)?;
        self.out = OpenOptions::new().append(true).open(&self.file)?;
        Ok(())
    }
}

fn apply(records: &mut Vec<Record>, entry: Entry) {
    match entry {
        Entry::Start { job, printer, at } => {
            records.retain(|record| record.job.id != job.id);
            records.push(Record { job, printer, started_at: at, end: None, is_told: false });
        }
        Entry::End { id, outcome, state, at } => {
            if let Some(record) = records.iter_mut().find(|record| record.job.id == id) {
                record.end = Some((outcome, state, at));
            }
        }
        Entry::Told { id } => {
            if let Some(record) = records.iter_mut().find(|record| record.job.id == id) {
                record.is_told = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use print_protocol::Marks;

    fn job() -> Job {
        Job {
            id: Uuid::now_v7(),
            version: 2,
            printer_id: Uuid::now_v7(),
            marks: Marks::default(),
            ticket: "{}".into(),
        }
    }

    fn folder() -> PathBuf {
        let folder = std::env::temp_dir().join(format!("journal_{}", Uuid::now_v7().simple()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn a_crash_while_printing_is_found_after_a_restart() {
        let (folder, now) = (folder(), Utc::now());
        let (done, busy) = (job(), job());
        let mut journal = Journal::open(&folder, now).unwrap();
        journal.start(done.clone(), "Kitchen", now).unwrap();
        journal.end(done.id, Outcome::Printed, None, now).unwrap();
        journal.told(done.id).unwrap();
        journal.start(busy.clone(), "Kitchen", now).unwrap();
        drop(journal);
        // And the power went while it wrote.
        let mut file = OpenOptions::new().append(true).open(folder.join("journal.jsonl")).unwrap();
        file.write_all(br#"{"what":"end","id":"01"#).unwrap();
        drop(file);

        let journal = Journal::open(&folder, now).unwrap();
        assert_eq!(journal.untold(), [(busy.id, Outcome::PartWay, None)]);
        assert!(journal.knows(done.id));
        drop(journal);
        // Found once, and written down: a second restart says the same.
        let mut journal = Journal::open(&folder, now).unwrap();
        assert_eq!(journal.untold().len(), 1);
        journal.told(busy.id).unwrap();
        assert!(journal.untold().is_empty());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn slips_are_forgotten_after_a_day() {
        let (folder, now) = (folder(), Utc::now());
        let mut journal = Journal::open(&folder, now - Duration::hours(25)).unwrap();
        let (told, untold) = (job(), job());
        for job in [&told, &untold] {
            journal.start(job.clone(), "Kitchen", now - Duration::hours(25)).unwrap();
            journal.end(job.id, Outcome::Printed, None, now).unwrap();
        }
        journal.told(told.id).unwrap();
        journal.forget_old(now).unwrap();
        assert!(!journal.knows(told.id));
        assert!(journal.knows(untold.id), "the server still has to hear of it");
        let text = std::fs::read_to_string(folder.join("journal.jsonl")).unwrap();
        assert!(!text.contains(&told.id.to_string()));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
