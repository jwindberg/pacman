//! Authentic 1980 Namco Pac-Man `224 × 288` vertical arcade CRT renderer.
//!
//! Pre-renders the canonical hollow rounded neon-blue Namco arcade maze walls
//! (double-lined cabinet perimeter & ghost house, rounded single-line interior blocks,
//! pink ghost house gate) with exact 14-pixel-wide clear corridors for sprites.

#![allow(dead_code)]

use std::fs::File;
use std::io::Write;

use crate::input::Dir;
use crate::maze::{Cell, MAZE_COLS, MAZE_ROWS, MAZE_TOP_Y, Maze, TILE};
use crate::sprites::*;

pub const SCREEN_W: usize = 224;
pub const SCREEN_H: usize = 288;
const MAZE_PX_W: usize = MAZE_COLS * (TILE as usize); // 224
const MAZE_PX_H: usize = MAZE_ROWS * (TILE as usize); // 248

/// Precomputed maze wall mask values.
const MASK_BG: u8 = 0;
const MASK_WALL: u8 = 1;
const MASK_DOOR: u8 = 2;

pub struct Framebuffer {
    pub pixels: Vec<u32>,
    pub scanlines: bool,
    /// Precomputed 224×248 maze wall/gate mask for fast rendering & white stage-clear flashing.
    maze_mask: Vec<u8>,
}

impl Framebuffer {
    pub fn new() -> Self {
        let maze_mask = build_arcade_maze_mask();
        Self {
            pixels: vec![RGB_BLACK; SCREEN_W * SCREEN_H],
            scanlines: true,
            maze_mask,
        }
    }

    pub fn clear(&mut self, rgb: u32) {
        self.pixels.fill(rgb);
    }

    #[inline]
    pub fn set_pixel(&mut self, x: i32, y: i32, rgb: u32) {
        if x >= 0 && (x as usize) < SCREEN_W && y >= 0 && (y as usize) < SCREEN_H {
            self.pixels[(y as usize) * SCREEN_W + (x as usize)] = rgb;
        }
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: u32) {
        let x0 = x.max(0) as usize;
        let y0 = y.max(0) as usize;
        let x1 = (x + w).min(SCREEN_W as i32).max(0) as usize;
        let y1 = (y + h).min(SCREEN_H as i32).max(0) as usize;
        for py in y0..y1 {
            let row = py * SCREEN_W;
            for px in x0..x1 {
                self.pixels[row + px] = rgb;
            }
        }
    }

    pub fn dim_rect(&mut self, x: i32, y: i32, w: i32, h: i32) {
        let x0 = x.max(0) as usize;
        let y0 = y.max(0) as usize;
        let x1 = (x + w).min(SCREEN_W as i32).max(0) as usize;
        let y1 = (y + h).min(SCREEN_H as i32).max(0) as usize;
        for py in y0..y1 {
            let row = py * SCREEN_W;
            for px in x0..x1 {
                let c = self.pixels[row + px];
                self.pixels[row + px] = (c >> 2) & 0x003F_3F3F;
            }
        }
    }

    pub fn draw_rect_outline(&mut self, x: i32, y: i32, w: i32, h: i32, rgb: u32) {
        self.fill_rect(x, y, w, 1, rgb);
        self.fill_rect(x, y + h - 1, w, 1, rgb);
        self.fill_rect(x, y, 1, h, rgb);
        self.fill_rect(x + w - 1, y, 1, h, rgb);
    }

    /// Blit the precomputed 224×248 arcade maze walls & pink gate at `y = MAZE_TOP_Y`.
    pub fn draw_maze_walls(&mut self, wall_rgb: u32, show_door: bool) {
        for my in 0..MAZE_PX_H {
            let dst_row = (my + MAZE_TOP_Y as usize) * SCREEN_W;
            let src_row = my * MAZE_PX_W;
            for mx in 0..MAZE_PX_W {
                match self.maze_mask[src_row + mx] {
                    MASK_WALL => self.pixels[dst_row + mx] = wall_rgb,
                    MASK_DOOR if show_door => self.pixels[dst_row + mx] = RGB_DOOR_PINK,
                    _ => {}
                }
            }
        }
    }

