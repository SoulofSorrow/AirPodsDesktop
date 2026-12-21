//! Pauses and resumes media through the Windows media sessions (`GlobalSystemMediaTransport
//! Controls`), which browsers and most players register.

use std::sync::Mutex;

use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession, GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};

use crate::Result;

/// Remembers which sessions it paused, so that only those are resumed.
#[derive(Default)]
pub struct MediaController {
    paused: Mutex<Vec<String>>,
}

fn sessions() -> Result<Vec<GlobalSystemMediaTransportControlsSession>> {
    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.get()?;
    Ok(manager.GetSessions()?.into_iter().collect())
}

fn is_playing(session: &GlobalSystemMediaTransportControlsSession) -> bool {
    session
        .GetPlaybackInfo()
        .and_then(|info| info.PlaybackStatus())
        .is_ok_and(|status| status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
}

fn app_id(session: &GlobalSystemMediaTransportControlsSession) -> String {
    session.SourceAppUserModelId().map(|id| id.to_string()).unwrap_or_default()
}

impl MediaController {
    /// Pauses every playing session.
    pub fn pause(&self) -> Result<()> {
        let mut paused = self.paused.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let sessions = sessions()?;
        if !sessions.iter().any(is_playing) {
            let seen: Vec<String> = sessions.iter().map(app_id).collect();
            if seen.is_empty() {
                log::info!("Nothing to pause: no media session is registered with Windows.");
            } else {
                log::info!("Nothing to pause: no media session is playing ({}).", seen.join(", "));
            }
            return Ok(());
        }
        for session in sessions {
            if !is_playing(&session) {
                continue;
            }
            let id = app_id(&session);
            match session.TryPauseAsync().and_then(|operation| operation.get()) {
                Ok(true) => {
                    log::info!("Paused media session {id}.");
                    if !paused.contains(&id) {
                        paused.push(id);
                    }
                }
                Ok(false) => log::warn!("Media session {id} refused to pause."),
                Err(error) => log::warn!("Pausing media session {id} failed: {error}"),
            }
        }
        Ok(())
    }

    /// Drops the sessions paused by [`Self::pause`] without resuming them.
    pub fn forget(&self) {
        self.paused.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();
    }

    /// Resumes the sessions paused by [`Self::pause`].
    pub fn resume(&self) -> Result<()> {
        let ids = std::mem::take(&mut *self.paused.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
        if ids.is_empty() {
            return Ok(());
        }
        for session in sessions()? {
            let id = app_id(&session);
            if !ids.contains(&id) || is_playing(&session) {
                continue;
            }
            match session.TryPlayAsync().and_then(|operation| operation.get()) {
                Ok(true) => log::info!("Resumed media session {id}."),
                Ok(false) => log::warn!("Media session {id} refused to play."),
                Err(error) => log::warn!("Resuming media session {id} failed: {error}"),
            }
        }
        Ok(())
    }
}
