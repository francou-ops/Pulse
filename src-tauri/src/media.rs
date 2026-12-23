use crate::models::Song;

pub enum OsMediaAction {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    SeekTo(f64),
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod desktop {
    use super::*;
    use souvlaki::{
        MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition,
        PlatformConfig,
    };
    use std::time::Duration;

    pub struct OsMediaController {
        controls: Option<MediaControls>,
    }

    impl OsMediaController {
        pub fn new<F>(on_action: F) -> Self
        where
            F: Fn(OsMediaAction) + Send + 'static,
        {
            let config = PlatformConfig {
                dbus_name: "pulse_music",
                display_name: "Pulse",
                hwnd: None,
            };

            let controls = match MediaControls::new(config) {
                Ok(mut c) => {
                    let attach_res = c.attach(move |event: MediaControlEvent| match event {
                        MediaControlEvent::Play => on_action(OsMediaAction::Play),
                        MediaControlEvent::Pause => on_action(OsMediaAction::Pause),
                        MediaControlEvent::Toggle => on_action(OsMediaAction::Toggle),
                        MediaControlEvent::Next => on_action(OsMediaAction::Next),
                        MediaControlEvent::Previous => on_action(OsMediaAction::Previous),
                        MediaControlEvent::SetPosition(pos) => {
                            on_action(OsMediaAction::SeekTo(pos.0.as_secs_f64()))
                        }
                        _ => {}
                    });
                    if attach_res.is_ok() {
                        Some(c)
                    } else {
                        None
                    }
                }
                Err(_) => None,
            };

            Self { controls }
        }

        pub fn update_metadata(&mut self, song: Option<&Song>, cover_url: Option<&str>) {
            let Some(controls) = self.controls.as_mut() else {
                return;
            };
            if let Some(s) = song {
                let _ = controls.set_metadata(MediaMetadata {
                    title: Some(&s.title),
                    artist: Some(&s.artist),
                    album: Some(&s.album),
                    duration: if s.duration > 0 {
                        Some(Duration::from_secs(s.duration as u64))
                    } else {
                        None
                    },
                    cover_url,
                });
            } else {
                let _ = controls.set_playback(MediaPlayback::Stopped);
            }
        }

        pub fn update_playback(&mut self, is_playing: bool, position_secs: f64) {
            let Some(controls) = self.controls.as_mut() else {
                return;
            };
            let progress = Some(MediaPosition(Duration::from_secs_f64(
                position_secs.max(0.0),
            )));
            let state = if is_playing {
                MediaPlayback::Playing { progress }
            } else {
                MediaPlayback::Paused { progress }
            };
            let _ = controls.set_playback(state);
        }
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
mod mobile {
    use super::*;

    pub struct OsMediaController;

    impl OsMediaController {
        pub fn new<F>(_on_action: F) -> Self
        where
            F: Fn(OsMediaAction) + Send + 'static,
        {
            Self
        }

        pub fn update_metadata(&mut self, _song: Option<&Song>, _cover_url: Option<&str>) {}

        pub fn update_playback(&mut self, _is_playing: bool, _position_secs: f64) {}
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub use desktop::OsMediaController;

#[cfg(any(target_os = "android", target_os = "ios"))]
pub use mobile::OsMediaController;
