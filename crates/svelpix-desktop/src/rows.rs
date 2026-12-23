//! Lists of text rows that never rest on half a row: the visible height is a
//! whole number of rows, and one notch of the mouse wheel moves whole rows.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::component::ElementExt as _;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::{
    EntityId, IntoElement, ParentElement as _, Pixels, Rems, Styled as _, UniformList,
    UniformListScrollHandle, Window, div, px,
};

/// Scroll state of one list.
#[derive(Clone, Default)]
pub struct Rows {
    pub scroll: UniformListScrollHandle,
    /// Height the list may use, known after its first layout.
    space: Rc<Cell<Pixels>>,
}

/// `height` on whole device pixels, so rows and wheel steps add up exactly.
pub fn row_height(height: Rems, window: &Window) -> Pixels {
    window.pixel_snap(height.to_pixels(window.rem_size()))
}

/// The largest whole number of rows in `space`, and at least one.
fn whole_rows(space: Pixels, row: Pixels) -> Pixels {
    row * (space / row + 0.01).floor().max(1.)
}

impl Rows {
    /// `list`, whose rows are all `row` high, in the space its parent leaves.
    pub fn render(&self, list: UniformList, row: Pixels, view: EntityId) -> impl IntoElement {
        let space = self.space.clone();
        let known = space.get();
        let list = list
            .track_scroll(&self.scroll)
            .w_full()
            // The wheel scrolls by lines of this height.
            .line_height(row);
        // The scrollbar sits on a fixed parent: on the list itself it would
        // scroll away with the rows.
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .on_prepaint(move |bounds, window, _| {
                if space.replace(bounds.size.height) != bounds.size.height {
                    window.on_next_frame(move |_, cx| cx.notify(view));
                }
            })
            .child(if known > px(0.) {
                list.h(whole_rows(known, row))
            } else {
                list.h_full()
            })
            .vertical_scrollbar(&self.scroll)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_whole_rows_are_visible() {
        assert_eq!(whole_rows(px(100.), px(26.)), px(78.));
        assert_eq!(whole_rows(px(104.), px(26.)), px(104.));
        assert_eq!(whole_rows(px(10.), px(26.)), px(26.));
    }
}
