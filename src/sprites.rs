//! Pixel-accurate 1980 Namco Pac-Man arcade sprites, bitmap font, fruits, and score popups.

#![allow(dead_code)]

use crate::input::Dir;

/// Classic 1980 Namco Pac-Man arcade RGB palette.
pub const RGB_BLACK: u32 = 0x0000_0000;
pub const RGB_MAZE_BLUE: u32 = 0x0021_21DE;
pub const RGB_MAZE_WHITE: u32 = 0x00DE_DEDE;
pub const RGB_DOOR_PINK: u32 = 0x00FF_B8FF;
pub const RGB_DOT_PEACH: u32 = 0x00FF_B8AE;
pub const RGB_WHITE: u32 = 0x00DE_DEDE;
pub const RGB_YELLOW: u32 = 0x00FF_FF00;
pub const RGB_RED: u32 = 0x00FF_0000;
pub const RGB_PINK: u32 = 0x00FF_B8FF;
pub const RGB_CYAN: u32 = 0x0000_FFFF;
pub const RGB_ORANGE: u32 = 0x00FF_B852;
pub const RGB_FRIGHT_BLUE: u32 = 0x0021_21DE;
pub const RGB_FRIGHT_FACE: u32 = 0x00FF_B8AE;
pub const RGB_GREEN: u32 = 0x0000_FF00;
pub const RGB_BROWN: u32 = 0x00DE_9747;
pub const RGB_DARK_GREY: u32 = 0x0068_6878;

/// Bonus fruit types in exact 1980 Namco arcade level order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FruitKind {
    Cherry,
    Strawberry,
    Orange,
    Apple,
    Melon,
    Galaxian,
    Bell,
    Key,
}

impl FruitKind {
    /// Exact 1980 Namco Pac-Man level-to-fruit mapping.
    pub fn for_level(level: u32) -> Self {
        match level {
            1 => FruitKind::Cherry,
            2 => FruitKind::Strawberry,
            3 | 4 => FruitKind::Orange,
            5 | 6 => FruitKind::Apple,
            7 | 8 => FruitKind::Melon,
            9 | 10 => FruitKind::Galaxian,
            11 | 12 => FruitKind::Bell,
            _ => FruitKind::Key,
        }
    }

    pub fn points(self) -> u32 {
        match self {
            FruitKind::Cherry => 100,
            FruitKind::Strawberry => 300,
            FruitKind::Orange => 500,
            FruitKind::Apple => 700,
            FruitKind::Melon => 1_000,
            FruitKind::Galaxian => 2_000,
            FruitKind::Bell => 3_000,
            FruitKind::Key => 5_000,
        }
    }
}

