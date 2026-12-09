use std::io::Cursor;
use std::num::NonZero;
use std::time::Duration;
use rodio::{Decoder, Player};
use crate::engine::{AudioSystem, MusicTrack, assets};

//------------[Verify Music Resumes from Exact Paused Position Without Restarting]-------------------
#[test]
fn test_music_pause_resume_position() {
    // 1. Headless AudioSystem keeps the active track and resumes in place when unpaused or re-requested
    let mut audio = AudioSystem::new_headless();
    audio.play_music(MusicTrack::Level);
    assert_eq!(audio.current_track(), Some(MusicTrack::Level));
    assert!(!audio.is_music_paused());

    audio.set_music_paused(true);
    assert_eq!(audio.current_track(), Some(MusicTrack::Level));
    assert!(audio.is_music_paused());

    // Requesting the same track while paused resumes it instead of restarting or staying paused
    audio.play_music(MusicTrack::Level);
    assert_eq!(audio.current_track(), Some(MusicTrack::Level));
    assert!(!audio.is_music_paused());

    // 2. Real rodio Player + LoopedDecoder on level.ogg preserves sample position across pause/resume
    let level_bytes = assets::load_bytes("assets/audio/music/level.ogg")
        .expect("level.ogg should load from disk or embedded bundle");
    let looped = Decoder::new_looped(Cursor::new(level_bytes))
        .expect("level.ogg should decode with Decoder::new_looped");

    let (mixer, mut rx) =
        rodio::mixer::mixer(NonZero::new(2).unwrap(), NonZero::new(48000).unwrap());
    let (player, queue_rx) = Player::new();
    player.append(looped);
    mixer.add(queue_rx);

    // Advance playback ~0.5 s (48000 stereo samples) and record current position
    let mut active_non_zero = false;
    for _ in 0..48000 {
        if rx.next().unwrap_or(0.0).abs() > 1e-4 {
            active_non_zero = true;
        }
    }
    assert!(active_non_zero, "level music should output audible samples before pause");
    let pos_before_pause = player.get_pos();
    assert!(
        pos_before_pause >= Duration::from_millis(250),
        "expected playback position to advance before pause, got {:?}",
        pos_before_pause
    );

    // Pause playback and drain samples to allow periodic_access (5 ms) to settle into silence
    player.pause();
    for _ in 0..4096 {
        let _ = rx.next();
    }
    let pos_paused_start = player.get_pos();
    let mut silent_samples = true;
    for _ in 0..24000 {
        if rx.next().unwrap_or(0.0).abs() > 1e-6 {
            silent_samples = false;
        }
    }
    let pos_paused_end = player.get_pos();
    assert!(silent_samples, "paused music player should output silence");
    assert_eq!(
        pos_paused_start, pos_paused_end,
        "paused playback position must stay frozen while paused"
    );

    // Resume playback and confirm audio continues forward from the paused position (never resetting to 0)
    player.play();
    let mut resumed_non_zero = false;
    for _ in 0..48000 {
        if rx.next().unwrap_or(0.0).abs() > 1e-4 {
            resumed_non_zero = true;
        }
    }
    let pos_after_resume = player.get_pos();
    assert!(resumed_non_zero, "resumed music player should output audible samples");
    assert!(
        pos_after_resume > pos_paused_end + Duration::from_millis(200),
        "expected resumed playback to advance past paused position {:?}, got {:?}",
        pos_paused_end,
        pos_after_resume
    );
}
