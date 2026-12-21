//! Geometry of the battery display docked into the Windows taskbar, next to the task buttons.
//!
//! ```text
//! +--------------------------- ReBarWindow32 ---------------------------+
//! |  Start and pins  |  MSTaskSwWClass (task buttons)  |  battery display |
//! +---------------------------------------------------------------------+
//! ```

/// A rectangle in pixels, relative to the taskbar's band window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Size of the display in pixels at 96 DPI.
pub const WIDTH: i32 = 60;
pub const HEIGHT: i32 = 40;
const DEFAULT_DPI: u32 = 96;

fn scale(value: i32, dpi: u32) -> i32 {
    let dpi = if dpi == 0 { DEFAULT_DPI } else { dpi };
    (f64::from(value) * f64::from(dpi) / f64::from(DEFAULT_DPI)).round() as i32
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// Where the display goes, in physical pixels.
    pub display: Rect,
    /// The task buttons, shrunk to make room (only applied before Windows 11).
    pub task_buttons: Rect,
}

/// Puts the display at the end of the band and shrinks the task buttons by its size.
#[must_use]
pub fn layout(band_width: i32, band_height: i32, task_buttons: Rect, dpi: u32, horizontal: bool) -> Layout {
    let mut buttons = task_buttons;
    let display = if horizontal {
        let width = scale(WIDTH, dpi);
        buttons.width = (band_width - width - task_buttons.x).max(0);
        Rect { x: band_width - width, y: 0, width, height: task_buttons.height }
    } else {
        let height = scale(HEIGHT, dpi);
        buttons.height = (band_height - height - task_buttons.y).max(0);
        Rect { x: 0, y: band_height - height, width: task_buttons.width, height }
    };
    Layout { display, task_buttons: buttons }
}

/// The task buttons as they were before the display took its room.
#[must_use]
pub fn restored_task_buttons(band_width: i32, band_height: i32, task_buttons: Rect, horizontal: bool) -> Rect {
    let mut restored = task_buttons;
    if horizontal {
        restored.width = (band_width - task_buttons.x).max(0);
    } else {
        restored.height = (band_height - task_buttons.y).max(0);
    }
    restored
}

/// One line per pod: a side badge, then the level as text or as a bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub badge: Rect,
    pub content: Rect,
}

/// Rows for one or two pods inside a display of `width` x `height`, scaled for `dpi`.
#[must_use]
pub fn rows(count: usize, width: i32, height: i32, dpi: u32) -> Vec<Row> {
    let badge = scale(12, dpi);
    let gap = scale(4, dpi);
    let row_height = scale(18, dpi);
    let count = count.min(2);
    let total = i32::try_from(count).unwrap_or(0) * row_height;
    let top = (height - total) / 2;
    // Centre badge and content as a group: badge, gap, content of up to 32 px.
    let content_width = scale(32, dpi).min(width - badge - 2 * gap).max(0);
    let left = ((width - badge - gap - content_width) / 2).max(0);
    (0..count)
        .map(|index| {
            let y = top + i32::try_from(index).unwrap_or(0) * row_height;
            Row {
                badge: Rect { x: left, y: y + (row_height - badge) / 2, width: badge, height: badge },
                content: Rect { x: left + badge + gap, y, width: content_width, height: row_height },
            }
        })
        .collect()
}
