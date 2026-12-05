//! Requests for titles not in the library, through the user's Seerr (Overseerr/Jellyseerr)
//! server. Its address and API key live only on the TV, in private files; the key is never
//! shown or logged.
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

/// What Seerr knows of a title.
#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    pub show: bool,
    pub tmdb: u64,
    pub status: Status,
    /// A show's seasons (not specials), oldest first.
    pub seasons: Vec<u32>,
    /// Seerr's ids of this title's requests that failed (Radarr or Sonarr refused them).
    pub failed: Vec<u64>,
}

/// Seerr's media status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Never requested.
    New,
    /// Requested, waiting for approval or download.
    Requested,
    /// Requested, but the request failed; it can be retried.
    Failed,
    /// Some of it is in the library (seasons of a show).
    Partly,
    /// In the library.
    Available,
}

pub struct Seerr {
    key_path: PathBuf,
    server_path: PathBuf,
    agent: ureq::Agent,
}

impl Seerr {
    pub fn new(preferences_directory: &Path) -> Self {
        Self {
            key_path: preferences_directory.join("seerr-key"),
            server_path: preferences_directory.join("seerr-server"),
            agent: ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(10)))
                .max_redirects(0)
                .http_status_as_error(false)
                .proxy(None)
                .build()
                .new_agent(),
        }
    }

    pub fn has_key(&self) -> bool {
        self.connection().is_some()
    }

    fn connection(&self) -> Option<(String, String)> {
        let key = std::fs::read_to_string(&self.key_path).ok()?;
        let server = std::fs::read_to_string(&self.server_path).ok()?;
        let (key, server) = (key.trim().to_owned(), server.trim().to_owned());
        (valid_key(&key) && valid_server(&server)).then_some((server, key))
    }

    /// Saves (or, when empty, removes) the address and key after checking them with Seerr.
    pub fn set_key(&mut self, key: &str, server: &str) -> Result<(), String> {
        let key = key.trim();
        if key.is_empty() {
            let _ = std::fs::remove_file(&self.key_path);
            let _ = std::fs::remove_file(&self.server_path);
            return Ok(());
        }
        if !valid_key(key) {
            return Err("That doesn't look like a Seerr API key".into());
        }
        let server = server.trim().trim_end_matches('/');
        let server = if server.contains("://") {
            server.to_owned()
        } else if server.contains(':') {
            format!("http://{server}")
        } else {
            format!("http://{server}:5055")
        };
        if !valid_server(&server) {
            return Err("Enter Seerr's address like 10.0.0.15:5055".into());
        }
        // One small call proves both before either is kept.
        self.get(&server, key, "/api/v1/auth/me")?;
        crate::unsplash::write_private(&self.key_path, key.as_bytes())?;
        crate::unsplash::write_private(&self.server_path, server.as_bytes())?;
        Ok(())
    }

    fn get(&self, server: &str, key: &str, path: &str) -> Result<Value, String> {
        let mut response = self
            .agent
            .get(&format!("{server}{path}"))
            .header("X-Api-Key", key)
            .header("Accept", "application/json")
            .call()
            .map_err(|_| "Seerr couldn't be reached")?;
        match response.status().as_u16() {
            200 => {}
            401 | 403 => return Err("Seerr didn't accept the API key".into()),
            404 => return Err("Seerr doesn't know this title".into()),
            code => return Err(format!("Seerr answered {code}")),
        }
        response
            .body_mut()
            .with_config()
            .limit(4 * 1024 * 1024)
            .read_to_string()
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .ok_or_else(|| "Seerr's answer couldn't be read".into())
    }

    /// What Seerr knows of a movie or show.
    pub fn info(&self, show: bool, tmdb: u64) -> Result<Info, String> {
        let (server, key) = self
            .connection()
            .ok_or("Add your Seerr address and API key on the phone page first")?;
        let kind = if show { "tv" } else { "movie" };
        let reply = self.get(&server, &key, &format!("/api/v1/{kind}/{tmdb}"))?;
        Ok(info_of(&reply, show, tmdb))
    }

    /// Sends failed requests again, by Seerr's request ids.
    pub fn retry(&self, requests: &[u64]) -> Result<(), String> {
        let (server, key) = self
            .connection()
            .ok_or("Add your Seerr address and API key on the phone page first")?;
        for id in requests {
            let response = self
                .agent
                .post(&format!("{server}/api/v1/request/{id}/retry"))
                .header("X-Api-Key", &key)
                .header("Accept", "application/json")
                .send_empty()
                .map_err(|_| "Seerr couldn't be reached")?;
            match response.status().as_u16() {
                200 | 201 | 204 => {}
                401 | 403 => return Err("Seerr didn't accept the retry".into()),
                404 => return Err("Seerr no longer has this request".into()),
                code => return Err(format!("Seerr answered {code}")),
            }
        }
        Ok(())
    }

    /// Requests a movie, or a show's seasons (`None` for all of them).
    pub fn request(&self, show: bool, tmdb: u64, seasons: Option<&[u32]>) -> Result<(), String> {
        let (server, key) = self
            .connection()
            .ok_or("Add your Seerr address and API key on the phone page first")?;
        let mut body = serde_json::json!({
            "mediaType": if show { "tv" } else { "movie" },
            "mediaId": tmdb,
        });
        if show {
            body["seasons"] = match seasons {
                Some(seasons) => serde_json::json!(seasons),
                None => serde_json::json!("all"),
            };
        }
        let response = self
            .agent
            .post(&format!("{server}/api/v1/request"))
            .header("X-Api-Key", &key)
            .header("Accept", "application/json")
            .header("Content-Type", "application/json")
            .send(body.to_string())
            .map_err(|_| "Seerr couldn't be reached")?;
        match response.status().as_u16() {
            200 | 201 => Ok(()),
            401 | 403 => Err("Seerr didn't accept the request".into()),
            409 => Err("Seerr already has this request".into()),
            code => Err(format!("Seerr answered {code}")),
        }
    }
}

