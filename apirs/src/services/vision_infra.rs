//! The object storage and broker seams of vision (`src/storage`, `src/messaging`).
// ponytail: in-memory only, the mirror of the Python test fakes; S3 (RustFS) and AMQP backends to come.

use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use serde_json::{Value, json};
use uuid::Uuid;

pub const BUCKET_VISION: &str = "vision";

pub fn screen_key(import_id: Uuid, job_id: Uuid) -> String {
    format!("imports/{import_id}/{job_id}/screen.png")
}

pub fn import_prefix(import_id: Uuid) -> String {
    format!("imports/{import_id}/")
}

pub struct StoredObject {
    pub data: Vec<u8>,
    pub content_type: String,
}

/// Keyed by object key alone, like the Python fake: the bucket is not part of the address.
#[derive(Default)]
pub struct Infra {
    pub objects: BTreeMap<String, StoredObject>,
    pub published: Vec<Value>,
    pub fail_next: bool,
}

static INFRA: LazyLock<Mutex<Infra>> = LazyLock::new(Mutex::default);

pub fn infra() -> MutexGuard<'static, Infra> {
    INFRA.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn put_bytes(key: &str, data: Vec<u8>, content_type: &str) {
    infra().objects.insert(
        key.to_owned(),
        StoredObject {
            data,
            content_type: content_type.to_owned(),
        },
    );
}

/// `None` when the source is missing (the Python fake raises a `KeyError`).
pub fn copy_object(src_key: &str, dst_key: &str) -> Option<()> {
    let mut infra = infra();
    let source = infra.objects.get(src_key)?;
    let copy = StoredObject {
        data: source.data.clone(),
        content_type: source.content_type.clone(),
    };
    infra.objects.insert(dst_key.to_owned(), copy);
    drop(infra);
    Some(())
}

pub fn delete_prefix(prefix: &str) {
    infra().objects.retain(|key, _| !key.starts_with(prefix));
}

pub fn presigned_put_url(bucket: &str, key: &str, expires_in: i64) -> String {
    format!("https://s3.test/{bucket}/{key}?exp={expires_in}")
}

pub fn presigned_get_url(bucket: &str, key: &str, expires_in: i64) -> String {
    format!("https://s3.test/get/{bucket}/{key}?exp={expires_in}")
}

/// `(size, content type)` of an object, or `None` when it was never uploaded.
pub fn stat_object(key: &str) -> Option<(usize, String)> {
    infra()
        .objects
        .get(key)
        .map(|o| (o.data.len(), o.content_type.clone()))
}

pub fn head_bytes(key: &str, length: usize) -> Vec<u8> {
    infra()
        .objects
        .get(key)
        .map_or_else(Vec::new, |o| o.data.iter().take(length).copied().collect())
}

/// `VisionPublisher.publish_job`; `false` when the broker refuses.
pub fn publish_job(job_id: Uuid, import_id: Uuid, object_key: &str) -> bool {
    let mut infra = infra();
    if infra.fail_next {
        infra.fail_next = false;
        return false;
    }
    infra.published.push(json!({
        "job_id": job_id,
        "import_id": import_id,
        "bucket": BUCKET_VISION,
        "object_key": object_key,
    }));
    drop(infra);
    true
}