/// 8×8 Namco Pac-Man style arcade font glyph rows (MSB = leftmost pixel, 7×7 active in 8×8 cell).
pub fn font_glyph(ch: u8) -> [u8; 8] {
    match ch.to_ascii_uppercase() {
        b'0' => [0x3C, 0x66, 0x6E, 0x76, 0x66, 0x66, 0x3C, 0x00],
        b'1' => [0x18, 0x38, 0x18, 0x18, 0x18, 0x18, 0x7E, 0x00],
        b'2' => [0x3C, 0x66, 0x06, 0x1C, 0x30, 0x60, 0x7E, 0x00],
        b'3' => [0x7E, 0x0C, 0x18, 0x1C, 0x06, 0x66, 0x3C, 0x00],
        b'4' => [0x0C, 0x1C, 0x3C, 0x6C, 0x7E, 0x0C, 0x0C, 0x00],
        b'5' => [0x7E, 0x60, 0x7C, 0x06, 0x06, 0x66, 0x3C, 0x00],
        b'6' => [0x3C, 0x60, 0x7C, 0x66, 0x66, 0x66, 0x3C, 0x00],
        b'7' => [0x7E, 0x66, 0x0C, 0x18, 0x18, 0x18, 0x18, 0x00],
        b'8' => [0x3C, 0x66, 0x66, 0x3C, 0x66, 0x66, 0x3C, 0x00],
        b'9' => [0x3C, 0x66, 0x66, 0x3E, 0x06, 0x0C, 0x38, 0x00],
        b'A' => [0x18, 0x3C, 0x66, 0x66, 0x7E, 0x66, 0x66, 0x00],
        b'B' => [0x7C, 0x66, 0x66, 0x7C, 0x66, 0x66, 0x7C, 0x00],
        b'C' => [0x3C, 0x66, 0x60, 0x60, 0x60, 0x66, 0x3C, 0x00],
        b'D' => [0x78, 0x6C, 0x66, 0x66, 0x66, 0x6C, 0x78, 0x00],
        b'E' => [0x7E, 0x60, 0x60, 0x78, 0x60, 0x60, 0x7E, 0x00],
        b'F' => [0x7E, 0x60, 0x60, 0x78, 0x60, 0x60, 0x60, 0x00],
        b'G' => [0x3C, 0x66, 0x60, 0x6E, 0x66, 0x66, 0x3E, 0x00],
        b'H' => [0x66, 0x66, 0x66, 0x7E, 0x66, 0x66, 0x66, 0x00],
        b'I' => [0x3C, 0x18, 0x18, 0x18, 0x18, 0x18, 0x3C, 0x00],
        b'J' => [0x1E, 0x0C, 0x0C, 0x0C, 0x6C, 0x6C, 0x38, 0x00],
        b'K' => [0x66, 0x6C, 0x78, 0x70, 0x78, 0x6C, 0x66, 0x00],
        b'L' => [0x60, 0x60, 0x60, 0x60, 0x60, 0x60, 0x7E, 0x00],
        b'M' => [0x63, 0x77, 0x7F, 0x6B, 0x63, 0x63, 0x63, 0x00],
        b'N' => [0x66, 0x76, 0x7E, 0x7E, 0x6E, 0x66, 0x66, 0x00],
        b'O' => [0x3C, 0x66, 0x66, 0x66, 0x66, 0x66, 0x3C, 0x00],
        b'P' => [0x7C, 0x66, 0x66, 0x7C, 0x60, 0x60, 0x60, 0x00],
        b'Q' => [0x3C, 0x66, 0x66, 0x66, 0x6A, 0x6C, 0x36, 0x00],
        b'R' => [0x7C, 0x66, 0x66, 0x7C, 0x6C, 0x66, 0x66, 0x00],
        b'S' => [0x3C, 0x66, 0x60, 0x3C, 0x06, 0x66, 0x3C, 0x00],
        b'T' => [0x7E, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x00],
        b'U' => [0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x3C, 0x00],
        b'V' => [0x66, 0x66, 0x66, 0x66, 0x66, 0x3C, 0x18, 0x00],
        b'W' => [0x63, 0x63, 0x63, 0x6B, 0x7F, 0x77, 0x63, 0x00],
        b'X' => [0x66, 0x66, 0x3C, 0x18, 0x3C, 0x66, 0x66, 0x00],
        b'Y' => [0x66, 0x66, 0x66, 0x3C, 0x18, 0x18, 0x18, 0x00],
        b'Z' => [0x7E, 0x06, 0x0C, 0x18, 0x30, 0x60, 0x7E, 0x00],
        b'-' => [0x00, 0x00, 0x00, 0x7E, 0x00, 0x00, 0x00, 0x00],
        b'/' => [0x02, 0x06, 0x0C, 0x18, 0x30, 0x60, 0x40, 0x00],
        b'!' => [0x18, 0x3C, 0x3C, 0x18, 0x18, 0x00, 0x18, 0x00],
        b'.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x18, 0x18, 0x00],
        b':' => [0x00, 0x18, 0x18, 0x00, 0x18, 0x18, 0x00, 0x00],
        b'"' => [0x6C, 0x6C, 0x24, 0x00, 0x00, 0x00, 0x00, 0x00],
        b'\'' => [0x18, 0x18, 0x30, 0x00, 0x00, 0x00, 0x00, 0x00],
        b'>' => [0x40, 0x60, 0x30, 0x18, 0x30, 0x60, 0x40, 0x00],
        b'<' => [0x08, 0x18, 0x30, 0x60, 0x30, 0x18, 0x08, 0x00],
        b'%' => [0x62, 0x64, 0x08, 0x10, 0x26, 0x46, 0x00, 0x00],
        b'+' => [0x00, 0x18, 0x18, 0x7E, 0x18, 0x18, 0x00, 0x00],
        b'(' => [0x0C, 0x18, 0x30, 0x30, 0x30, 0x18, 0x0C, 0x00],
        b')' => [0x30, 0x18, 0x0C, 0x0C, 0x0C, 0x18, 0x30, 0x00],
        b'@' => [0x3C, 0x66, 0x5A, 0x5E, 0x58, 0x66, 0x3C, 0x00], // copyright symbol ©
        _ => [0x00; 8],
    }
}

