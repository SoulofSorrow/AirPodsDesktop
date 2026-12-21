use apd_core::taskbar::{layout, restored_task_buttons, rows, Rect, HEIGHT, WIDTH};

#[test]
fn horizontal_taskbar_makes_room_at_the_end() {
    let buttons = Rect { x: 200, y: 0, width: 1200, height: 48 };
    let result = layout(1500, 48, buttons, 96, true);
    assert_eq!(result.display, Rect { x: 1500 - WIDTH, y: 0, width: WIDTH, height: 48 });
    assert_eq!(result.task_buttons.width, 1500 - WIDTH - 200);
    assert_eq!(restored_task_buttons(1500, 48, result.task_buttons, true).width, 1300);
}

#[test]
fn vertical_taskbar_makes_room_at_the_bottom_and_scales_with_dpi() {
    let buttons = Rect { x: 0, y: 100, width: 62, height: 800 };
    let result = layout(62, 1000, buttons, 144, false);
    assert_eq!(result.display, Rect { x: 0, y: 1000 - 60, width: 62, height: 60 });
    assert_eq!(result.task_buttons.height, 1000 - 60 - 100);
    assert_eq!(layout(62, 1000, buttons, 0, false).display.height, HEIGHT);
}

#[test]
fn tiny_bands_never_get_negative_buttons() {
    let buttons = Rect { x: 50, y: 0, width: 10, height: 40 };
    assert_eq!(layout(80, 40, buttons, 96, true).task_buttons.width, 0);
}

#[test]
fn rows_are_centred_in_the_display() {
    let two = rows(2, 60, 40, 96);
    assert_eq!(two.len(), 2);
    assert_eq!(two[0].content.y, 2);
    assert_eq!(two[1].content.y, 20);
    assert_eq!(two[0].badge, Rect { x: 6, y: 5, width: 12, height: 12 });
    assert_eq!(two[0].content.x, 22);
    let one = rows(1, 60, 40, 96);
    assert_eq!(one[0].content.y, 11);
    assert!(rows(0, 60, 40, 96).is_empty());
    assert_eq!(rows(5, 60, 40, 96).len(), 2);
}
