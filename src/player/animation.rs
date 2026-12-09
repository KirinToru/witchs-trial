//! Player visual animation state selection and per-frame timer advancement.

use super::{Player, PlayerState, RUN_ANIM_SPEED_THRESHOLD};

impl Player {
    //------------[Resolve active animation state by priority and advance frame]-------------------
    pub(super) fn update_animation(
        &mut self,
        dt: f32,
        prev_state: PlayerState,
        is_wall_sliding: bool,
    ) {
        self.state = match (
            self.dash_freeze_timer > 0.0,
            self.dash_timer > 0.0,
            self.grounded,
        ) {
            (true, _, _) => PlayerState::DashFreeze,
            (false, true, _) => PlayerState::Dash,
            (false, false, false) => match (
                is_wall_sliding || self.wall_slide_timer > 0.0,
                self.vel.y < 0.0,
                self.jump_prep_timer > 0.0,
            ) {
                (true, _, _) => PlayerState::WallSlide,
                (false, true, true) => PlayerState::JumpPrep,
                (false, true, false) => PlayerState::Jump,
                (false, false, _) => PlayerState::Fall,
            },
            (false, false, true) => match (
                self.is_pushing_crate,
                self.vel.x.abs() >= RUN_ANIM_SPEED_THRESHOLD,
                self.vel.x.abs() > 10.0,
            ) {
                (true, _, _) => PlayerState::Push,
                (false, true, _) => PlayerState::Run,
                (false, false, true) => PlayerState::Walk,
                (false, false, false) => PlayerState::Idle,
            },
        };

        // Reset animation timer and frame on state transition to prevent timing carryover
        if self.state != prev_state {
            self.anim_timer = 0.0;
            self.anim_frame = 0;
        }

        // Advance sprite animation using per-frame durations (non-looping states hold final frame)
        let frame_count = self.state.frame_count();
        let loops = self.state.loops();
        self.anim_timer += dt;
        loop {
            if !loops && self.anim_frame + 1 >= frame_count {
                self.anim_timer = 0.0;
                break;
            }
            let (_, _, current_frame_duration) = self.state.frame_params(self.anim_frame);
            if self.anim_timer < current_frame_duration {
                break;
            }
            self.anim_timer -= current_frame_duration;
            if loops {
                self.anim_frame = (self.anim_frame + 1) % frame_count;
            } else {
                self.anim_frame = (self.anim_frame + 1).min(frame_count - 1);
            }
        }
        if self.anim_frame >= frame_count {
            self.anim_frame = if loops { 0 } else { frame_count - 1 };
        }
    }
}
