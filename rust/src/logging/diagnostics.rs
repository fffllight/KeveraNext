use std::{
    io::{self, Write},
    sync::{Arc, OnceLock, RwLock, Weak},
};

use tracing::Metadata;
use tracing_subscriber::{Layer, fmt::MakeWriter, layer::SubscriberExt};

use super::LogStore;
use crate::error::CoreError;

// One process-wide subscriber, rebound only when the Android app opens a new Core.
// Tests use a scoped subscriber and do not install process-wide handlers.
static TARGET: OnceLock<Arc<RwLock<Weak<LogStore>>>> = OnceLock::new();

pub(super) fn install(store: &Arc<LogStore>) -> Result<(), CoreError> {
    if let Some(target) = TARGET.get() {
        *target
            .write()
            .map_err(|_| CoreError::internal("diagnostic target lock poisoned"))? =
            Arc::downgrade(store);
        return Ok(());
    }
    let target = Arc::new(RwLock::new(Arc::downgrade(store)));
    let subscriber = tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .without_time()
            .with_writer(LogWriter(Arc::clone(&target)))
            .with_filter(tracing_subscriber::filter::filter_fn(|metadata| {
                metadata
                    .module_path()
                    .is_some_and(|path| path.starts_with("kevera_core"))
                    && *metadata.level() <= tracing::Level::DEBUG
            })),
    );
    tracing::subscriber::set_global_default(subscriber).map_err(|error| {
        CoreError::internal(format!("could not install Rust diagnostics: {error}"))
    })?;
    let _ = TARGET.set(Arc::clone(&target));
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(store) = target.read().ok().and_then(|target| target.upgrade()) {
            // A panic may originate while the normal writer lock is held.
            // Commit a separate atomic record without acquiring that lock.
            let message = format!("{info}\n{}", std::backtrace::Backtrace::force_capture());
            let _ = store.append_emergency("Rust panic", &message);
        }
        previous(info);
    }));
    Ok(())
}

#[derive(Clone)]
struct LogWriter(Arc<RwLock<Weak<LogStore>>>);

impl<'a> MakeWriter<'a> for LogWriter {
    type Writer = EventWriter;

    fn make_writer(&'a self) -> Self::Writer {
        EventWriter {
            store: self.0.read().ok().and_then(|target| target.upgrade()),
            level: "info",
            source: "Rust".to_owned(),
            bytes: Vec::new(),
        }
    }

    fn make_writer_for(&'a self, metadata: &Metadata<'_>) -> Self::Writer {
        let mut writer = self.make_writer();
        writer.level = metadata.level().as_str();
        writer.source = metadata.target().to_owned();
        writer
    }
}

struct EventWriter {
    store: Option<Arc<LogStore>>,
    level: &'static str,
    source: String,
    bytes: Vec<u8>,
}

impl Write for EventWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Drop for EventWriter {
    fn drop(&mut self) {
        if let Some(store) = &self.store {
            store.append_application_best_effort(
                self.level,
                &self.source,
                &String::from_utf8_lossy(&self.bytes),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logging::{LogCategory, LoggingSettings};

    #[test]
    fn records_rust_warning_with_span_identity() {
        let directory = tempfile::tempdir().unwrap();
        let store = Arc::new(LogStore::new(directory.path(), LoggingSettings::default()));
        let writer = LogWriter(Arc::new(RwLock::new(Arc::downgrade(&store))));
        let subscriber = tracing_subscriber::registry().with(
            tracing_subscriber::fmt::layer()
                .without_time()
                .with_writer(writer),
        );
        tracing::subscriber::with_default(subscriber, || {
            let span = tracing::info_span!("generation", generation_id = "g-1");
            let _entered = span.enter();
            tracing::warn!("storage write failed with sk-privatekey");
        });
        let entries = store.list(LogCategory::Application, 10).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].level, "warning");
        let text = entries[0].details.as_ref().unwrap();
        assert!(text.contains("g-1"));
        assert!(text.contains("storage write failed"));
        assert!(!text.contains("sk-privatekey"));
    }
}