    /// Draw all remaining dots and blinking power pellets in the maze.
    pub fn draw_maze_dots(&mut self, maze: &Maze, pellet_visible: bool) {
        for r in 0..MAZE_ROWS {
            let cy = MAZE_TOP_Y + (r as i32) * TILE + 4;
            for c in 0..MAZE_COLS {
                let cx = (c as i32) * TILE + 4;
                match maze.cells[r][c] {
                    Cell::Dot => {
                        self.fill_rect(cx - 1, cy - 1, 2, 2, RGB_DOT_PEACH);
                    }
                    Cell::Pellet if pellet_visible => {
                        // Authentic 8×8 rounded circular power pellet
                        self.fill_rect(cx - 2, cy - 4, 4, 8, RGB_DOT_PEACH);
                        self.fill_rect(cx - 3, cy - 3, 6, 6, RGB_DOT_PEACH);
                        self.fill_rect(cx - 4, cy - 2, 8, 4, RGB_DOT_PEACH);
                    }
                    _ => {}
                }
            }
        }
    }

    /// Draw a single 8×8 power pellet at screen center `(cx, cy)` (used in attract screen).
    pub fn draw_pellet(&mut self, cx: i32, cy: i32) {
        self.fill_rect(cx - 2, cy - 4, 4, 8, RGB_DOT_PEACH);
        self.fill_rect(cx - 3, cy - 3, 6, 6, RGB_DOT_PEACH);
        self.fill_rect(cx - 4, cy - 2, 8, 4, RGB_DOT_PEACH);
    }

    /// Draw Pac-Man centered at screen pixel `(cx, cy)` with mouth frame (`0=closed, 1=half, 2=wide`).
    pub fn draw_pacman(&mut self, cx: i32, cy: i32, dir: Dir, mouth_frame: u8) {
        let sprite = match mouth_frame {
            0 => &PAC_CLOSED,
            1 => &PAC_HALF_RIGHT,
            _ => &PAC_WIDE_RIGHT,
        };
        let x0 = cx - 6;
        let y0 = cy - 6;
        for (sy, row) in sprite.iter().enumerate() {
            let bytes = row.as_bytes();
            for (sx, &ch) in bytes.iter().enumerate() {
                if ch == b'.' {
                    continue;
                }
                let (dx, dy) = match dir {
                    Dir::Right => (sx as i32, sy as i32),
                    Dir::Left => (12 - sx as i32, sy as i32),
                    Dir::Up => (sy as i32, 12 - sx as i32),
                    Dir::Down => (sy as i32, sx as i32),
                };
                self.set_pixel(x0 + dx, y0 + dy, RGB_YELLOW);
            }
        }
    }

    /// Draw Pac-Man's authentic 11-step arcade death animation centered at `(cx, cy)`.
    /// `progress` runs from `0.0` (just caught) to `1.0` (final starburst vanished).
    pub fn draw_pacman_death(&mut self, cx: i32, cy: i32, progress: f32) {
        if progress >= 0.96 {
            return;
        }
        if progress >= 0.80 {
            // Final arcade radiating pop burst!
            let t = (progress - 0.80) / 0.16;
            let r0 = (2.0 + t * 2.5) as i32;
            let r1 = (5.0 + t * 3.5) as i32;
            let rays: [(i32, i32); 8] = [
                (0, -1), (1, -1), (1, 0), (1, 1),
                (0, 1), (-1, 1), (-1, 0), (-1, -1),
            ];
            for (rx, ry) in rays {
                for r in r0..=r1 {
                    let px = cx + (rx * r * if rx != 0 && ry != 0 { 7 } else { 10 }) / 10;
                    let py = cy + (ry * r * if rx != 0 && ry != 0 { 7 } else { 10 }) / 10;
                    self.set_pixel(px, py, RGB_YELLOW);
                }
            }
            return;
        }
        // Wedge opens progressively upward from 0 to PI radians!
        let open_half = (progress / 0.80) * std::f32::consts::PI;
        let radius = 6.2f32;
        for dy in -6..=6 {
            for dx in -6..=6 {
                let d2 = (dx * dx + dy * dy) as f32;
                if d2 > radius * radius {
                    continue;
                }
                // Angle relative to straight UP (0, -1): 0 = up, PI = down
                let ang = (dx as f32).atan2(-(dy as f32)).abs();
                if ang >= open_half {
                    self.set_pixel(cx + dx, cy + dy, RGB_YELLOW);
                }
            }
        }
    }

