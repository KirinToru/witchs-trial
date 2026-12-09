// Visual animation states mapped to the 4x10 player spritesheet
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
    //------------[Check whether animation state loops continuously]-------------------
    pub fn loops(self) -> bool {
        !matches!(self, Self::Dash)
    }

    //------------[Get animation frame count for state]-------------------
    pub fn frame_count(self) -> usize {
        match self {
            Self::Run => 6,
            Self::Idle | Self::Walk | Self::Push | Self::Dash => 2,
            Self::JumpPrep | Self::Jump | Self::Fall | Self::WallSlide | Self::DashFreeze => 1,
        }
    }

    //------------[Get spritesheet column-pair base, row, and duration for current frame]-------------------
    pub fn frame_params(self, anim_frame: usize) -> (usize, usize, f32) {
        let count = self.frame_count();
        let idx = if self.loops() {
            anim_frame % count
        } else {
            anim_frame.min(count - 1)
        };
        // Col pair 0 (cols 0/1) holds idle/walk/run; col pair 2 (cols 2/3) holds actions
        match self {
            // Asymmetric blink timing: open eyes for 2.40s, closed for 0.15s
            Self::Idle => {
                if idx == 0 {
                    (0, 0, 2.40)
                } else {
                    (0, 1, 0.15)
                }
            }
            Self::Walk => (0, 2 + idx, 0.11),
            // 6-frame run cycle (rows 4..=9): 0.065s per frame (~0.39s full cycle)
            Self::Run => (0, 4 + idx, 0.065),
            Self::JumpPrep => (2, 0, 0.06),
            Self::Jump => (2, 1, 0.11),
            Self::Fall => (2, 2, 0.11),
            // DashFreeze shows dash1, then Dash plays dash2 once and holds jumpprep
            Self::DashFreeze => (2, 3, 0.06),
            Self::Dash => {
                if idx == 0 {
                    (2, 4, 0.045)
                } else {
                    (2, 0, 1.0)
                }
            }
            Self::WallSlide => (2, 5, 0.15),
            Self::Push => (2, 6 + idx, 0.12),
        }
    }
}

