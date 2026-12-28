//! The worker is single-threaded. All object getters below transfer one
//! reference (Atspi-2.0.gir); glib::Object releases it on drop.
#![allow(unsafe_code)]
use super::{Point, Rect};
use gtk::glib::{self, Object, prelude::*, translate::from_glib_full};
use std::ptr::null_mut;

#[allow(
    dead_code,
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    clippy::all
)]
mod ffi {
    include!(concat!(env!("OUT_DIR"), "/atspi.rs"));
}
pub(super) use ffi::*;

#[derive(Clone, PartialEq)]
pub struct Node(Object);
pub struct States(Object);

unsafe fn owned<T>(ptr: *mut T) -> Option<Object> {
    // SAFETY: callers only supply a transfer-full GObject or null.
    unsafe { from_glib_full(ptr.cast::<glib::gobject_ffi::GObject>()) }
}
pub fn init() {
    unsafe {
        atspi_init();
        atspi_set_timeout(400, 1000);
    }
}
impl States {
    pub fn has(&self, state: AtspiStateType) -> bool {
        unsafe { atspi_state_set_contains(self.0.as_ptr().cast(), state) != 0 }
    }
}
impl Node {
    fn ptr(&self) -> *mut AtspiAccessible {
        self.0.as_ptr().cast()
    }
    pub fn desktop() -> Option<Self> {
        unsafe { owned(atspi_get_desktop(0)).map(Self) }
    }
    pub fn pid(&self) -> u32 {
        unsafe { atspi_accessible_get_process_id(self.ptr(), null_mut()) }
    }
    pub fn role(&self) -> AtspiRole {
        unsafe { atspi_accessible_get_role(self.ptr(), null_mut()) }
    }
    pub fn states(&self) -> Option<States> {
        unsafe { owned(atspi_accessible_get_state_set(self.ptr())).map(States) }
    }
    pub fn clear(&self) {
        unsafe { atspi_accessible_clear_cache(self.ptr()) }
    }
    pub fn parent(&self) -> Option<Self> {
        unsafe { owned(atspi_accessible_get_parent(self.ptr(), null_mut())).map(Self) }
    }
    pub fn children(&self) -> impl DoubleEndedIterator<Item = Self> + '_ {
        let n = unsafe { atspi_accessible_get_child_count(self.ptr(), null_mut()) };
        (0..n.min(3000)).filter_map(|i| unsafe {
            owned(atspi_accessible_get_child_at_index(
                self.ptr(),
                i,
                null_mut(),
            ))
            .map(Self)
        })
    }
    fn component(&self) -> Option<Object> {
        unsafe { owned(atspi_accessible_get_component_iface(self.ptr())) }
    }
    pub fn rect(&self) -> Option<Rect> {
        let c = self.component()?;
        unsafe {
            let r =
                atspi_component_get_extents(c.as_ptr().cast(), ATSPI_COORD_TYPE_WINDOW, null_mut());
            let v = r.as_ref()?;
            let result = [v.x, v.y, v.width, v.height];
            glib::gobject_ffi::g_boxed_free(atspi_rect_get_type() as _, r.cast());
            Some(result)
        }
    }
    pub fn child_at(&self, [x, y]: Point) -> Option<Self> {
        let c = self.component()?;
        unsafe {
            owned(atspi_component_get_accessible_at_point(
                c.as_ptr().cast(),
                x,
                y,
                ATSPI_COORD_TYPE_WINDOW,
                null_mut(),
            ))
            .map(Self)
        }
    }
    pub fn text(&self, [x, y]: Point, selectable: bool) -> bool {
        unsafe {
            let Some(text) = owned(atspi_accessible_get_text_iface(self.ptr())) else {
                return false;
            };
            let ptr = text.as_ptr().cast();
            atspi_text_get_character_count(ptr, null_mut()) > 0
                && (selectable
                    || atspi_text_get_offset_at_point(
                        ptr,
                        x,
                        y,
                        ATSPI_COORD_TYPE_WINDOW,
                        null_mut(),
                    ) >= 0)
        }
    }

    pub fn select_range(&self, a: Point, b: Point) -> bool {
        unsafe {
            let Some(text) = owned(atspi_accessible_get_text_iface(self.ptr())) else {
                return false;
            };
            let ptr = text.as_ptr().cast();
            let offset = |[x, y]: Point| {
                atspi_text_get_offset_at_point(ptr, x, y, ATSPI_COORD_TYPE_WINDOW, null_mut())
            };
            let (a, b) = (offset(a), offset(b));
            let (lo, hi) = (a.min(b), a.max(b));
            if lo < 0 || hi > atspi_text_get_character_count(ptr, null_mut()) {
                return false;
            }
            match atspi_text_get_n_selections(ptr, null_mut()) {
                0 => atspi_text_add_selection(ptr, lo, hi, null_mut()) != 0,
                1 => atspi_text_set_selection(ptr, 0, lo, hi, null_mut()) != 0,
                _ => false,
            }
        }
    }
    pub fn named(&self, expected: &str, description: bool) -> bool {
        unsafe {
            let ptr = if description {
                atspi_accessible_get_description(self.ptr(), null_mut())
            } else {
                atspi_accessible_get_name(self.ptr(), null_mut())
            };
            let value: Option<glib::GString> = from_glib_full(ptr);
            value.as_deref() == Some(expected)
        }
    }
    pub fn select_tab(&self) -> bool {
        let Some(parent) = self.parent() else {
            return false;
        };
        unsafe {
            let Some(sel) = owned(atspi_accessible_get_selection_iface(parent.ptr())) else {
                return false;
            };
            let index = atspi_accessible_get_index_in_parent(self.ptr(), null_mut());
            index >= 0
                && parent.children().nth(index as usize).as_ref() == Some(self)
                && atspi_selection_select_child(sel.as_ptr().cast(), index, null_mut()) != 0
        }
    }
}
