//! Canonical 1980 Namco / Midway Arcade Pac-Man 28×31 maze layout and queries.
//!
//! Contains the exact 240 dots + 4 energizing power pellets = 244 total dots,
//! exact warp tunnel row (row 14), ghost house (`cols 10..=17, rows 12..=16`),
//! pink ghost house gate (`cols 13..=14, row 12`), and the 4 authentic arcade
//! no-upward-turn red zones (`(12,11)`, `(15,11)`, `(12,23)`, `(15,23)`).

#![allow(dead_code)]

use crate::input::Dir;

pub const MAZE_COLS: usize = 28;
pub const MAZE_ROWS: usize = 31;
pub const TILE: i32 = 8;
/// Pixel Y offset of maze row 0 on the 224×288 arcade CRT (3 top HUD rows = 24px).
pub const MAZE_TOP_Y: i32 = 24;

pub const TUNNEL_ROW: i32 = 14;

/// Authentic 1980 Namco Pac-Man 28×31 maze template.
/// `#` = wall, `.` = small dot (10 pts), `o` = power pellet (50 pts),
/// `-` = ghost house pink gate, ` ` = walkable empty corridor / ghost house interior,
/// `_` = exterior void outside the side alcoves.
pub const MAZE_TEMPLATE: [&str; MAZE_ROWS] = [
    "############################", // 0
    "#............##............#", // 1
    "#.####.#####.##.#####.####.#", // 2
    "#o####.#####.##.#####.####o#", // 3
    "#.####.#####.##.#####.####.#", // 4
    "#..........................#", // 5
    "#.####.##.########.##.####.#", // 6
    "#.####.##.########.##.####.#", // 7
    "#......##....##....##......#", // 8
    "######.##### ## #####.######", // 9
    "_____#.##### ## #####.#_____", // 10
    "_____#.##          ##.#_____", // 11
    "_____#.## ###--### ##.#_____", // 12
    "######.## #      # ##.######", // 13
    "      .   #      #   .      ", // 14 (warp tunnel!)
    "######.## #      # ##.######", // 15
    "_____#.## ######## ##.#_____", // 16
    "_____#.##          ##.#_____", // 17 (fruit spawn!)
    "_____#.## ######## ##.#_____", // 18
    "######.## ######## ##.######", // 19
    "#............##............#", // 20
    "#.####.#####.##.#####.####.#", // 21
    "#.####.#####.##.#####.####.#", // 22
    "#o..##.......  .......##..o#", // 23 (Pac-Man spawn!)
    "###.##.##.########.##.##.###", // 24
    "###.##.##.########.##.##.###", // 25
    "#......##....##....##......#", // 26
    "#.##########.##.##########.#", // 27
    "#.##########.##.##########.#", // 28
    "#..........................#", // 29
    "############################", // 30
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Wall,
    Door,
    Empty,
    Dot,
    Pellet,
    Void,
}

#[derive(Clone)]
pub struct Maze {
    pub cells: [[Cell; MAZE_COLS]; MAZE_ROWS],
    pub dots_remaining: u32,
    pub total_dots: u32,
}

impl Maze {
    pub fn new() -> Self {
        let mut cells = [[Cell::Empty; MAZE_COLS]; MAZE_ROWS];
        let mut total_dots = 0u32;
        for (r, row_str) in MAZE_TEMPLATE.iter().enumerate() {
            let bytes = row_str.as_bytes();
            debug_assert_eq!(bytes.len(), MAZE_COLS);
            for c in 0..MAZE_COLS {
                let cell = match bytes[c] {
                    b'#' => Cell::Wall,
                    b'-' => Cell::Door,
                    b'.' => {
                        total_dots += 1;
                        Cell::Dot
                    }
                    b'o' => {
                        total_dots += 1;
                        Cell::Pellet
                    }
                    b'_' => Cell::Void,
                    _ => Cell::Empty,
                };
                cells[r][c] = cell;
            }
        }
        Self {
            cells,
            dots_remaining: total_dots,
            total_dots,
        }
    }

    pub fn dots_eaten(&self) -> u32 {
        self.total_dots.saturating_sub(self.dots_remaining)
    }