    /// Draw Giant Pac-Man (`30×30`) for Intermission #1 centered at `(cx, cy)`.
    pub fn draw_giant_pacman(&mut self, cx: i32, cy: i32, mouth_open: f32) {
        let r = 14.5f32;
        for dy in -15..=15 {
            for dx in -15..=15 {
                let d2 = (dx * dx + dy * dy) as f32;
                if d2 > r * r {
                    continue;
                }
                // Facing right
                let ang = (dy as f32).atan2(dx as f32).abs();
                if ang >= mouth_open {
                    self.set_pixel(cx + dx, cy + dy, RGB_YELLOW);
                }
            }
        }
    }

    /// Draw a ghost centered at screen pixel `(cx, cy)`.
    pub fn draw_ghost(
        &mut self,
        cx: i32,
        cy: i32,
        body_rgb: u32,
        dir: Dir,
        skirt_frame: u8,
        frightened: bool,
        fright_white: bool,
        eyes_only: bool,
    ) {
        let x0 = cx - 7;
        let y0 = cy - 7;

        if !eyes_only {
            let body = if skirt_frame == 0 { &GHOST_BODY_0 } else { &GHOST_BODY_1 };
            let col = if frightened {
                if fright_white { RGB_WHITE } else { RGB_FRIGHT_BLUE }
            } else {
                body_rgb
            };
            for (sy, row) in body.iter().enumerate() {
                for (sx, &ch) in row.as_bytes().iter().enumerate() {
                    if ch == b'G' {
                        self.set_pixel(x0 + sx as i32, y0 + sy as i32, col);
                    }
                }
            }
        }

        if frightened && !eyes_only {
            let face_col = if fright_white { RGB_RED } else { RGB_FRIGHT_FACE };
            for (sy, row) in GHOST_FRIGHT_FACE.iter().enumerate() {
                for (sx, &ch) in row.as_bytes().iter().enumerate() {
                    if ch == b'F' {
                        self.set_pixel(x0 + sx as i32, y0 + sy as i32, face_col);
                    }
                }
            }
        } else {
            let eyes = ghost_eyes_sprite(dir);
            for (sy, row) in eyes.iter().enumerate() {
                for (sx, &ch) in row.as_bytes().iter().enumerate() {
                    match ch {
                        b'W' => self.set_pixel(x0 + sx as i32, y0 + sy as i32, RGB_WHITE),
                        b'P' => self.set_pixel(x0 + sx as i32, y0 + sy as i32, RGB_MAZE_BLUE),
                        _ => {}
                    }
                }
            }
        }
    }

    /// Draw a bonus fruit centered at `(cx, cy)`.
    pub fn draw_fruit(&mut self, cx: i32, cy: i32, kind: FruitKind) {
        let sprite = fruit_sprite(kind);
        let x0 = cx - 7;
        let y0 = cy - 7;
        for (sy, row) in sprite.iter().enumerate() {
            for (sx, &ch) in row.as_bytes().iter().enumerate() {
                let rgb = match ch {
                    b'R' => RGB_RED,
                    b'G' => RGB_GREEN,
                    b'Y' => RGB_YELLOW,
                    b'O' => RGB_ORANGE,
                    b'W' => RGB_WHITE,
                    b'C' => RGB_CYAN,
                    b'B' => RGB_BROWN,
                    b'P' => RGB_PINK,
                    b'L' => RGB_MAZE_BLUE,
                    _ => continue,
                };
                self.set_pixel(x0 + sx as i32, y0 + sy as i32, rgb);
            }
        }
    }