/// 13×13 Pac-Man closed circle sprite.
pub const PAC_CLOSED: [&str; 13] = [
    "....YYYYY....",
    "..YYYYYYYYY..",
    ".YYYYYYYYYYY.",
    ".YYYYYYYYYYY.",
    "YYYYYYYYYYYYY",
    "YYYYYYYYYYYYY",
    "YYYYYYYYYYYYY",
    "YYYYYYYYYYYYY",
    "YYYYYYYYYYYYY",
    ".YYYYYYYYYYY.",
    ".YYYYYYYYYYY.",
    "..YYYYYYYYY..",
    "....YYYYY....",
];

/// 13×13 Pac-Man half-open facing RIGHT (rotated for Left/Up/Down at render time).
pub const PAC_HALF_RIGHT: [&str; 13] = [
    "....YYYYY....",
    "..YYYYYYYYY..",
    ".YYYYYYYYYYY.",
    ".YYYYYYYYYYY.",
    "YYYYYYYYY....",
    "YYYYYY.......",
    "YYYY.........",
    "YYYYYY.......",
    "YYYYYYYYY....",
    ".YYYYYYYYYYY.",
    ".YYYYYYYYYYY.",
    "..YYYYYYYYY..",
    "....YYYYY....",
];

/// 13×13 Pac-Man wide-open facing RIGHT (rotated for Left/Up/Down at render time).
pub const PAC_WIDE_RIGHT: [&str; 13] = [
    "....YYYYY....",
    "..YYYYYYYY...",
    ".YYYYYYY.....",
    ".YYYYYY......",
    "YYYYYY.......",
    "YYYYY........",
    "YYYY.........",
    "YYYYY........",
    "YYYYYY.......",
    ".YYYYYY......",
    ".YYYYYYY.....",
    "..YYYYYYYY...",
    "....YYYYY....",
];

/// 14×14 Ghost body frame 0 (3 full skirt scallops).
pub const GHOST_BODY_0: [&str; 14] = [
    ".....GGGG.....",
    "...GGGGGGGG...",
    "..GGGGGGGGGG..",
    ".GGGGGGGGGGGG.",
    ".GGGGGGGGGGGG.",
    ".GGGGGGGGGGGG.",
    "GGGGGGGGGGGGGG",
    "GGGGGGGGGGGGGG",
    "GGGGGGGGGGGGGG",
    "GGGGGGGGGGGGGG",
    "GGGGGGGGGGGGGG",
    "GGGGGGGGGGGGGG",
    "GG.GGG..GGG.GG",
    "G...GG..GG...G",
];

/// 14×14 Ghost body frame 1 (4 alternating skirt scallops).
pub const GHOST_BODY_1: [&str; 14] = [
    ".....GGGG.....",
    "...GGGGGGGG...",
    "..GGGGGGGGGG..",
    ".GGGGGGGGGGGG.",
    ".GGGGGGGGGGGG.",
    ".GGGGGGGGGGGG.",
    "GGGGGGGGGGGGGG",
    "GGGGGGGGGGGGGG",
    "GGGGGGGGGGGGGG",
    "GGGGGGGGGGGGGG",
    "GGGGGGGGGGGGGG",
    "GGGGGGGGGGGGGG",
    "GGGG.GGGG.GGGG",
    ".GG...GG...GG.",
];

