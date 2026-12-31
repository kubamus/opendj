//! Reads which files are still as they were when Library Health looked at
//! them, on a thread of its own: asking the disk for every file's time froze
//! the window for seconds in a large library.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::time::Duration;

use opendj_engine::background;
use opendj_library::health::{FileLook, Sound};
use opendj_library::Library;

use crate::cover_scan::{mtime, offloaded};

/// What the library keeps about a track's file, where it still holds.
pub struct KeptFacts {
    pub id: usize,
    pub path: PathBuf,
    pub look: Option<FileLook>,
    pub sound: Option<Sound>,
    /// See [`offloaded`]; asked only when something is missing.
    pub offloaded: bool,
}

type Request = (u64, Vec<(usize, PathBuf)>);
type Kept = (HashMap<usize, FileLook>, HashMap<usize, Sound>);

pub struct FileReader {
    requests: Sender<Request>,
    done: Receiver<(u64, Vec<KeptFacts>)>,
    /// Numbers of the last request, and of the last one answered.
    asked: u64,
    answered: u64,
}

impl FileReader {
    pub fn start(library: PathBuf) -> Self {
        Self::start_with(move |files| read(files, mtime, || kept(&library)))
    }

    fn start_with(read: impl Fn(Vec<(usize, PathBuf)>) -> Vec<KeptFacts> + Send + 'static) -> Self {
        let (requests, rx) = channel::<Request>();
        let (tx, done) = channel();
        std::thread::Builder::new()
            .name("file-facts".into())
            .spawn(move || {
                background::lower_priority();
                while let Ok(first) = rx.recv() {
                    // The latest of those waiting. One begun is finished, so
                    // quick reloads can't keep it from getting on.
                    let (n, files) = rx.try_iter().last().unwrap_or(first);
                    if tx.send((n, read(files))).is_err() {
                        break;
                    }
                }
            })
            .expect("spawn file facts thread");
        Self {
            requests,
            done,
            asked: 0,
            answered: 0,
        }
    }

    pub fn ask(&mut self, files: Vec<(usize, PathBuf)>) {
        self.asked += 1;
        let _ = self.requests.send((self.asked, files));
    }

    /// Whether the last question is still open.
    pub fn busy(&self) -> bool {
        self.answered < self.asked
    }

    /// The next answer, if one is in; Err once the thread has died.
    pub fn take(&mut self) -> Result<Option<Vec<KeptFacts>>, ()> {
        match self.done.try_recv() {
            Ok((n, files)) => {
                self.answered = n;
                Ok(Some(files))
            }
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(()),
        }
    }
}

/// What is kept, by track id, read on a connection of this thread's own.
/// Nothing if that fails three times: all files are looked at again then.
fn kept(library: &Path) -> Kept {
    for wait in [1, 1, 0] {
        match Library::open_read_only(library).and_then(|db| Ok((db.covers()?, db.sounds()?))) {
            Ok(kept) => return kept,
            Err(e) => eprintln!("can't read what is kept about the files: {e}"),
        }
        std::thread::sleep(Duration::from_secs(wait));
    }
    eprintln!("looking at all files again");
    Kept::default()
}

fn read(
    files: Vec<(usize, PathBuf)>,
    time: impl Fn(&Path) -> i64,
    kept: impl Fn() -> Kept,
) -> Vec<KeptFacts> {
    let mut times = Vec::with_capacity(files.len());
    for (i, (_, path)) in files.iter().enumerate() {
        // Rests while a deck plays, but doesn't wait for it to stop: Library
        // Health knows nothing about the files until this is done.
        if i % 64 == 63 && background::slow_down() {
            std::thread::sleep(Duration::from_millis(10));
        }
        times.push(time(path));
    }
    let (mut looks, mut sounds) = kept();
    let holds = |((id, path), now): ((usize, PathBuf), i64)| {
        // From before bitrates or cutoffs were kept: look, listen again.
        let look = looks.remove(&id);
        let look = look.filter(|l| l.mtime == now && l.bitrate.is_some());
        let sound = sounds.remove(&id);
        let sound = sound.filter(|s| s.mtime == now && s.cutoff.is_some());
        KeptFacts {
            id,
            offloaded: (look.is_none() || sound.is_none()) && offloaded(&path),
            path,
            look,
            sound,
        }
    };
    files.into_iter().zip(times).map(holds).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_holds_is_what_held_when_each_file_was_asked_for_in_turn() {
        // Never seen, unchanged, changed, from before bitrates and cutoffs,
        // and unreadable (time 0) then or now.
        let kept = [
            None,
            Some((9, true)),
            Some((4, true)),
            Some((9, false)),
            Some((0, true)),
        ];
        let (mut looks, mut sounds) = Kept::default();
        let (mut files, mut before) = (Vec::new(), Vec::new());
        for now in [9, 0] {
            for (l, s) in kept.iter().flat_map(|l| kept.iter().map(move |s| (l, s))) {
                let id = files.len();
                files.push((id, PathBuf::from(now.to_string())));
                looks.extend(l.map(|(mtime, whole)| {
                    (
                        id,
                        FileLook {
                            mtime,
                            cover: true,
                            bitrate: whole.then_some(320),
                        },
                    )
                }));
                sounds.extend(s.map(|(mtime, whole)| {
                    (
                        id,
                        Sound {
                            mtime,
                            print: vec![7],
                            cutoff: whole.then_some(0.0),
                        },
                    )
                }));
                // The conditions as they were on the UI thread.
                let mtime = |p: &(usize, PathBuf)| p.1.to_str().unwrap().parse::<i64>().unwrap();
                let look = looks
                    .get(&id)
                    .filter(|found| found.mtime == mtime(&files[id]) && found.bitrate.is_some());
                let sound = sounds
                    .get(&id)
                    .filter(|s| s.mtime == mtime(&files[id]) && s.cutoff.is_some());
                before.push((look.copied(), sound.cloned()));
            }
        }
        let time = |p: &Path| p.to_str().unwrap().parse().unwrap();
        let now = read(files, time, || (looks.clone(), sounds.clone()));
        let now: Vec<_> = now.into_iter().map(|f| (f.look, f.sound)).collect();
        assert_eq!(now, before);
    }

    #[test]
    fn quick_reloads_still_get_answers() {
        let (step, steps) = channel::<()>();
        let mut r = FileReader::start_with(move |files| {
            steps.recv().unwrap();
            let fact = |(id, path)| KeptFacts {
                id,
                path,
                look: None,
                sound: None,
                offloaded: false,
            };
            files.into_iter().map(fact).collect()
        });
        let next = |r: &mut FileReader| loop {
            match r.take() {
                Ok(Some(files)) => return files[0].id,
                Ok(None) => std::thread::sleep(Duration::from_millis(2)),
                Err(()) => panic!("the thread died"),
            }
        };
        r.ask(vec![(0, "a".into())]);
        std::thread::sleep(Duration::from_millis(50));
        for id in 1..20 {
            r.ask(vec![(id, "a".into())]);
        }
        step.send(()).unwrap();
        assert_eq!((next(&mut r), r.busy()), (0, true));
        step.send(()).unwrap();
        assert_eq!((next(&mut r), r.busy()), (19, false));
        // Dead rather than silent.
        drop(step);
        r.ask(Vec::new());
        while r.take().is_ok() {
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}
