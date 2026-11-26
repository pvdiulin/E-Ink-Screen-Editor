use crate::{
    graphics::{HEIGHT, WIDTH},
    layout::{Bounds, Element, ElementKind, Layout, MAX_ELEMENTS},
};

#[derive(Default)]
pub struct Editor {
    pub selected: Option<usize>,
    drag: Option<Drag>,
}

#[derive(Clone, Copy)]
struct Drag {
    index: usize,
    offset_x: i32,
    offset_y: i32,
}

#[derive(Clone, Copy)]
pub enum NewElement {
    Text,
    Line,
    Rect,
    Circle,
    History,
}

impl Editor {
    pub fn selected_element<'a>(&self, layout: &'a Layout) -> Option<&'a Element> {
        layout.elements.get(self.selected?)
    }

    pub fn selected_element_mut<'a>(&self, layout: &'a mut Layout) -> Option<&'a mut Element> {
        layout.elements.get_mut(self.selected?)
    }

    pub fn clear_selection(&mut self) {
        self.selected = None;
        self.finish_drag();
    }

    pub fn select_next(&mut self, layout: &Layout, backwards: bool) {
        self.finish_drag();
        let Some(last) = layout.elements.len().checked_sub(1) else {
            self.selected = None;
            return;
        };
        self.selected = Some(match self.selected.filter(|&index| index <= last) {
            Some(index) if backwards => index.checked_sub(1).unwrap_or(last),
            Some(index) => (index + 1) % layout.elements.len(),
            None if backwards => last,
            None => 0,
        });
    }

    pub fn select_at(&mut self, layout: &Layout, x: i32, y: i32, tick: u32) {
        self.clear_selection();
        if !(0..WIDTH as i32).contains(&x) || !(0..HEIGHT as i32).contains(&y) {
            return;
        }
        if let Some(index) = layout
            .elements
            .iter()
            .rposition(|element| element.hit_test(x, y, tick))
        {
            let element = &layout.elements[index];
            self.selected = Some(index);
            self.drag = Some(Drag {
                index,
                offset_x: x - element.x,
                offset_y: y - element.y,
            });
        }
    }

    pub fn drag_to(&mut self, layout: &mut Layout, x: i32, y: i32, tick: u32) -> bool {
        let Some(drag) = self.drag else {
            return false;
        };
        if self.selected != Some(drag.index) {
            self.finish_drag();
            return false;
        }
        self.selected_element_mut(layout).is_some_and(|element| {
            move_element(
                element,
                x.saturating_sub(drag.offset_x),
                y.saturating_sub(drag.offset_y),
                tick,
            )
        })
    }

    pub fn finish_drag(&mut self) {
        self.drag = None;
    }

    pub fn nudge(&mut self, layout: &mut Layout, dx: i32, dy: i32, tick: u32) -> bool {
        let Some(element) = self.selected_element(layout) else {
            return false;
        };
        let x = element.x.saturating_add(dx);
        let y = element.y.saturating_add(dy);
        self.set_position(layout, x, y, tick)
    }

    pub fn set_position(&mut self, layout: &mut Layout, x: i32, y: i32, tick: u32) -> bool {
        self.finish_drag();
        self.selected_element_mut(layout)
            .is_some_and(|element| move_element(element, x, y, tick))
    }

    pub fn constrain_selected(&mut self, layout: &mut Layout, tick: u32) -> bool {
        self.nudge(layout, 0, 0, tick)
    }

    pub fn add(&mut self, layout: &mut Layout, kind: NewElement, tick: u32) -> bool {
        if layout.elements.len() >= MAX_ELEMENTS {
            return false;
        }
        let kind = match kind {
            NewElement::Text => ElementKind::Text {
                text: String::from("TEXT"),
                scale: 3,
                binding: None,
            },
            NewElement::Line => ElementKind::Line { dx: 80, dy: 0 },
            NewElement::Rect => ElementKind::Rect {
                width: 120,
                height: 80,
                filled: false,
            },
            NewElement::Circle => ElementKind::Circle { radius: 25 },
            NewElement::History => ElementKind::History {
                width: 260,
                height: 100,
            },
        };
        let mut element = Element { x: 0, y: 0, kind };
        let bounds = element.bounds(tick);
        let x = (WIDTH as i32 - bounds.width) / 2 - bounds.x;
        let y = (HEIGHT as i32 - bounds.height) / 2 - bounds.y;
        move_element(&mut element, x, y, tick);
        self.finish_drag();
        self.selected = Some(layout.elements.len());
        layout.elements.push(element);
        true
    }

    pub fn delete(&mut self, layout: &mut Layout) -> bool {
        self.finish_drag();
        let Some(index) = self
            .selected
            .take()
            .filter(|&index| index < layout.elements.len())
        else {
            return false;
        };
        layout.elements.remove(index);
        self.selected = layout
            .elements
            .len()
            .checked_sub(1)
            .map(|last| index.min(last));
        true
    }
}

