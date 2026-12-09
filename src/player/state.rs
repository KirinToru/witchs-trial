// Visual animation states mapped to per-animation PNG strips in assets/player/<form>/
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum PlayerState {
    Idle = 0,
    Walk = 1,
    Run = 2,
    Push = 3,
    JumpPrep = 4,
    Jump = 5,
    Fall = 6,
    WallSlide = 7,
    DashFreeze = 8,
    Dash = 9,
}

// Distinct animation strip files loaded for each character form (Dash reuses JumpPrep)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum AnimStripId {
    Idle = 0,
    Walk = 1,
    Run = 2,
    JumpPrep = 3,
    Jump = 4,
    Fall = 5,
    Dash = 6,
    WallSlide = 7,
    Push = 8,
}

impl AnimStripId {
    pub const COUNT: usize = 9;

    pub const ALL: [Self; Self::COUNT] = [
        Self::Idle,
        Self::Walk,
        Self::Run,
        Self::JumpPrep,
        Self::Jump,
        Self::Fall,
        Self::Dash,
        Self::WallSlide,
        Self::Push,
    ];

    //------------[Get PNG filename for animation strip]-------------------
    pub fn file_name(self) -> &'static str {
        match self {
            Self::Idle => "idle.png",
            Self::Walk => "walk.png",
            Self::Run => "run.png",
            Self::JumpPrep => "crouch.png",
            Self::Jump => "jump.png",
            Self::Fall => "fall.png",
            Self::Dash => "dash.png",
            Self::WallSlide => "slide.png",
            Self::Push => "push.png",
        }
    }
}

impl PlayerState {
    pub const COUNT: usize = 10;

    //------------[Check whether animation state loops continuously]-------------------
    pub fn loops(self) -> bool {
        !matches!(self, Self::JumpPrep | Self::DashFreeze | Self::Dash)
    }

    //------------[Map player state to its animation strip asset]-------------------
    pub fn strip_id(self) -> AnimStripId {
        match self {
            Self::Idle => AnimStripId::Idle,
            Self::Walk => AnimStripId::Walk,
            Self::Run => AnimStripId::Run,
            Self::Push => AnimStripId::Push,
            Self::JumpPrep | Self::Dash => AnimStripId::JumpPrep,
            Self::Jump => AnimStripId::Jump,
            Self::Fall => AnimStripId::Fall,
            Self::WallSlide => AnimStripId::WallSlide,
            Self::DashFreeze => AnimStripId::Dash,
        }
    }

    //------------[Get default frame count when running headless without GPU strips]-------------------
    pub fn default_frame_count(self) -> usize {
        match self {
            Self::Run => 6,
            Self::Idle | Self::Walk | Self::Push | Self::DashFreeze => 2,
            Self::JumpPrep | Self::Jump | Self::Fall | Self::WallSlide | Self::Dash => 1,
        }
    }
}
