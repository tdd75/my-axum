use async_trait::async_trait;
use color_eyre::eyre;

#[derive(Debug, Clone)]
pub enum ProducerConfig {
    Redis {
        url: String,
        default_channel: String,
    },
}

impl ProducerConfig {
    pub fn redis(url: String, default_channel: String) -> Self {
        ProducerConfig::Redis {
            url,
            default_channel,
        }
    }
}

#[async_trait]
pub trait MessageProducer: Send + Sync {
    async fn publish_event_json(
        &self,
        event_json: &str,
        destination: Option<&str>,
    ) -> eyre::Result<()>;
}
