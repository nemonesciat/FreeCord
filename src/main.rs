use axum::{
    Json, Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    routing::post,
};
use ed25519_dalek::{Signature, VerifyingKey};
use freecord::store::Store;
use serde_json::Value;
mod media;
use media::Media;
use std::{
    env,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Clone)]
struct App {
    key: VerifyingKey,
    store: Arc<Mutex<Store>>,
    media: Media,
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}
fn verify(key: &VerifyingKey, headers: &HeaderMap, body: &[u8], clock: u64) -> Option<()> {
    let stamp = headers.get("x-signature-timestamp")?.to_str().ok()?;
    if stamp.parse::<u64>().ok()?.abs_diff(clock) > 300 {
        return None;
    }
    let sig = hex::decode(headers.get("x-signature-ed25519")?.as_bytes()).ok()?;
    key.verify_strict(
        &[stamp.as_bytes(), body].concat(),
        &Signature::from_slice(&sig).ok()?,
    )
    .ok()
}
async fn interaction(
    State(app): State<App>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Value>, StatusCode> {
    verify(&app.key, &headers, &body, now()).ok_or(StatusCode::UNAUTHORIZED)?;
    let request = serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_REQUEST)?;
    let store = app.store.clone();
    let (reply, job) = tokio::task::spawn_blocking(move || {
        let mut store = store.lock().unwrap();
        let mut reply = store.handle(&request, now())?;
        // A picture is optional: never fail the panel over it.
        let job = media::plan(&store, &request, &mut reply).unwrap_or_else(|e| {
            eprintln!("Panel image error: {e}");
            None
        });
        Ok::<_, Box<dyn std::error::Error + Send + Sync>>((reply, job))
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .map_err(|e| {
        eprintln!("Store error: {e}");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    if let Some(job) = job {
        app.media.spawn(job);
    }
    Ok(Json(reply))
}
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let bytes = hex::decode(env::var("DISCORD_PUBLIC_KEY").map_err(|_| "Set DISCORD_PUBLIC_KEY")?)?;
    let key = VerifyingKey::from_bytes(bytes.as_slice().try_into()?)?;
    let store = Arc::new(Mutex::new(Store::open(
        &env::var("FREECORD_DB").unwrap_or("freecord.sqlite".into()),
    )?));
    let app = App {
        key,
        store: store.clone(),
        media: Media::new(
            env::var("FREECORD_DISCORD_API").unwrap_or("https://discord.com/api/v10".into()),
            store.clone(),
        )?,
    };
    let listener =
        tokio::net::TcpListener::bind(env::var("FREECORD_BIND").unwrap_or("127.0.0.1:3000".into()))
            .await?;
    eprintln!("Listening on {}", listener.local_addr()?);
    std::thread::spawn(move || {
        loop {
            if let Err(e) = store.lock().unwrap().tick(now()) {
                eprintln!("Scheduler error: {e}")
            }
            std::thread::sleep(Duration::from_secs(15));
        }
    });
    axum::serve(
        listener,
        Router::new()
            .route("/interactions", post(interaction))
            .with_state(app),
    )
    .await?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    #[test]
    fn discord_signature() {
        let key = SigningKey::from_bytes(&[7; 32]);
        let mut headers = HeaderMap::new();
        headers.insert("x-signature-timestamp", "120".parse().unwrap());
        let signature = key.sign(b"120ping");
        headers.insert(
            "x-signature-ed25519",
            hex::encode(signature.to_bytes()).parse().unwrap(),
        );
        let check =
            |body: &[u8], time| verify(&key.verifying_key(), &headers, body, time).is_some();
        assert!(check(b"ping", 120));
        assert!(!check(b"modified", 120));
        assert!(!check(b"ping", 421));
    }
}
