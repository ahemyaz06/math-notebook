//! Background reading, one document at a time (notebook_core.Reader): pages are taken in order,
//! `pages_at_once` at a time, and the editor polls `snapshot` for what is done.
use crate::{pipeline, pyjson, settings, store};
use serde_json::{Map, Value, json};
use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Default)]
struct Status {
    state: String,
    done: Vec<usize>,
    page: Option<usize>,
    stage: Option<String>,
    errors: Map<String, Value>,
    /// When its last page was read (the pictures' time limit starts then).
    finished: Option<Instant>,
}

impl Status {
    fn json(&self) -> Value {
        json!({"state": self.state, "done": self.done, "page": self.page, "stage": self.stage, "errors": self.errors})
    }
}

#[derive(Default)]
struct State {
    queue: VecDeque<String>,
    status: std::collections::HashMap<String, Status>,
}

type Job = (String, usize, i64); // (document, page, line)

/// Pictures waiting for the picture reader, one at a time; a page's text never waits for them.
#[derive(Default)]
struct Figures {
    jobs: Mutex<(VecDeque<Job>, Vec<Job>)>, // (waiting, running)
    wake: Condvar,
    /// A longer time for a picture the user asked to try again.
    limits: Mutex<std::collections::HashMap<Job, Duration>>,
    /// Pictures that ran out of time: (job, picture file name).
    timed_out: Mutex<Vec<(Job, String)>>,
}

impl Figures {
    fn add(&self, id: &str, record: &Value) {
        let mut g = self.jobs.lock().unwrap();
        let page = record.get("page").and_then(Value::as_u64).unwrap_or(0) as usize;
        for f in record
            .get("figures")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if f.get("pending").and_then(Value::as_bool) == Some(true) {
                let job = (
                    id.to_string(),
                    page,
                    f.get("line").and_then(Value::as_i64).unwrap_or(-1),
                );
                if !g.0.contains(&job) && !g.1.contains(&job) {
                    g.0.push_back(job);
                }
            }
        }
        self.wake.notify_all();
    }

    fn note_timed_out(&self, id: &str, record: &Value) {
        let page = record.get("page").and_then(Value::as_u64).unwrap_or(0) as usize;
        let mut t = self.timed_out.lock().unwrap();
        for (line, picture) in pipeline::timed_out_figures(record) {
            let job = (id.to_string(), page, line);
            if !t.iter().any(|(j, _)| *j == job) {
                t.push((job, picture));
            }
        }
    }

    fn waiting(&self, id: &str) -> usize {
        let g = self.jobs.lock().unwrap();
        g.0.iter().chain(g.1.iter()).filter(|j| j.0 == id).count()
    }

    fn work(&self, state: &(Mutex<State>, Condvar)) {
        loop {
            let job = {
                let mut g = self.jobs.lock().unwrap();
                while g.0.is_empty() {
                    g = self.wake.wait(g).unwrap();
                }
                let job = g.0.pop_front().unwrap();
                g.1.push(job.clone());
                job
            };
            let limit = self.limits.lock().unwrap().remove(&job).unwrap_or_else(pipeline::picture_time_limit);
            let started = Instant::now();
            // While its PDF's pages are still being read there is no end; after that, the limit
            // counts from when the last page was read (or from now, if that was earlier).
            let deadline = || {
                let s = state.0.lock().unwrap();
                match s.status.get(&job.0) {
                    Some(st) if st.state == "waiting" || st.state == "reading" => None,
                    Some(st) => Some(st.finished.map_or(started, |f| f.max(started)) + limit),
                    None => Some(started + limit),
                }
            };
            if let Ok(true) = pipeline::fill_figure_within(&job.0, job.1, job.2, &deadline) {
                if let Ok(record) = pipeline::load_saved_page(&job.0, job.1) {
                    self.note_timed_out(&job.0, &record);
                }
            }
            self.jobs.lock().unwrap().1.retain(|j| j != &job);
        }
    }
}

pub struct Reader {
    state: Arc<(Mutex<State>, Condvar)>,
    figures: Arc<Figures>,
}

impl Reader {
    pub fn new() -> Self {
        let reader = Reader {
            state: Arc::default(),
            figures: Arc::default(),
        };
        let (state, figures) = (reader.state.clone(), reader.figures.clone());
        std::thread::Builder::new()
            .name("reader".into())
            .spawn(move || run(state, figures))
            .unwrap();
        let (figures, state) = (reader.figures.clone(), reader.state.clone());
        std::thread::Builder::new()
            .name("pictures".into())
            .spawn(move || figures.work(&state))
            .unwrap();
        reader
    }

