//! The allocator and container helpers that libyaml exports. C: src/api.c (`yaml_malloc` ... `yaml_queue_extend`).
//!
//! Everything handed to C is allocated with `libc::malloc`, so `free()` and `yaml_free()` are interchangeable.

use crate::structs::*;
use libc::{c_int, c_void};
use std::ptr;

/// C: `yaml_malloc`.
#[no_mangle]
pub unsafe extern "C" fn yaml_malloc(size: usize) -> *mut c_void {
    // SAFETY: plain libc allocation; a zero size is bumped to 1 like the C.
    unsafe { libc::malloc(if size != 0 { size } else { 1 }) }
}

/// C: `yaml_realloc`.
#[no_mangle]
pub unsafe extern "C" fn yaml_realloc(ptr: *mut c_void, size: usize) -> *mut c_void {
    let size = if size != 0 { size } else { 1 };
    // SAFETY: the caller passes NULL or a pointer from yaml_malloc/yaml_realloc.
    unsafe {
        if ptr.is_null() {
            libc::malloc(size)
        } else {
            libc::realloc(ptr, size)
        }
    }
}

/// C: `yaml_free`.
#[no_mangle]
pub unsafe extern "C" fn yaml_free(ptr: *mut c_void) {
    if !ptr.is_null() {
        // SAFETY: the caller passes a pointer from yaml_malloc/yaml_realloc/malloc.
        unsafe { libc::free(ptr) }
    }
}

/// C: `yaml_strdup`.
#[no_mangle]
pub unsafe extern "C" fn yaml_strdup(s: *const yaml_char_t) -> *mut yaml_char_t {
    if s.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: `s` is a NUL-terminated string by contract.
    unsafe { libc::strdup(s as *const libc::c_char) as *mut yaml_char_t }
}

/// C: `yaml_string_extend`: doubles a string buffer, zero-filling the new half.
#[no_mangle]
pub unsafe extern "C" fn yaml_string_extend(
    start: *mut *mut yaml_char_t,
    pointer: *mut *mut yaml_char_t,
    end: *mut *mut yaml_char_t,
) -> c_int {
    // SAFETY: the three pointers address the fields of one live string buffer (start <= pointer <= end).
    unsafe {
        let used = (*end as usize).wrapping_sub(*start as usize);
        let new_start =
            yaml_realloc(*start as *mut c_void, used.wrapping_mul(2)) as *mut yaml_char_t;
        if new_start.is_null() {
            return 0;
        }
        ptr::write_bytes(new_start.add(used), 0, used);
        let pointer_off = (*pointer as usize).wrapping_sub(*start as usize);
        *pointer = new_start.add(pointer_off);
        *end = new_start.add(used * 2);
        *start = new_start;
    }
    1
}

/// C: `yaml_string_join`: appends string B to string A, growing A as needed.
#[no_mangle]
pub unsafe extern "C" fn yaml_string_join(
    a_start: *mut *mut yaml_char_t,
    a_pointer: *mut *mut yaml_char_t,
    a_end: *mut *mut yaml_char_t,
    b_start: *mut *mut yaml_char_t,
    b_pointer: *mut *mut yaml_char_t,
    _b_end: *mut *mut yaml_char_t,
) -> c_int {
    // SAFETY: pointers address the fields of two live string buffers, as in the C contract.
    unsafe {
        if *b_start == *b_pointer {
            return 1;
        }
        let blen = (*b_pointer as usize).wrapping_sub(*b_start as usize);
        while ((*a_end as usize).wrapping_sub(*a_pointer as usize)) <= blen {
            if yaml_string_extend(a_start, a_pointer, a_end) == 0 {
                return 0;
            }
        }
        ptr::copy_nonoverlapping(*b_start, *a_pointer, blen);
        *a_pointer = (*a_pointer).add(blen);
    }
    1
}

/// C: `yaml_stack_extend`: doubles a stack (limit: INT_MAX / 2 bytes).
#[no_mangle]
pub unsafe extern "C" fn yaml_stack_extend(
    start: *mut *mut c_void,
    top: *mut *mut c_void,
    end: *mut *mut c_void,
) -> c_int {
    // SAFETY: the three pointers address the fields of one live stack.
    unsafe {
        let used = (*end as usize).wrapping_sub(*start as usize);
        if used >= (c_int::MAX / 2) as usize {
            return 0;
        }
        let new_start = yaml_realloc(*start, used * 2);
        if new_start.is_null() {
            return 0;
        }
        let top_off = (*top as usize).wrapping_sub(*start as usize);
        *top = (new_start as *mut u8).add(top_off) as *mut c_void;
        *end = (new_start as *mut u8).add(used * 2) as *mut c_void;
        *start = new_start;
    }
    1
}

