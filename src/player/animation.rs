//! Player visual animation state selection and data-driven per-frame timer advancement.

use super::{Player, PlayerState, RUN_ANIM_SPEED_THRESHOLD};

impl Player {
    //------------[Query active clip frame count from loaded sprites or headless defaults]-------------------
    fn current_frame_count(&self) -> usize {
        if let Some(sprites) = &self.sprites {
            let (clip, _) = sprites.resolve_clip(self.form, self.state);
            clip.meta.frame_count.max(1)
        } else {
            self.state.default_frame_count()
        }
    }

    //------------[Query current frame duration from loaded anim.cfg or headless defaults]-------------------
    fn current_frame_duration(&self, frame: usize) -> f32 {
        if let Some(sprites) = &self.sprites {
            sprites.timings_for(self.form).frame_duration(self.state, frame)
        } else {
            self.default_timings.frame_duration(self.state, frame)
        }
    }

    //------------[Advance animation frame timer for current state using data-driven timings]-------------------
    pub(super) fn advance_animation_frames(&mut self, dt: f32) {
        let frame_count = self.current_frame_count();
        let loops = self.state.loops();
        self.anim_timer += dt;
        loop {
            // Non-looping clips hold their final frame once reached
            if !loops && self.anim_frame + 1 >= frame_count {
                self.anim_timer = 0.0;
                break;
            }
            let current_frame_duration = self.current_frame_duration(self.anim_frame);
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
                self.is_charging_jump,
                self.is_pushing_crate,
                self.vel.x.abs() >= RUN_ANIM_SPEED_THRESHOLD,
                self.vel.x.abs() > 10.0,
            ) {
                (true, _, _, _) => PlayerState::JumpPrep,
                (false, true, _, _) => PlayerState::Push,
                (false, false, true, _) => PlayerState::Run,
                (false, false, false, true) => PlayerState::Walk,
                (false, false, false, false) => PlayerState::Idle,
            },
        };

        // Reset animation timer and frame on state transition to prevent timing carryover
        if self.state != prev_state {
            self.anim_timer = 0.0;
            self.anim_frame = 0;
        }

        self.advance_animation_frames(dt);
    }
}