/// Seerr's movie or show page, read down to what Lume shows.
fn info_of(reply: &Value, show: bool, tmdb: u64) -> Info {
    // Seerr's request statuses: 1 pending, 2 approved, 3 declined, 4 failed, 5 completed.
    let failed: Vec<u64> = reply["mediaInfo"]["requests"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|request| request["status"].as_u64() == Some(4))
        .filter_map(|request| request["id"].as_u64())
        .collect();
    let status = match reply["mediaInfo"]["status"].as_u64() {
        Some(2 | 3) if !failed.is_empty() => Status::Failed,
        Some(2 | 3) => Status::Requested,
        Some(4) => Status::Partly,
        Some(5) => Status::Available,
        _ => Status::New,
    };
    let mut seasons: Vec<u32> = reply["seasons"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|season| season["seasonNumber"].as_u64())
        .filter(|number| (1..1000).contains(number))
        .map(|number| number as u32)
        .collect();
    seasons.sort_unstable();
    seasons.dedup();
    Info {
        show,
        tmdb,
        status,
        seasons,
        failed,
    }
}

fn valid_key(key: &str) -> bool {
    (16..=200).contains(&key.len())
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_=+/".contains(c))
}

fn valid_server(server: &str) -> bool {
    let Some(rest) = server
        .strip_prefix("http://")
        .or_else(|| server.strip_prefix("https://"))
    else {
        return false;
    };
    rest.len() <= 100
        && !rest.is_empty()
        && rest
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-:[]".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seerr_pages_read_down_to_status_and_seasons() {
        let movie = serde_json::json!({"id": 508, "mediaInfo": {"status": 5}});
        assert_eq!(info_of(&movie, false, 508).status, Status::Available);
        assert_eq!(
            info_of(&serde_json::json!({"id": 508}), false, 508).status,
            Status::New
        );
        let show = serde_json::json!({
            "mediaInfo": {"status": 3},
            "seasons": [{"seasonNumber": 0}, {"seasonNumber": 2}, {"seasonNumber": 1}],
        });
        let info = info_of(&show, true, 1399);
        assert_eq!(info.status, Status::Requested);
        assert_eq!(info.seasons, vec![1, 2]);
        assert!(info.failed.is_empty());
        // A request Radarr refused: Failed, with its id to retry.
        let refused = serde_json::json!({"mediaInfo": {"status": 3, "requests": [
            {"id": 41, "status": 2}, {"id": 42, "status": 4}
        ]}});
        let info = info_of(&refused, false, 508);
        assert_eq!(info.status, Status::Failed);
        assert_eq!(info.failed, vec![42]);
        assert!(valid_server("http://10.0.0.15:5055"));
        assert!(!valid_server("ftp://x"));
        assert!(valid_key("MTY5MjQ4MzQ1NjEyMzQ1Njc4OTAxMjM0NTY="));
        assert!(!valid_key("short"));
    }
}

#[cfg(test)]
mod live {
    /// Against /tmp/g/fakeseerr/seerr.py: `cargo test seerr_fake -- --ignored`.
    #[test]
    #[ignore]
    fn seerr_fake() {
        let directory = std::env::temp_dir().join("lume-seerr-test");
        let _ = std::fs::create_dir_all(&directory);
        let mut seerr = super::Seerr::new(&directory);
        assert!(
            seerr
                .set_key("wrongwrongwrongwrong", "127.0.0.1:5056")
                .is_err()
        );
        assert!(!seerr.has_key());
        seerr
            .set_key("testkeytestkeytestkey1234", "127.0.0.1:5056")
            .unwrap();
        assert!(seerr.has_key());
        let show = seerr.info(true, 1399).unwrap();
        assert_eq!(show.status, super::Status::Partly);
        assert_eq!(show.seasons, vec![1, 8]);
        assert_eq!(seerr.info(false, 508).unwrap().status, super::Status::New);
        seerr.request(true, 1399, Some(&[8])).unwrap();
        let sent = std::fs::read_to_string("/tmp/g/fakeseerr/last.json").unwrap();
        assert_eq!(sent, r#"{"mediaId":1399,"mediaType":"tv","seasons":[8]}"#);
        seerr.request(false, 508, None).unwrap();
        let sent = std::fs::read_to_string("/tmp/g/fakeseerr/last.json").unwrap();
        assert_eq!(sent, r#"{"mediaId":508,"mediaType":"movie"}"#);
        seerr.request(true, 1399, None).unwrap();
        let sent = std::fs::read_to_string("/tmp/g/fakeseerr/last.json").unwrap();
        assert_eq!(sent, r#"{"mediaId":1399,"mediaType":"tv","seasons":"all"}"#);
        seerr.set_key("", "").unwrap();
        assert!(!seerr.has_key());
        let _ = std::fs::remove_dir_all(directory);
    }
}