/// C: `yaml_queue_extend`: doubles a full queue and/or moves its content back to the start of the buffer.
#[no_mangle]
pub unsafe extern "C" fn yaml_queue_extend(
    start: *mut *mut c_void,
    head: *mut *mut c_void,
    tail: *mut *mut c_void,
    end: *mut *mut c_void,
) -> c_int {
    // SAFETY: the four pointers address the fields of one live queue.
    unsafe {
        if *start == *head && *tail == *end {
            let used = (*end as usize).wrapping_sub(*start as usize);
            let new_start = yaml_realloc(*start, used * 2);
            if new_start.is_null() {
                return 0;
            }
            let head_off = (*head as usize).wrapping_sub(*start as usize);
            let tail_off = (*tail as usize).wrapping_sub(*start as usize);
            *head = (new_start as *mut u8).add(head_off) as *mut c_void;
            *tail = (new_start as *mut u8).add(tail_off) as *mut c_void;
            *end = (new_start as *mut u8).add(used * 2) as *mut c_void;
            *start = new_start;
        }
        if *tail == *end {
            let len = (*tail as usize).wrapping_sub(*head as usize);
            if *head != *tail {
                ptr::copy(*head as *const u8, *start as *mut u8, len);
            }
            *tail = (*start as *mut u8).add(len) as *mut c_void;
            *head = *start;
        }
    }
    1
}

// ---- helpers for the rest of the crate ------------------------------------------------------------------------

/// `malloc(n * size_of::<T>())`, aborting on allocation failure like Rust does (the C `YAML_MEMORY_ERROR` paths
/// are not reproduced).
pub(crate) unsafe fn alloc_array<T>(n: usize) -> *mut T {
    // SAFETY: plain allocation.
    let p = unsafe { yaml_malloc(n.saturating_mul(std::mem::size_of::<T>())) } as *mut T;
    if p.is_null() {
        std::process::abort();
    }
    p
}

/// A NUL-terminated malloc'd copy of `bytes` (the C `YAML_MALLOC(len+1)` + `memcpy`).
pub(crate) unsafe fn dup_bytes(bytes: &[u8]) -> *mut yaml_char_t {
    // SAFETY: the allocation has room for `len + 1` bytes.
    unsafe {
        let p = alloc_array::<u8>(bytes.len() + 1);
        ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        *p.add(bytes.len()) = 0;
        p
    }
}

impl<T: Copy> Stack3<T> {
    /// C: `STACK_INIT` with `INITIAL_STACK_SIZE` (16) elements.
    pub(crate) unsafe fn init(&mut self) {
        self.init_with_capacity(16);
    }

    /// `STACK_INIT` with a chosen capacity (at least 1).
    pub(crate) unsafe fn init_with_capacity(&mut self, cap: usize) {
        let cap = cap.max(1);
        // SAFETY: fresh allocation of `cap` elements.
        unsafe {
            self.start = alloc_array::<T>(cap);
            self.top = self.start;
            self.end = self.start.add(cap);
        }
    }

    /// Number of elements (`top - start`).
    pub(crate) unsafe fn len(&self) -> usize {
        if self.start.is_null() {
            0
        } else {
            // SAFETY: top and start point into one allocation.
            unsafe { self.top.offset_from(self.start) as usize }
        }
    }

    /// C: `PUSH`. Returns false when the stack cannot grow.
    pub(crate) unsafe fn push(&mut self, value: T) -> bool {
        // SAFETY: the stack fields describe one live allocation; yaml_stack_extend keeps them consistent.
        unsafe {
            if self.top == self.end {
                let ok = yaml_stack_extend(
                    &mut self.start as *mut *mut T as *mut *mut c_void,
                    &mut self.top as *mut *mut T as *mut *mut c_void,
                    &mut self.end as *mut *mut T as *mut *mut c_void,
                );
                if ok == 0 {
                    return false;
                }
            }
            self.top.write(value);
            self.top = self.top.add(1);
        }
        true
    }

    /// `STACK_DEL`: frees the buffer and nulls the fields.
    pub(crate) unsafe fn delete(&mut self) {
        // SAFETY: start is NULL or from the allocator above.
        unsafe { yaml_free(self.start as *mut c_void) };
        self.start = ptr::null_mut();
        self.top = ptr::null_mut();
        self.end = ptr::null_mut();
    }
}
