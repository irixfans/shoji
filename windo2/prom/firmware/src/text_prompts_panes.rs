//! The tab pane: a window with a column of 24 pixel tabs, each labelled to its right, one of them current.
//! The routines run over `Panes` so the host tests can replay them.

use crate::gui_toolkit::device::Pen;
use crate::text_prompts::draw_tab_on;
use crate::text_prompts_regs::*;

/// What the pane routines ask of memory, the heap, the window list and the toolkit's text drawing; the
/// colour, move and blit calls are the `Pen`'s.
pub trait Panes: Pen {
    fn r8(&self, a: u32) -> u8;
    fn r16(&self, a: u32) -> u16;
    fn r32(&self, a: u32) -> u32;
    fn w8(&mut self, a: u32, v: u8);
    fn w16(&mut self, a: u32, v: u16);
    fn w32(&mut self, a: u32, v: u32);
    /// The toolkit's allocator (0x8103d108).
    fn alloc(&mut self, size: u32) -> u32;
    fn free(&mut self, p: u32);
    /// Put a window at the head of the window list (0x8103cce0) and take one down again (0x8103cd04).
    fn link(&mut self, w: u32);
    fn take_down(&mut self, w: u32);
    /// Paint a window's rectangle grey (0x8103c7a8).
    fn grey(&mut self, w: u32);
    /// Draw `text` until its advances reach `limit` (0x8103f054).
    fn label(&mut self, text: u32, style: u32, limit: i32);
    /// Where the window handlers of a pane and of a tab are.
    fn pane_handler(&self) -> u32;
    fn tab_handler(&self) -> u32;
}

fn strlen(env: &impl Panes, s: u32) -> u32 {
    let mut n = 0;
    while env.r8(s + n) != 0 {
        n += 1;
    }
    n
}

fn strcpy(env: &mut impl Panes, dst: u32, src: u32) {
    let mut i = 0;
    loop {
        let b = env.r8(src + i);
        env.w8(dst + i, b);
        if b == 0 {
            return;
        }
        i += 1;
    }
}

/// 0x81042e14: a pane at `(x, y)`, `w` wide and `h` tall, with room for one tab per 28 pixels of height.
pub fn new_pane(env: &mut impl Panes, x: u32, y: u32, w: u32, h: u32) -> u32 {
    let pane = env.alloc(PANE_SIZE);
    let capacity = (h as i32) / TAB_STEP;
    env.w16(pane + W_KIND, KIND_PANE);
    env.w16(pane + W_FLAGS, 0);
    let handler = env.pane_handler();
    env.w32(pane + W_HANDLER, handler);
    env.w32(pane + W_X0, x);
    env.w32(pane + W_Y0, y);
    env.w32(pane + W_X1, x.wrapping_add(w).wrapping_sub(1));
    env.w32(pane + W_Y1, y.wrapping_add(h).wrapping_sub(1));
    env.w32(pane + PANE_CURRENT, 0);
    env.w32(pane + PANE_COUNT, 0);
    env.w32(pane + PANE_CAPACITY, capacity as u32);
    let tabs = env.alloc((capacity as u32).wrapping_mul(TAB_SIZE));
    env.w32(pane + PANE_TABS, tabs);
    env.link(pane);
    pane
}

/// 0x81042ed0: add a tab labelled with a copy of `label` below the others; it becomes the current tab when
/// it is the first or `select` is not zero. Returns the tab, or 0 when the pane has no room.
pub fn add_tab(env: &mut impl Panes, pane: u32, label: u32, select: u32) -> u32 {
    let count = env.r32(pane + PANE_COUNT);
    if env.r32(pane + PANE_CAPACITY) == count {
        return 0;
    }
    let tab = env.r32(pane + PANE_TABS).wrapping_add(count.wrapping_mul(TAB_SIZE));
    let len = strlen(env, label);
    let copy = env.alloc(len + 1);
    env.w32(tab + TAB_LABEL, copy);
    strcpy(env, copy, label);
    let count = env.r32(pane + PANE_COUNT);
    env.w32(pane + PANE_COUNT, count.wrapping_add(1));
    if count == 0 || select != 0 {
        env.w32(pane + PANE_CURRENT, tab);
    }
    env.w16(tab + W_KIND, KIND_TAB);
    let x0 = env.r32(pane + W_X0);
    env.w32(tab + W_X0, x0);
    env.w32(tab + W_X1, env.r32(pane + W_X0).wrapping_add(TAB_HEIGHT as u32));
    let count = env.r32(pane + PANE_COUNT);
    env.w16(tab + W_FLAGS, TAB_FLAGS);
    let y0 = env.r32(pane + W_Y1).wrapping_sub(count.wrapping_mul(TAB_STEP as u32));
    env.w32(tab + W_Y0, y0);
    env.w32(tab + W_Y1, y0.wrapping_add(TAB_HEIGHT as u32));
    env.w32(tab + W_STATE, 0);
    let handler = env.tab_handler();
    env.w32(tab + W_HANDLER, handler);
    env.w32(tab + TAB_PANE, pane);
    env.w32(tab + TAB_SPARE, 0);
    env.link(tab);
    tab
}

