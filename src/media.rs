//! Attaches the seat's isometric turn GIF to its panel.
//!
//! The text panel is still the interaction response. Rendering takes seconds, so the GIF is
//! added afterwards by editing that message through the interaction webhook.
use freecord::{Replay, iso, store::Store};
use reqwest::{StatusCode, multipart};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::{OnceCell, Semaphore};

type Cell = Arc<OnceCell<Vec<u8>>>;
type Error = Box<dyn std::error::Error + Send + Sync>;

#[derive(Clone)]
pub struct Media {
    api: Arc<str>,
    http: reqwest::Client,
    store: Arc<Mutex<Store>>,
    cache: Arc<Mutex<HashMap<String, Cell>>>,
    renders: Arc<Semaphore>,
}

pub struct Job {
    channel: String,
    user: String,
    application: String,
    token: String,
    name: String,
    replay: Replay,
}

/// Decide what the panel in `reply` needs. Clears a stale attachment in place, or returns
/// a job when a GIF has to be uploaded.
pub fn plan(store: &Store, request: &Value, reply: &mut Value) -> Result<Option<Job>, Error> {
    let data = &reply["data"];
    if !data["components"].is_array() {
        return Ok(None); // Ping, or a standalone notice.
    }
    let shown = request["message"]["attachments"].as_array();
    let (Some(channel), Some(user)) = (
        request["channel_id"].as_str(),
        request["member"]["user"]["id"].as_str(),
    ) else {
        return Ok(None);
    };
    let Some((name, replay)) = store.media_for(channel, user)? else {
        if reply["type"] == 7 && shown.is_some_and(|a| !a.is_empty()) {
            reply["data"]["attachments"] = json!([]);
        }
        return Ok(None);
    };
    if shown.is_some_and(|a| a.iter().any(|f| f["filename"] == name.as_str())) {
        return Ok(None); // Already on the message; arrow presses land here.
    }
    let (Some(application), Some(token)) = (
        request["application_id"].as_str(),
        request["token"].as_str(),
    ) else {
        return Ok(None);
    };
    Ok(Some(Job {
        channel: channel.into(),
        user: user.into(),
        application: application.into(),
        token: token.into(),
        name,
        replay,
    }))
}

impl Media {
    pub fn new(api: String, store: Arc<Mutex<Store>>) -> Result<Self, Error> {
        Ok(Self {
            api: api.into(),
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(30))
                .build()?,
            store,
            cache: Arc::default(),
            renders: Arc::new(Semaphore::new(1)),
        })
    }

    pub fn spawn(&self, job: Job) {
        let media = self.clone();
        tokio::spawn(async move {
            if let Err(e) = media.run(job).await {
                eprintln!("Panel image error: {e}");
            }
        });
    }

    async fn run(&self, job: Job) -> Result<(), Error> {
        let cell = {
            let mut cache = self.cache.lock().unwrap();
            if cache.len() >= 32 && !cache.contains_key(&job.name) {
                cache.clear();
            }
            cache.entry(job.name.clone()).or_default().clone()
        };
        let gif = cell
            .get_or_try_init(|| async {
                let _permit = self.renders.acquire().await?;
                let replay = job.replay.clone();
                let gif = tokio::task::spawn_blocking(move || iso::gif(&replay)).await?;
                Ok::<_, Error>(gif.ok_or("replay did not render")?)
            })
            .await?
            .clone();

        let url = format!(
            "{}/webhooks/{}/{}/messages/@original",
            self.api, job.application, job.token
        );
        let payload = json!({"attachments":[{"id":0,"filename":job.name}]}).to_string();
        for attempt in 0..4 {
            // The turn may have moved on while we rendered or waited.
            let (store, channel, user) =
                (self.store.clone(), job.channel.clone(), job.user.clone());
            let current = tokio::task::spawn_blocking(move || {
                store.lock().unwrap().media_for(&channel, &user)
            })
            .await??;
            if current.is_none_or(|(name, _)| name != job.name) {
                return Ok(());
            }
            let file = multipart::Part::bytes(gif.clone())
                .file_name(job.name.clone())
                .mime_str("image/gif")?;
            let form = multipart::Form::new()
                .text("payload_json", payload.clone())
                .part("files[0]", file);
            // The URL carries the interaction token, so keep it out of errors.
            let response = self
                .http
                .patch(&url)
                .multipart(form)
                .send()
                .await
                .map_err(|e| e.without_url())?;
            match response.status() {
                s if s.is_success() => return Ok(()),
                // 404: our edit can beat Discord to registering the original response.
                StatusCode::NOT_FOUND | StatusCode::TOO_MANY_REQUESTS if attempt < 3 => {
                    tokio::time::sleep(Duration::from_secs(1 << attempt)).await;
                }
                s => return Err(format!("Discord returned {s}").into()),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(store: &mut Store, button: &str, shown: Value) -> (Value, Option<Job>) {
        let request = json!({
            "type": if button.is_empty() { 2 } else { 3 }, "id": "123", "channel_id": "9",
            "application_id": "app", "token": "tok", "member": {"user": {"id": "1"}},
            "message": {"attachments": shown},
            "data": {"name": "freecord", "custom_id": button},
        });
        let mut reply = store.handle(&request, 0).unwrap();
        let job = plan(store, &request, &mut reply).unwrap();
        (reply, job)
    }

    #[test]
    fn uploads_only_when_the_picture_changes() {
        let mut store = Store::open(":memory:").unwrap();
        let (_, job) = press(&mut store, "", json!([]));
        assert!(job.is_none(), "a lobby has no map");
        let join = json!({"type":3,"id":"2","channel_id":"9","member":{"user":{"id":"2"}},
            "data":{"custom_id":"123:2:lobby:join"}});
        store.handle(&join, 0).unwrap();

        let (_, job) = press(&mut store, "123:1:lobby:start", json!([]));
        let name = job
            .expect("starting the game attaches the opening map")
            .name;
        let shown = json!([{ "filename": name }]);
        let (_, job) = press(&mut store, "123:1:0:north", shown);
        assert!(job.is_none(), "editing a draft keeps the same attachment");
    }

    #[test]
    fn leaving_the_map_clears_it() {
        let mut store = Store::open(":memory:").unwrap();
        press(&mut store, "", json!([]));
        let (reply, job) = press(
            &mut store,
            "123:1:lobby:refresh",
            json!([{"filename":"old.gif"}]),
        );
        assert!(job.is_none());
        assert_eq!(reply["data"]["attachments"], json!([]));
    }
}