    /// Read a document's pages that are not read yet (or were read another way).
    pub fn request(&self, id: &str) -> Result<(), String> {
        let meta = store::load_meta(id)?;
        let pages = meta["pages"].as_u64().unwrap_or(0) as usize;
        let (lock, wake) = &*self.state;
        let mut s = lock.lock().unwrap();
        let mut done = Vec::new();
        for n in 1..=pages {
            if let Some(p) = pipeline::load_page(id, n) {
                self.figures.add(id, &p); // pictures left waiting when the app was closed
                self.figures.note_timed_out(id, &p);
                done.push(n);
            }
        }
        if done.len() == pages {
            s.status.insert(
                id.into(),
                Status {
                    state: "done".into(),
                    done,
                    finished: Some(Instant::now()),
                    ..Default::default()
                },
            );
        } else if !s.queue.iter().any(|q| q == id) {
            s.queue.push_back(id.into());
            s.status.insert(
                id.into(),
                Status {
                    state: "waiting".into(),
                    done,
                    ..Default::default()
                },
            );
        }
        wake.notify_all();
        Ok(())
    }

    pub fn snapshot(&self, id: &str) -> Value {
        let s = self.state.0.lock().unwrap();
        let mut v = match s.status.get(id) {
            Some(st) => st.json(),
            None => json!({"state": "idle", "done": [], "errors": {}}),
        };
        drop(s);
        v["figures_waiting"] = json!(self.figures.waiting(id));
        // Pictures that ran out of time, for the app to name (page, line, picture) and offer
        // "Try again" (retry_picture) or "Keep it as it is" (nothing to do).
        let t = self.figures.timed_out.lock().unwrap();
        v["pictures_timed_out"] = json!(t.iter().filter(|(j, _)| j.0 == id)
            .map(|(j, picture)| json!({"page": j.1, "line": j.2, "picture": picture})).collect::<Vec<_>>());
        v
    }

    /// "Try again" for a picture that ran out of time: it waits for the picture reader again,
    /// with `limit` (None: PICTURE_RETRY_LIMIT, 30 seconds) once its PDF is read. False if that
    /// picture had not run out of time.
    pub fn retry_picture(&self, id: &str, page: usize, line: i64, limit: Option<Duration>) -> Result<bool, String> {
        let job: Job = (id.to_string(), page, line);
        self.figures.timed_out.lock().unwrap().retain(|(j, _)| *j != job);
        if !pipeline::mark_waiting_again(id, page, line)? {
            return Ok(false);
        }
        self.figures.limits.lock().unwrap().insert(job.clone(), limit.unwrap_or(pipeline::PICTURE_RETRY_LIMIT));
        let mut g = self.figures.jobs.lock().unwrap();
        if !g.0.contains(&job) && !g.1.contains(&job) {
            g.0.push_back(job);
        }
        self.figures.wake.notify_all();
        Ok(true)
    }
}

impl Default for Reader {
    fn default() -> Self {
        Self::new()
    }
}

fn run(state: Arc<(Mutex<State>, Condvar)>, figures: Arc<Figures>) {
    let (lock, wake) = &*state;
    loop {
        let id = {
            let mut s = lock.lock().unwrap();
            while s.queue.is_empty() {
                s = wake.wait(s).unwrap();
            }
            let id = s.queue[0].clone();
            s.status.get_mut(&id).unwrap().state = "reading".into();
            id
        };
        let outcome = (|| -> Result<(), String> {
            let pages = store::load_meta(&id)?["pages"].as_u64().unwrap_or(0) as usize;
            let todo: Vec<usize> = {
                let s = lock.lock().unwrap();
                let done = &s.status[&id].done;
                (1..=pages).filter(|n| !done.contains(n)).collect()
            };
            let workers = settings::get("pages_at_once").as_u64().unwrap_or(2).max(1) as usize;
            let next = Mutex::new(todo.into_iter());
            std::thread::scope(|scope| {
                for _ in 0..workers {
                    scope.spawn(|| {
                        loop {
                            let Some(n) = next.lock().unwrap().next() else {
                                break;
                            };
                            {
                                let mut s = lock.lock().unwrap();
                                let st = s.status.get_mut(&id).unwrap();
                                st.page = Some(n);
                                st.stage = Some("preparing".into());
                            }
                            let stage = |name: &str| {
                                lock.lock().unwrap().status.get_mut(&id).unwrap().stage =
                                    Some(name.into());
                            };
                            let result = pipeline::process_page(&id, n, &stage);
                            let mut s = lock.lock().unwrap();
                            let st = s.status.get_mut(&id).unwrap();
                            match result {
                                Ok(record) => {
                                    figures.add(&id, &record);
                                    st.done.push(n);
                                    st.errors.remove(&n.to_string());
                                }
                                Err(e) => {
                                    st.errors.insert(n.to_string(), json!(e));
                                }
                            }
                        }
                    });
                }
            });
            Ok(())
        })();
        let mut s = lock.lock().unwrap();
        let st = s.status.get_mut(&id).unwrap();
        if let Err(e) = outcome {
            st.errors.insert("document".into(), json!(e));
        }
        st.state = if st.errors.is_empty() {
            "done"
        } else {
            "done_with_errors"
        }
        .into();
        st.page = None;
        st.stage = None;
        st.finished = Some(Instant::now());
        if s.queue.front() == Some(&id) {
            s.queue.pop_front();
        }
    }
}

/// For tests: the status as Python would print it.
pub fn dump(v: &Value) -> String {
    pyjson::dumps(v)
}
