use crate::{
    assessment::{self, Evidence, Report},
    chatgpt::Connection,
    contract::{Failure, Result, check},
    inference::{LocalModel, Model},
    intake::{self, Engine, Input},
    media, transcribe, vision,
};
use axum::extract::Request;
use futures_util::FutureExt;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    panic::AssertUnwindSafe,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tempfile::TempDir;
use tokio::{sync::Semaphore, task::AbortHandle, time::timeout};
use uuid::Uuid;

const KEEP_MS: u64 = 24 * 60 * 60 * 1000;
const RETAINED: usize = 16;
const BUSY: Failure = Failure::new(
    "busy",
    "Several videos are in the queue. Wait a moment and try again.",
);

struct Record {
    view: Value,
    worker: Option<AbortHandle>,
    files: Option<TempDir>,
}

impl Drop for Record {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            worker.abort();
        }
    }
}

pub struct Jobs {
    records: Mutex<HashMap<String, Record>>,
    root: PathBuf,
    sample: PathBuf,
    pub speech_model: PathBuf,
    model: Option<LocalModel>,
    pub chatgpt: Connection,
    capacity: Arc<Semaphore>,
    processor: Semaphore,
    _lock: fs::File,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

impl Jobs {
    pub fn new(
        root: PathBuf,
        sample: PathBuf,
        speech_model: PathBuf,
        model: String,
        port: u16,
    ) -> std::io::Result<Arc<Self>> {
        fs::create_dir_all(&root)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&root, fs::Permissions::from_mode(0o700))?;
        }
        let lock = fs::File::create(root.join(".lock"))?;
        lock.try_lock().map_err(std::io::Error::from)?;
        // Clean only our own abandoned temporary directories after an unclean exit.
        for entry in fs::read_dir(&root)? {
            let entry = entry?;
            if entry.file_type()?.is_dir()
                && entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("verity-job-")
            {
                fs::remove_dir_all(entry.path())?;
            }
        }
        let store = Arc::new(Self {
            chatgpt: Connection::new(root.join("chatgpt.json"), port)?,
            records: Mutex::default(),
            root,
            sample,
            speech_model,
            model: LocalModel::new(model),
            capacity: Arc::new(Semaphore::new(4)),
            processor: Semaphore::new(1),
            _lock: lock,
        });
        let weak = Arc::downgrade(&store);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(60)).await;
                let Some(store) = weak.upgrade() else {
                    break;
                };
                store.expire();
            }
        });
        Ok(store)
    }

    fn expire(&self) {
        let mut records = self.records.lock().unwrap();
        records.retain(|_, rec| {
            rec.view["expiresAt"]
                .as_u64()
                .is_some_and(|expiry| expiry > now())
        });
    }

    pub async fn submit(self: &Arc<Self>, request: Request) -> Result<Value> {
        let slot = self
            .capacity
            .clone()
            .try_acquire_owned()
            .map_err(|_| BUSY)?;
        let temp = tempfile::Builder::new()
            .prefix("verity-job-")
            .tempdir_in(&self.root)?;
        let input = timeout(
            Duration::from_secs(600),
            intake::receive(request, temp.path()),
        )
        .await
        .map_err(|_| Failure::timeout())??;
        check("JobInput", &input)?;
        let session = match input.engine() {
            Engine::Local => None,
            Engine::Astra => Some(self.chatgpt.start_analysis().await?),
        };
        let id = Uuid::new_v4().to_string();
        let created_at = now();
        let initial = json!({
            "id":id, "source":input.source()?, "createdAt":created_at, "expiresAt":created_at+KEEP_MS,
            "status":"working", "stage":"queued", "engine":input.engine(),
        });
        check("JobOutput", &initial)?;
        let mut records = self.records.lock().unwrap();
        if records.len() >= RETAINED {
            let oldest = records
                .iter()
                .filter(|(_, r)| r.worker.is_none())
                .min_by_key(|(_, r)| r.view["createdAt"].as_u64())
                .map(|(key, _)| key.to_owned());
            if let Some(key) = oldest {
                records.remove(&key);
            }
        }
        let store = self.clone();
        let job_id = id.clone();
        // Hold a slot across the queue and the analysis. Releasing it when the
        // upload completes would make storage consumption unbounded.
        let permit = slot;
        let task = tokio::spawn(async move {
            let _permit = permit;
            let result = AssertUnwindSafe(timeout(
                Duration::from_secs(45 * 60),
                store.process(&job_id, input, temp.path(), session.as_deref()),
            ))
            .catch_unwind()
            .await
            .map_err(|_| Failure::internal())
            .and_then(|out| out.map_err(|_| Failure::timeout()))
            .and_then(|out| out);
            store.finish(&job_id, result, temp);
        });
        records.insert(
            id,
            Record {
                view: initial.clone(),
                worker: Some(task.abort_handle()),
                files: None,
            },
        );
        Ok(initial)
    }

    fn progress(&self, id: &str, stage: &str) -> Result<()> {
        check("Stage", &stage)?;
        let mut records = self.records.lock().unwrap();
        records.get_mut(id).ok_or_else(Failure::missing)?.view["stage"] = json!(stage);
        Ok(())
    }

    async fn process(
        &self,
        id: &str,
        input: Input,
        dir: &Path,
        session: Option<&str>,
    ) -> Result<Report> {
        let model = match session {
            Some(id) => Some(Model::Astra(&self.chatgpt, id)),
            None => self.model.as_ref().map(Model::Local),
        };
        let _processor = self
            .processor
            .acquire()
            .await
            .map_err(|_| Failure::internal())?;
        if matches!(input, Input::Url { .. }) {
            self.progress(id, "fetching")?;
        }
        // Include provider-directed startup waits and bounded range retries.
        let video = timeout(
            Duration::from_secs(12 * 60),
            input.acquire(dir, &self.sample),
        )
        .await
        .map_err(|_| Failure::timeout())??;
        self.progress(id, "preparing")?;
        let media = media::prepare(&video, dir).await?;
        self.progress(id, "transcribing")?;
        let transcript = transcribe::transcribe(dir, &media, &self.speech_model).await?;
        self.progress(id, "watching")?;
        let observations = vision::read_frames(dir, &media, model).await?;
        self.progress(id, "comparing")?;
        let evidence = Evidence {
            media,
            transcript,
            references: input.references()?,
            observations,
        };
        assessment::assess(evidence, model).await
    }

    fn finish(&self, id: &str, result: Result<Report>, dir: TempDir) {
        let mut records = self.records.lock().unwrap();
        let Some(record) = records.get_mut(id) else {
            return;
        };
        record.worker = None;
        let stage = record.view.as_object_mut().unwrap().remove("stage");
        match result {
            Ok(report) => {
                record.view["status"] = json!("complete");
                record.view["report"] = json!(report);
                record.files = Some(dir);
            }
            Err(error) => {
                // Only record categories, never a job ID, URL, file name or media content.
                let stage = stage.as_ref().and_then(Value::as_str).unwrap_or("unknown");
                eprintln!("Analysis stopped during {stage} ({})", error.code);
                record.view["status"] = json!("failed");
                record.view["error"] = json!(error);
            }
        }
        if check("JobOutput", &record.view).is_err() {
            record.view.as_object_mut().unwrap().remove("report");
            record.view["status"] = json!("failed");
            record.view["error"] = json!(Failure::internal());
            record.files = None;
        }
    }

    pub fn read(&self, id: &str) -> Result<Value> {
        self.expire();
        let records = self.records.lock().unwrap();
        let view = &records.get(id).ok_or_else(Failure::missing)?.view;
        check("JobOutput", view)?;
        Ok(view.clone())
    }

    pub fn resource(&self, id: &str, frame: Option<usize>) -> Result<PathBuf> {
        self.expire();
        let records = self.records.lock().unwrap();
        let dir = records
            .get(id)
            .and_then(|rec| rec.files.as_ref())
            .ok_or_else(Failure::missing)?
            .path();
        Ok(match frame {
            None => dir.join("video.mp4"),
            Some(index) => media::frame_path(dir, index),
        })
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        self.records
            .lock()
            .unwrap()
            .remove(id)
            .ok_or_else(Failure::missing)?;
        Ok(())
    }

    pub fn clear(&self) {
        self.records.lock().unwrap().clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;

    fn open(root: &Path) -> std::io::Result<Arc<Jobs>> {
        Jobs::new(
            root.to_owned(),
            root.join("sample"),
            root.join("weights"),
            "off".into(),
            4317,
        )
    }

    #[tokio::test]
    async fn startup_cleans_abandoned_jobs_and_respects_exclusive_ownership() {
        let root = tempfile::tempdir().unwrap();
        let abandoned = root.path().join("verity-job-abandoned");
        let other = root.path().join("something-else");
        fs::create_dir_all(&abandoned).unwrap();
        fs::write(abandoned.join("video.mp4"), b"stale").unwrap();
        fs::create_dir_all(&other).unwrap();
        let owner = open(root.path()).unwrap();
        assert!(!abandoned.exists());
        assert!(other.is_dir());
        fs::create_dir(&abandoned).unwrap();
        assert!(open(root.path()).is_err());
        assert!(abandoned.is_dir());
        drop(owner);
        let _replacement = open(root.path()).unwrap();
        assert!(!abandoned.exists());
        assert!(other.is_dir());
    }

    #[tokio::test]
    async fn expired_files_are_inaccessible_even_before_the_next_cleanup_tick() {
        let root = tempfile::tempdir().unwrap();
        let jobs = open(root.path()).unwrap();
        let files = tempfile::tempdir_in(root.path()).unwrap();
        let folder = files.path().to_owned();
        fs::write(folder.join("video.mp4"), b"playback").unwrap();
        let id = Uuid::new_v4().to_string();
        jobs.records.lock().unwrap().insert(
            id.clone(),
            Record {
                view: json!({"expiresAt":now()-1}),
                worker: None,
                files: Some(files),
            },
        );
        assert_eq!(jobs.resource(&id, None).unwrap_err().code, "notFound");
        assert_eq!(jobs.read(&id).unwrap_err().code, "notFound");
        assert!(!folder.exists());
    }

    #[tokio::test]
    async fn the_queue_is_bounded_and_cancel_releases_every_slot() {
        let root = tempfile::tempdir().unwrap();
        let jobs = open(root.path()).unwrap();
        let _block_worker = jobs.processor.acquire().await.unwrap();
        let submit = || {
            Request::post("/api/analyses")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"kind":"sample","notes":""}"#))
                .unwrap()
        };
        let mut ids = vec![];
        for _ in 0..4 {
            let pending = jobs.submit(submit()).await.unwrap();
            assert_eq!(pending["stage"], "queued");
            ids.push(pending["id"].as_str().unwrap().to_owned());
        }
        assert_eq!(jobs.submit(submit()).await.unwrap_err().code, "busy");
        for id in ids {
            jobs.delete(&id).unwrap();
        }
        let _all_slots = timeout(Duration::from_secs(2), jobs.capacity.acquire_many(4))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    }
}