fn move_element(element: &mut Element, x: i32, y: i32, tick: u32) -> bool {
    let Bounds {
        x: left,
        y: top,
        width,
        height,
    } = element.bounds(tick);
    let offset_x = element.x - left;
    let offset_y = element.y - top;
    let max_x = (WIDTH as i32 - width).max(0);
    let max_y = (HEIGHT as i32 - height).max(0);
    let x = x.saturating_sub(offset_x).clamp(0, max_x) + offset_x;
    let y = y.saturating_sub(offset_y).clamp(0, max_y) + offset_y;
    let changed = (element.x, element.y) != (x, y);
    element.x = x;
    element.y = y;
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_preserves_mouse_offset_and_selects_the_topmost_element() {
        let rect = || Element {
            x: 10,
            y: 20,
            kind: ElementKind::Rect {
                width: 12,
                height: 10,
                filled: true,
            },
        };
        let mut layout = Layout {
            elements: vec![rect(), rect()],
        };
        let mut editor = Editor::default();
        editor.select_at(&layout, 13, 24, 0);
        assert_eq!(editor.selected, Some(1));
        assert!(!editor.drag_to(&mut layout, 13, 24, 0));
        assert!(editor.drag_to(&mut layout, 45, 60, 0));
        assert_eq!((layout.elements[0].x, layout.elements[0].y), (10, 20));
        assert_eq!((layout.elements[1].x, layout.elements[1].y), (42, 56));

        editor.finish_drag();
        assert!(!editor.drag_to(&mut layout, 50, 60, 0));
    }

    #[test]
    fn movement_clamps_both_ends_of_a_line() {
        let mut layout = Layout {
            elements: vec![Element {
                x: 20,
                y: 15,
                kind: ElementKind::Line { dx: -12, dy: 0 },
            }],
        };
        let mut editor = Editor::default();
        editor.select_at(&layout, 17, 15, 0);
        assert!(editor.drag_to(&mut layout, -100, 1000, 0));
        assert_eq!((layout.elements[0].x, layout.elements[0].y), (12, 479));

        assert!(editor.set_position(&mut layout, 800, 2, 0));
        assert_eq!((layout.elements[0].x, layout.elements[0].y), (799, 2));
    }

    #[test]
    fn oversized_text_keeps_its_origin_on_screen() {
        let mut layout = Layout {
            elements: vec![Element {
                x: 20,
                y: 15,
                kind: ElementKind::Text {
                    text: "W".repeat(crate::layout::MAX_TEXT_BYTES),
                    scale: 2,
                    binding: None,
                },
            }],
        };
        let mut editor = Editor::default();
        editor.select_next(&layout, false);
        assert!(editor.set_position(&mut layout, -1000, 25, 0));
        assert_eq!((layout.elements[0].x, layout.elements[0].y), (0, 25));
    }
}
