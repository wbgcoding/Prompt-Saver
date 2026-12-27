use super::*;

#[test]
fn a_window_canvas_is_sized_from_the_visible_frame() {
    use crate::recording::window_size;
    assert_eq!(window_size(Some((0, 0, 1000, 700)), (1014, 707)), (1000, 700));
    assert_eq!(window_size(None, (1014, 707)), (1014, 707));
}
