// Visual animation states mapped to the 2x14 player spritesheet
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerState {
    Idle,
    Walk,
    Run,
    Push,
    JumpPrep,
    Jump,
    Fall,
    WallSlide,
    DashFreeze,
    Dash,
}

impl PlayerState {
    //------------[Get animation frame count for state]-------------------
    pub fn frame_count(self) -> usize {
        match self {
            Self::Idle | Self::Walk | Self::Run | Self::Push | Self::Dash => 2,
            Self::JumpPrep | Self::Jump | Self::Fall | Self::WallSlide | Self::DashFreeze => 1,
        }
    }

    //------------[Get spritesheet row and frame duration for current frame]-------------------
    pub fn frame_params(self, anim_frame: usize) -> (usize, f32) {
        let idx = anim_frame % self.frame_count();
        match self {
            // Asymmetric blink timing: open eyes for 2.40s, closed for 0.15s
            Self::Idle => {
                if idx == 0 {
                    (0, 2.40)
                } else {
                    (1, 0.15)
                }
            }
            Self::Walk => (if idx == 0 { 4 } else { 5 }, 0.11),
            Self::Run => (if idx == 0 { 2 } else { 3 }, 0.075),
            Self::Push => (if idx == 0 { 9 } else { 10 }, 0.12),
            Self::JumpPrep => (6, 0.06),
            Self::Jump => (7, 0.11),
            Self::Fall => (8, 0.11),
            Self::WallSlide => (11, 0.15),
            Self::DashFreeze => (6, 0.22),
            Self::Dash => (if idx == 0 { 12 } else { 13 }, 0.045),
        }
    }
}

