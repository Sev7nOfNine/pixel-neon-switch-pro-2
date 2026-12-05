//! The names the drawings use. The neon drawing of the Pro Controller 2 names its controls by
//! position, like an Xbox pad (Y on top, B on the right, A at the bottom, X on the left); the
//! Switch letters are written on them by `proto::art_btn_for`.

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Btn {
    A,
    B,
    X,
    Y,
    LB,
    RB,
    LT,
    RT,
    Back,
    Start,
    LS,
    RS,
    Up,
    Down,
    Left,
    Right,
    Guide,
    Capture,
    Chat,
    GL,
    GR,
    LsUp,
    LsDown,
    LsLeft,
    LsRight,
    RsUp,
    RsDown,
    RsLeft,
    RsRight,
}

/// Mouse buttons the Windows helpers can press (kept for the shared helpers).
#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MouseBtn {
    Left,
    Right,
    Middle,
    X1,
    X2,
    WheelUp,
    WheelDown,
    WheelLeft,
    WheelRight,
}
