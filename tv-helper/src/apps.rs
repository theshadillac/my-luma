//! Closing an app completely: Lume's "Restart app" (a black screen on launch is usually the app's
//! suspended instance coming back, which a cold start clears) and Home integration's closing of
//! Lume's own normal instance (`home::Home::close_normal`). One accepted `closeByAppId` and a
//! bounded wait until SAM no longer lists the app as running.
use crate::{
    Result, accepted,
    system::{self, System},
    valid_app_id,
};
use serde_json::json;

const SAM: &str = "com.webos.applicationManager";
/// How many `System::pause`s (a second each on the TV) a closed app is given to leave SAM's list.
pub const WAIT: usize = 5;

/// Why [`close_app`] did not leave the app closed.
#[derive(Debug, PartialEq, Eq)]
pub enum CloseError {
    /// SAM refused the close and still lists the app (its reply, or the failed call).
    Refused(String),
    /// SAM accepted the close but still listed the app after [`WAIT`] pauses.
    StillRunning,
    /// The running list could not be read, or the identifier is not an app id.
    Failed(String),
}

impl std::fmt::Display for CloseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(error) | Self::Failed(error) => f.write_str(error),
            Self::StillRunning => f.write_str("the app is still running after closeByAppId"),
        }
    }
}

/// Is `id` in SAM's running list?
pub fn running(system: &impl System, id: &str) -> Result<bool> {
    let reply = accepted(system::luna(system, SAM, "running", &json!({}))?)?;
    Ok(reply["running"]
        .as_array()
        .is_some_and(|apps| apps.iter().any(|app| app["id"] == id)))
}

/// Close `id` and wait until SAM no longer lists it. An app that is not running is left alone; a
/// refused close still counts when the app is gone anyway (it closed by itself in between).
pub fn close_app(system: &impl System, id: &str) -> std::result::Result<(), CloseError> {
    if !valid_app_id(id) {
        return Err(CloseError::Failed("Invalid application identifier".into()));
    }
    let running = |system: &_| running(system, id).map_err(CloseError::Failed);
    if !running(system)? {
        return Ok(());
    }
    if let Err(error) =
        system::luna(system, SAM, "closeByAppId", &json!({"id": id})).and_then(accepted)
    {
        return if running(system)? {
            Err(CloseError::Refused(error))
        } else {
            Ok(())
        };
    }
    for i in 0..=WAIT {
        if !running(system)? {
            return Ok(());
        }
        if i < WAIT {
            system.pause();
        }
    }
    Err(CloseError::StillRunning)
}

/// [`close_app`] with its reason as text, for Lume's Restart app.
pub fn close(system: &impl System, id: &str) -> Result<()> {
    close_app(system, id).map_err(|error| error.to_string())
}