    /// Draw a mini floating arcade score popup (`200`, `400`, `1600`, `5000`) centered at `(cx, cy)`.
    pub fn draw_score_popup(&mut self, cx: i32, cy: i32, points: u32, rgb: u32) {
        let text = points.to_string();
        let total_w = (text.len() as i32) * 6 - 1;
        let mut x = cx - total_w / 2;
        let y0 = cy - 3;
        for b in text.bytes() {
            let glyph = mini_digit(b);
            for (gy, &bits) in glyph.iter().enumerate() {
                for gx in 0..5 {
                    if (bits & (1 << (4 - gx))) != 0 {
                        self.set_pixel(x + gx, y0 + gy as i32, rgb);
                    }
                }
            }
            x += 6;
        }
    }

    /// Draw crisp 8×8 arcade text at `(x, y)`.
    pub fn draw_text(&mut self, x: i32, y: i32, text: &str, rgb: u32) {
        let mut cx = x;
        for b in text.bytes() {
            let glyph = font_glyph(b);
            for (gy, &bits) in glyph.iter().enumerate() {
                let py = y + gy as i32;
                if py < 0 || py >= SCREEN_H as i32 {
                    continue;
                }
                for gx in 0..8 {
                    if (bits & (1 << (7 - gx))) != 0 {
                        let px = cx + gx;
                        if px >= 0 && (px as usize) < SCREEN_W {
                            self.pixels[(py as usize) * SCREEN_W + (px as usize)] = rgb;
                        }
                    }
                }
            }
            cx += 8;
        }
    }

    pub fn draw_text_centered(&mut self, center_x: i32, y: i32, text: &str, rgb: u32) {
        let w = (text.len() as i32) * 8;
        self.draw_text(center_x - w / 2, y, text, rgb);
    }

    /// Draw the iconic big yellow `PAC-MAN` arcade marquee banner centered at `y`.
    pub fn draw_pacman_banner(&mut self, y: i32) {
        // Framed golden-yellow arcade marquee with red/orange retro border
        let bx = 24;
        let bw = SCREEN_W as i32 - 48;
        let bh = 28;
        self.fill_rect(bx, y, bw, bh, 0x0018_0828);
        self.draw_rect_outline(bx, y, bw, bh, RGB_RED);
        self.draw_rect_outline(bx + 2, y + 2, bw - 4, bh - 4, RGB_ORANGE);

        // 2× scaled chunky yellow "PAC-MAN" letters with drop shadow
        let title = "PAC-MAN";
        let char_w = 16;
        let start_x = (SCREEN_W as i32 - (title.len() as i32) * char_w) / 2;
        for (i, b) in title.bytes().enumerate() {
            let glyph = font_glyph(b);
            let ox = start_x + (i as i32) * char_w;
            for (gy, &bits) in glyph.iter().enumerate() {
                for gx in 0..8 {
                    if (bits & (1 << (7 - gx))) != 0 {
                        let px = ox + gx * 2;
                        let py = y + 7 + (gy as i32) * 2;
                        self.fill_rect(px + 1, py + 1, 2, 2, RGB_RED);
                        self.fill_rect(px, py, 2, 2, RGB_YELLOW);
                    }
                }
            }
        }
    }

    pub fn save_ppm(&self, path: &str) -> std::io::Result<()> {
        let mut f = File::create(path)?;
        write!(f, "P6\n{} {}\n255\n", SCREEN_W, SCREEN_H)?;
        let mut buf = Vec::with_capacity(SCREEN_W * SCREEN_H * 3);
        for &px in &self.pixels {
            buf.push(((px >> 16) & 0xFF) as u8);
            buf.push(((px >> 8) & 0xFF) as u8);
            buf.push((px & 0xFF) as u8);
        }
        f.write_all(&buf)
    }
}