/// 14×14 Ghost eyes overlay (W = white sclera, P = blue pupil) for each direction.
pub const GHOST_EYES_RIGHT: [&str; 14] = [
    "..............",
    "..............",
    "..............",
    "...WW....WW...",
    "..WWWW..WWWW..",
    "..WWPP..WWPP..",
    "..WWPP..WWPP..",
    "...WW....WW...",
    "..............",
    "..............",
    "..............",
    "..............",
    "..............",
    "..............",
];

pub const GHOST_EYES_LEFT: [&str; 14] = [
    "..............",
    "..............",
    "..............",
    "..WW....WW....",
    ".WWWW..WWWW...",
    ".PPWW..PPWW...",
    ".PPWW..PPWW...",
    "..WW....WW....",
    "..............",
    "..............",
    "..............",
    "..............",
    "..............",
    "..............",
];

pub const GHOST_EYES_UP: [&str; 14] = [
    "..............",
    "..............",
    "...PP....PP...",
    "..WPPW..WPPW..",
    "..WWWW..WWWW..",
    "..WWWW..WWWW..",
    "...WW....WW...",
    "..............",
    "..............",
    "..............",
    "..............",
    "..............",
    "..............",
    "..............",
];

pub const GHOST_EYES_DOWN: [&str; 14] = [
    "..............",
    "..............",
    "..............",
    "..............",
    "...WW....WW...",
    "..WWWW..WWWW..",
    "..WWWW..WWWW..",
    "..WPPW..WPPW..",
    "...PP....PP...",
    "..............",
    "..............",
    "..............",
    "..............",
    "..............",
];

/// 14×14 Frightened ghost face overlay (`F` = face/mouth color).
pub const GHOST_FRIGHT_FACE: [&str; 14] = [
    "..............",
    "..............",
    "..............",
    "..............",
    "....FF..FF....",
    "....FF..FF....",
    "..............",
    "..............",
    "..FF..FF..FF..",
    ".F..FF..FF..F.",
    "..............",
    "..............",
    "..............",
    "..............",
];

pub fn ghost_eyes_sprite(dir: Dir) -> &'static [&'static str; 14] {
    match dir {
        Dir::Right => &GHOST_EYES_RIGHT,
        Dir::Left => &GHOST_EYES_LEFT,
        Dir::Up => &GHOST_EYES_UP,
        Dir::Down => &GHOST_EYES_DOWN,
    }
}

/// 14×14 Bonus Fruit pixel art sprites:
/// Color codes: R=red, G=green, Y=yellow, O=orange, W=white, C=cyan, B=brown, P=pink, L=blue.
pub const FRUIT_CHERRY: [&str; 14] = [
    "..........BB..",
    "........BBB...",
    ".......BB.B...",
    "......BB..B...",
    ".....BB...B...",
    "...RRR....B...",
    "..RRRRR..RRR..",
    ".RWRRRR.RRRRR.",
    ".RWRRRRRWRRRR.",
    "..RRRRRRWRRRR.",
    "...RRR..RRRRR.",
    ".........RRR..",
    "..............",
    "..............",
];

pub const FRUIT_STRAWBERRY: [&str; 14] = [
    "......WW......",
    "....GGGGGG....",
    "...GGGGGGGG...",
    "..RRGGRRGGRR..",
    ".RRRRWRRRWRRR.",
    ".RRWRRRRRRRWR.",
    ".RRRRRRWRRRRR.",
    "..RWRRRRRRWR..",
    "..RRRRWRRRRR..",
    "...RRWRRRWR...",
    "....RRRRRR....",
    ".....RRRR.....",
    "......RR......",
    "..............",
];