    #[inline]
    pub fn get(&self, col: i32, row: i32) -> Cell {
        if row < 0 || row >= MAZE_ROWS as i32 {
            return Cell::Void;
        }
        if col < 0 || col >= MAZE_COLS as i32 {
            // Side warp tunnel extends infinitely horizontally on row 14
            if row == TUNNEL_ROW {
                return Cell::Empty;
            }
            return Cell::Void;
        }
        self.cells[row as usize][col as usize]
    }

    /// True if Pac-Man can enter tile `(col, row)`.
    #[inline]
    pub fn is_walkable_pacman(&self, col: i32, row: i32) -> bool {
        matches!(self.get(col, row), Cell::Empty | Cell::Dot | Cell::Pellet)
    }

    /// True if a ghost can enter tile `(col, row)`.
    #[inline]
    pub fn is_walkable_ghost(&self, col: i32, row: i32, allow_door: bool) -> bool {
        match self.get(col, row) {
            Cell::Empty | Cell::Dot | Cell::Pellet => true,
            Cell::Door => allow_door,
            Cell::Wall | Cell::Void => false,
        }
    }

    /// True if `(col, row)` is inside the side warp tunnel slow-down zone for ghosts.
    #[inline]
    pub fn is_tunnel(col: i32, row: i32) -> bool {
        row == TUNNEL_ROW && (col <= 5 || col >= 22)
    }

    /// True if `(col, row)` is one of the 4 authentic arcade "red zone" tiles
    /// where ghosts in Scatter or Chase mode are forbidden from turning upward.
    #[inline]
    pub fn is_no_up_zone(col: i32, row: i32) -> bool {
        matches!((col, row), (12, 11) | (15, 11) | (12, 23) | (15, 23))
    }

    /// True if `(col, row)` is part of the ghost house perimeter box (`cols 10..=17, rows 12..=16`).
    #[inline]
    pub fn is_ghost_house_wall(col: i32, row: i32) -> bool {
        (row == 12 || row == 16) && (10..=17).contains(&col)
            || (col == 10 || col == 17) && (12..=16).contains(&row)
    }

    /// True if `(col, row)` is inside the ghost house interior.
    #[inline]
    pub fn is_in_ghost_house(col: i32, row: i32) -> bool {
        (11..=16).contains(&col) && (13..=15).contains(&row)
    }

    /// Eat any dot or power pellet at `(col, row)`. Returns `Some(is_pellet)`.
    pub fn eat_at(&mut self, col: i32, row: i32) -> Option<bool> {
        if col < 0 || col >= MAZE_COLS as i32 || row < 0 || row >= MAZE_ROWS as i32 {
            return None;
        }
        let cell = &mut self.cells[row as usize][col as usize];
        match *cell {
            Cell::Dot => {
                *cell = Cell::Empty;
                self.dots_remaining = self.dots_remaining.saturating_sub(1);
                Some(false)
            }
            Cell::Pellet => {
                *cell = Cell::Empty;
                self.dots_remaining = self.dots_remaining.saturating_sub(1);
                Some(true)
            }
            _ => None,
        }
    }

    /// Helper: tile center in maze pixel coordinates `(x, y)` (relative to `MAZE_TOP_Y = 0`).
    #[inline]
    pub fn tile_center_px(col: i32, row: i32) -> (f32, f32) {
        (col as f32 * TILE as f32 + 4.0, row as f32 * TILE as f32 + 4.0)
    }

    /// Convert maze pixel coordinate `(x, y)` to tile `(col, row)`.
    #[inline]
    pub fn px_to_tile(x: f32, y: f32) -> (i32, i32) {
        (
            (x / TILE as f32).floor() as i32,
            (y / TILE as f32).floor() as i32,
        )
    }

    /// Next tile when stepping 1 tile in `dir` (wrapping horizontally on tunnel row).
    #[inline]
    pub fn step_tile(col: i32, row: i32, dir: Dir) -> (i32, i32) {
        let (dx, dy) = dir.delta();
        let mut nc = col + dx;
        let nr = row + dy;
        if nr == TUNNEL_ROW {
            if nc < 0 {
                nc = MAZE_COLS as i32 - 1;
            } else if nc >= MAZE_COLS as i32 {
                nc = 0;
            }
        }
        (nc, nr)
    }
}