/// 0x81042fe0: take every tab down, free its label, and redraw the empty pane.
pub fn clear_tabs(env: &mut impl Panes, pane: u32) {
    let mut offset = 0u32;
    let mut i = 0i32;
    if (env.r32(pane + PANE_COUNT) as i32) > 0 {
        loop {
            let label = env.r32(env.r32(pane + PANE_TABS).wrapping_add(offset) + TAB_LABEL);
            env.free(label);
            let tab = env.r32(pane + PANE_TABS).wrapping_add(offset);
            env.take_down(tab);
            i += 1;
            offset = offset.wrapping_add(TAB_SIZE);
            if i >= env.r32(pane + PANE_COUNT) as i32 {
                break;
            }
        }
    }
    env.w32(pane + PANE_COUNT, 0);
    env.w32(pane + PANE_CURRENT, 0);
    draw_pane(env, pane);
}

/// 0x81043064: make tab number `index` the current one without redrawing; returns the tab that was
/// current, or 0 when there is no such tab.
pub fn select_tab(env: &mut impl Panes, pane: u32, index: i32) -> u32 {
    if index >= env.r32(pane + PANE_COUNT) as i32 {
        return 0;
    }
    let old = env.r32(pane + PANE_CURRENT);
    let tab = env.r32(pane + PANE_TABS).wrapping_add((index as u32).wrapping_mul(TAB_SIZE));
    env.w32(pane + PANE_CURRENT, tab);
    old
}

/// 0x810430a4: the current tab.
pub fn current_tab(env: &impl Panes, pane: u32) -> u32 {
    env.r32(pane + PANE_CURRENT)
}

/// 0x81043184: draw one tab, marked as such when its pane's current tab is it.
pub fn draw_tab(env: &mut impl Panes, tab: u32) {
    let pane = env.r32(tab + TAB_PANE);
    let state = env.r32(tab + W_STATE);
    let flags = env.r16(tab + W_FLAGS);
    let (x, y) = (env.r32(tab + W_X0) as i32, env.r32(tab + W_Y0) as i32);
    let current = env.r32(pane + PANE_CURRENT) == tab;
    draw_tab_on(env, x, y, state, flags, current);
}

/// 0x810430ac: draw every tab with its label to the right; a pane inside another is painted grey first.
pub fn draw_pane(env: &mut impl Panes, pane: u32) {
    if env.r32(pane + W_PARENT) != 0 {
        env.grey(pane);
    }
    let mut tab = env.r32(pane + PANE_TABS);
    if (env.r32(pane + PANE_COUNT) as i32) > 0 {
        let mut i = 0i32;
        loop {
            draw_tab(env, tab);
            env.colour(0);
            let (x1, y0) = (env.r32(tab + W_X1), env.r32(tab + W_Y0));
            env.move_to(x1.wrapping_add(LABEL_DX) as i32, y0.wrapping_add(LABEL_DY) as i32);
            let label = env.r32(tab + TAB_LABEL);
            let limit = env.r32(pane + W_X1).wrapping_sub(x1).wrapping_sub(LABEL_DX) as i32;
            env.label(label, LABEL_STYLE, limit);
            i += 1;
            tab = tab.wrapping_add(TAB_SIZE);
            if i >= env.r32(pane + PANE_COUNT) as i32 {
                break;
            }
        }
    }
}

/// 0x81042d40: a pane's window handler: draw, or free its tabs, their array and itself.
pub fn pane_event(env: &mut impl Panes, pane: u32, event: u32) {
    match event {
        EVENT_DRAW => draw_pane(env, pane),
        EVENT_FREE => {
            clear_tabs(env, pane);
            let tabs = env.r32(pane + PANE_TABS);
            env.free(tabs);
            env.free(pane);
        }
        _ => {}
    }
}

/// 0x81042da0: a tab's window handler: draw, or on a click make it the current tab and redraw the tab
/// that was current and this one.
pub fn tab_event(env: &mut impl Panes, tab: u32, event: u32) {
    match event {
        EVENT_DRAW => draw_tab(env, tab),
        EVENT_CLICK => {
            let pane = env.r32(tab + TAB_PANE);
            let old = env.r32(pane + PANE_CURRENT);
            if old == tab {
                return;
            }
            env.w32(pane + PANE_CURRENT, tab);
            if old != 0 {
                draw_tab(env, old);
            }
            draw_tab(env, tab);
        }
        _ => {}
    }
}