pub const FRUIT_ORANGE: [&str; 14] = [
    ".......GGG....",
    "......BGGGG...",
    "......BBGG....",
    "....OOOOOO....",
    "...OOOOOOOO...",
    "..OOYOOOOOOO..",
    "..OYOOOOOOOO..",
    "..OOOOOOOOOO..",
    "..OOOOOOOOOO..",
    "...OOOOOOOO...",
    "....OOOOOO....",
    ".....OOOO.....",
    "..............",
    "..............",
];

pub const FRUIT_APPLE: [&str; 14] = [
    ".......B......",
    "......BBGG....",
    "......BGGG....",
    "...RRRR.RRR...",
    "..RRRRRRRRRR..",
    ".RRWRRRRRRRRR.",
    ".RWRRRRRRRRRR.",
    ".RRRRRRRRRRRR.",
    ".RRRRRRRRRRRR.",
    "..RRRRRRRRRR..",
    "...RRRRRRRR...",
    "....RRR.RR....",
    "..............",
    "..............",
];

pub const FRUIT_MELON: [&str; 14] = [
    "......GG......",
    ".....GGGG.....",
    "......GG......",
    "....GGGGGG....",
    "...GWGGWGWG...",
    "..GGWGGWGGWG..",
    "..GWGWGGWGGG..",
    "..GGWGGWGGWG..",
    "..GWGWGGWGGG..",
    "...GWGGWGWG...",
    "....GGGGGG....",
    ".....GGGG.....",
    "..............",
    "..............",
];

pub const FRUIT_GALAXIAN: [&str; 14] = [
    "......YY......",
    "......YY......",
    ".....RRRR.....",
    "..Y.RRRRRR.Y..",
    "..Y.YYRRYY.Y..",
    "..YYYYYYYYYY..",
    "..YYYYLLYYYY..",
    "..YYLLLLLLYY..",
    "..YYLLYYLLYY..",
    "....LLYYLL....",
    "......YY......",
    "......YY......",
    "..............",
    "..............",
];

pub const FRUIT_BELL: [&str; 14] = [
    "......YY......",
    "....YYYYYY....",
    "...YYWYYYYY...",
    "...YWYYYYYY...",
    "..YYWYYYYYYY..",
    "..YYYYYYYYYY..",
    "..YYYYYYYYYY..",
    ".YYYYYYYYYYYY.",
    ".YYYYYYYYYYYY.",
    ".CCCCCCCCCCCC.",
    ".....CCCC.....",
    "......WW......",
    "..............",
    "..............",
];

pub const FRUIT_KEY: [&str; 14] = [
    ".....CCCC.....",
    "....CC..CC....",
    "...CC....CC...",
    "....CCCCCC....",
    ".....WWWW.....",
    "......WW......",
    "......WWWW....",
    "......WW......",
    "......WW......",
    "......WWWW....",
    "......WW......",
    "......WW......",
    "..............",
    "..............",
];

pub fn fruit_sprite(kind: FruitKind) -> &'static [&'static str; 14] {
    match kind {
        FruitKind::Cherry => &FRUIT_CHERRY,
        FruitKind::Strawberry => &FRUIT_STRAWBERRY,
        FruitKind::Orange => &FRUIT_ORANGE,
        FruitKind::Apple => &FRUIT_APPLE,
        FruitKind::Melon => &FRUIT_MELON,
        FruitKind::Galaxian => &FRUIT_GALAXIAN,
        FruitKind::Bell => &FRUIT_BELL,
        FruitKind::Key => &FRUIT_KEY,
    }
}

/// 5×7 compact digits for crisp floating arcade score popups (200, 400, 800, 1600, 5000...).
pub fn mini_digit(ch: u8) -> [u8; 7] {
    match ch {
        b'0' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        b'1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        b'2' => [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F],
        b'3' => [0x1F, 0x02, 0x04, 0x06, 0x01, 0x11, 0x0E],
        b'4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        b'5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        b'6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        b'7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        b'8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        b'9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        _ => [0; 7],
    }
}