/// Generate the authentic 1980 Namco hollow rounded double-line/single-line maze wall mask.
fn build_arcade_maze_mask() -> Vec<u8> {
    let maze = Maze::new();
    let mut mask = vec![MASK_BG; MAZE_PX_W * MAZE_PX_H];

    // Helper: classify pixel (px, py) on the 224×248 maze grid.
    // Note: ghost house walls are rendered explicitly below as a crisp double box.
    let cell_at_px = |px: i32, py: i32| -> Cell {
        if py < 0 || py >= MAZE_PX_H as i32 {
            return Cell::Void;
        }
        if px < 0 || px >= MAZE_PX_W as i32 {
            let r = py / TILE;
            if r == crate::maze::TUNNEL_ROW {
                return Cell::Empty;
            }
            return Cell::Void;
        }
        let c = px / TILE;
        let r = py / TILE;
        if Maze::is_ghost_house_wall(c, r) {
            return Cell::Empty; // exclude from general wall distance field
        }
        maze.get(c, r)
    };

    let is_walkable_px = |px: i32, py: i32| -> bool {
        matches!(cell_at_px(px, py), Cell::Empty | Cell::Dot | Cell::Pellet)
    };

    let is_outside_px = |px: i32, py: i32| -> bool {
        if py < 0 || py >= MAZE_PX_H as i32 {
            return true;
        }
        if px < 0 || px >= MAZE_PX_W as i32 {
            let r = py / TILE;
            // Tunnel corridor (row 14) and its horizontal border walls (rows 13 & 15)
            // extend cleanly off the left/right edges of the CRT with no end-cap.
            return !(13..=15).contains(&r);
        }
        cell_at_px(px, py) == Cell::Void
    };

    // Precompute squared distance to nearest walkable pixel (inner corridor wall)
    // and nearest outside pixel (outer cabinet double-border wall).
    let mut inner_solid = vec![false; MAZE_PX_W * MAZE_PX_H];
    let mut outer_solid = vec![false; MAZE_PX_W * MAZE_PX_H];

    for py in 0..MAZE_PX_H as i32 {
        for px in 0..MAZE_PX_W as i32 {
            let c = px / TILE;
            let r = py / TILE;
            if Maze::is_ghost_house_wall(c, r) || maze.get(c, r) != Cell::Wall {
                continue;
            }

            // Distance to walkable corridor: inset by 3px (d2 >= 10 -> radius ~3.16px)
            // giving exact 14-pixel-wide clear corridors with smooth rounded corners!
            let mut near_walk = false;
            'walk: for dy in -3..=3 {
                for dx in -3..=3 {
                    if dx * dx + dy * dy <= 10 && is_walkable_px(px + dx, py + dy) {
                        near_walk = true;
                        break 'walk;
                    }
                }
            }
            let idx = (py as usize) * MAZE_PX_W + (px as usize);
            inner_solid[idx] = !near_walk;

            // Distance to outside cabinet edge / void: inset by 1px for crisp double outer border
            let mut near_out = false;
            'out: for dy in -2..=2 {
                for dx in -2..=2 {
                    if dx * dx + dy * dy <= 2 && is_outside_px(px + dx, py + dy) {
                        near_out = true;
                        break 'out;
                    }
                }
            }
            outer_solid[idx] = !near_out;
        }
    }

    // Extract 1px boundary contours for inner corridor walls and outer double-border walls.
    let at_bool = |buf: &[bool], x: i32, y: i32| -> bool {
        if x < 0 || x >= MAZE_PX_W as i32 || y < 0 || y >= MAZE_PX_H as i32 {
            return false;
        }
        buf[(y as usize) * MAZE_PX_W + (x as usize)]
    };

    for py in 0..MAZE_PX_H as i32 {
        for px in 0..MAZE_PX_W as i32 {
            let idx = (py as usize) * MAZE_PX_W + (px as usize);
            let c = px / TILE;
            let r = py / TILE;
            if Maze::is_ghost_house_wall(c, r) || maze.get(c, r) != Cell::Wall {
                continue;
            }

            // Inner wall contour (edge of inner_solid facing corridor, not facing outside)
            if inner_solid[idx] && outer_solid[idx] {
                let mut edge_inner = false;
                for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                    let nx = px + dx;
                    let ny = py + dy;
                    if !at_bool(&inner_solid, nx, ny) && !is_outside_px(nx, ny) {
                        // Make sure neighbor isn't outside
                        let nc = nx.div_euclid(TILE);
                        let nr = ny.div_euclid(TILE);
                        if nx >= 0
                            && nx < MAZE_PX_W as i32
                            && ny >= 0
                            && ny < MAZE_PX_H as i32
                            && maze.get(nc, nr) != Cell::Void
                        {
                            edge_inner = true;
                            break;
                        }
                    }
                }
                if edge_inner {
                    mask[idx] = MASK_WALL;
                }
            }

            // Outer double-border contour (edge of outer_solid facing exterior/void)
            if outer_solid[idx] {
                let mut edge_outer = false;
                for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                    if !at_bool(&outer_solid, px + dx, py + dy) {
                        // Only draw outer line where the wall actually borders the exterior/void
                        let mut touches_out = false;
                        for oy in -3..=3 {
                            for ox in -3..=3 {
                                if ox * ox + oy * oy <= 9 && is_outside_px(px + ox, py + oy) {
                                    touches_out = true;
                                }
                            }
                        }
                        if touches_out {
                            edge_outer = true;
                            break;
                        }
                    }
                }
                if edge_outer {
                    mask[idx] = MASK_WALL;
                }
            }
        }
    }

    // Subtly round sharp 90° outer wall corners by 1px for the iconic Namco Pac-Man curve
    let snapshot = mask.clone();
    let is_wall_at = |x: i32, y: i32| -> bool {
        x >= 0
            && (x as usize) < MAZE_PX_W
            && y >= 0
            && (y as usize) < MAZE_PX_H
            && snapshot[(y as usize) * MAZE_PX_W + (x as usize)] == MASK_WALL
    };
    for py in 1..(MAZE_PX_H as i32 - 1) {
        for px in 1..(MAZE_PX_W as i32 - 1) {
            if !is_wall_at(px, py) {
                continue;
            }
            let l = is_wall_at(px - 1, py);
            let r = is_wall_at(px + 1, py);
            let u = is_wall_at(px, py - 1);
            let d = is_wall_at(px, py + 1);
            let count = (l as u8) + (r as u8) + (u as u8) + (d as u8);
            if count == 2 && !((l && r) || (u && d)) {
                let dx = if r { 1 } else { -1 };
                let dy = if d { 1 } else { -1 };
                // Only round convex corners whose interior diagonal is empty
                if !is_wall_at(px + dx, py + dy) && is_wall_at(px + dx * 2, py) && is_wall_at(px, py + dy * 2) {
                    mask[(py as usize) * MAZE_PX_W + (px as usize)] = MASK_BG;
                    mask[((py + dy) as usize) * MAZE_PX_W + ((px + dx) as usize)] = MASK_WALL;
                }
            }
        }
    }

    // Explicitly draw the iconic crisp double-walled Ghost House (`cols 10..=17, rows 12..=16`)
    // Outer rectangle: x = 83..140, y = 99..132; Inner rectangle: x = 86..137, y = 102..129
    let mut set_m = |x: i32, y: i32, val: u8| {
        if x >= 0 && (x as usize) < MAZE_PX_W && y >= 0 && (y as usize) < MAZE_PX_H {
            mask[(y as usize) * MAZE_PX_W + (x as usize)] = val;
        }
    };
    let draw_box = |set_m: &mut dyn FnMut(i32, i32, u8), x0: i32, y0: i32, x1: i32, y1: i32| {
        for x in x0..=x1 {
            set_m(x, y0, MASK_WALL);
            set_m(x, y1, MASK_WALL);
        }
        for y in y0..=y1 {
            set_m(x0, y, MASK_WALL);
            set_m(x1, y, MASK_WALL);
        }
    };
    // Clear ghost house region first
    for y in 96..136 {
        for x in 80..144 {
            set_m(x, y, MASK_BG);
        }
    }
    draw_box(&mut set_m, 83, 99, 140, 132);
    draw_box(&mut set_m, 86, 102, 137, 129);
    // Open the 2-tile doorway at cols 13..=14 (x = 104..120) and place the pink gate!
    for y in 99..=102 {
        for x in 104..120 {
            set_m(x, y, MASK_BG);
        }
    }
    // End-caps on the ghost house doorway
    for y in 99..=102 {
        set_m(103, y, MASK_WALL);
        set_m(120, y, MASK_WALL);
    }
    // 2px tall pink ghost-house door bar across x = 104..120
    for x in 104..120 {
        set_m(x, 100, MASK_DOOR);
        set_m(x, 101, MASK_DOOR);
    }

    mask
}
