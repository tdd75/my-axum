use std::io::{self, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use tracing::{Level, Metadata};
use tracing_subscriber::fmt::MakeWriter;

type Sender = mpsc::SyncSender<Option<Vec<u8>>>;
type Output = dyn Fn(&[u8]) -> io::Result<()> + Send + Sync;

/// Bounded queue for one destination. The same output handles synchronous overflow.
pub struct LogWriter {
    sender: Sender,
    output: Arc<Output>,
    dropped: Arc<AtomicU64>,
    counter: opentelemetry::metrics::Counter<u64>,
    destination: &'static str,
}

pub struct LogGuard {
    sender: Sender,
    worker: Option<thread::JoinHandle<()>>,
    dropped: Arc<AtomicU64>,
}

impl LogGuard {
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }
}

impl Drop for LogGuard {
    fn drop(&mut self) {
        // The global subscriber can outlive main, so sender disconnection isn't enough.
        let _ = self.sender.send(None);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

impl LogWriter {
    pub fn new(
        destination: &'static str,
        capacity: usize,
        output: impl Fn(&[u8]) -> io::Result<()> + Send + Sync + 'static,
    ) -> (Self, LogGuard) {
        let (sender, receiver) = mpsc::sync_channel::<Option<Vec<u8>>>(capacity);
        let output: Arc<Output> = Arc::new(output);
        let sink = output.clone();
        let dropped = Arc::new(AtomicU64::new(0));
        let worker = thread::spawn(move || {
            while let Ok(Some(line)) = receiver.recv() {
                let _ = sink(&line);
            }
        });
        let guard = LogGuard {
            sender: sender.clone(),
            worker: Some(worker),
            dropped: dropped.clone(),
        };
        let counter = opentelemetry::global::meter("my_axum")
            .u64_counter("logs.dropped")
            .build();
        (
            Self {
                sender,
                output,
                dropped,
                counter,
                destination,
            },
            guard,
        )
    }
}

pub struct EventWriter<'a> {
    writer: &'a LogWriter,
    important: bool,
}

impl<'a> MakeWriter<'a> for LogWriter {
    type Writer = EventWriter<'a>;

    fn make_writer(&'a self) -> Self::Writer {
        EventWriter {
            writer: self,
            important: true,
        }
    }

    fn make_writer_for(&'a self, meta: &Metadata<'_>) -> Self::Writer {
        EventWriter {
            writer: self,
            important: *meta.level() <= Level::WARN,
        }
    }
}

impl Write for EventWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.writer.sender.try_send(Some(buf.to_vec())).is_err() {
            if self.important {
                (self.writer.output)(buf)?;
            } else {
                self.writer.dropped.fetch_add(1, Ordering::Relaxed);
                self.writer.counter.add(
                    1,
                    &[opentelemetry::KeyValue::new(
                        "destination",
                        self.writer.destination,
                    )],
                );
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
