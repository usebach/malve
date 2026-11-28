//! What the interface and the background program say to each other: one line
//! of JSON per request and one per reply. The transport is the platform's.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Request {
    Status,
    /// Save the replay buffer, or only about its last `seconds`.
    Save {
        seconds: Option<u64>,
    },
    /// Turn the replay buffer on or off.
    Replay {
        on: bool,
    },
    /// Start or stop a recording of everything.
    Record {
        on: bool,
    },
    /// Change how long the replay buffer is, and remember it.
    Length {
        seconds: u64,
    },
    /// Read the config file again and apply it.
    Reload,
    Quit,
}

/// The state of the background program.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Status {
    pub replay_on: bool,
    pub buffered_seconds: f64,
    pub window_seconds: u64,
    pub footage_bytes: u64,
    pub memory_bytes: u64,
    pub limited_by_memory: bool,
    /// Length of the running recording.
    pub recording_seconds: Option<f64>,
    /// Size, rate and codec of what is being captured.
    pub video: Option<String>,
    pub dropped_frames: u64,
    pub last_saved: Option<PathBuf>,
    /// Counts saved files, so the interface notices new ones.
    pub saved_count: u64,
    /// The last problem, as a sentence.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reply {
    /// Why the request could not be carried out.
    pub error: Option<String>,
    pub status: Status,
}

/// One message as a line, ready to send.
pub fn encode(message: &impl Serialize) -> String {
    let mut line = serde_json::to_string(message).unwrap_or_default();
    line.push('\n');
    line
}

pub fn decode<'a, T: Deserialize<'a>>(line: &'a str) -> Result<T, String> {
    serde_json::from_str(line.trim()).map_err(|_| "Malve sent a message that is not valid.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_survive_the_trip() {
        for request in [
            Request::Status,
            Request::Save { seconds: Some(15) },
            Request::Record { on: true },
            Request::Quit,
        ] {
            let line = encode(&request);
            assert_eq!(line.matches('\n').count(), 1);
            assert_eq!(decode::<Request>(&line), Ok(request));
        }
        assert!(decode::<Request>("{\"command\":\"format_disk\"}").is_err());
    }
}
