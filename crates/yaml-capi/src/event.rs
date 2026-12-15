//! Events: the `yaml_*_event_initialize` constructors, `yaml_event_delete`, and the conversions between
//! `yaml_event_t` and `yaml::Event`. C: src/api.c.

use crate::memory::*;
use crate::structs::*;
use crate::util::*;
use libc::{c_int, c_void};
use std::ptr;

// ---- tag directive arrays (shared with documents) -------------------------------------------------------------

/// Copies `start..end` into a fresh exactly-sized array after the C validation (`yaml_check_utf8` on handle and
/// prefix; the handle must also be valid Rust UTF-8, see DEVIATION in `util::to_string`). Returns `None` when a
/// directive is invalid. An empty range gives a NULL/NULL pair.
pub(crate) unsafe fn copy_tag_directives(
    start: *const yaml_tag_directive_t,
    end: *const yaml_tag_directive_t,
) -> Option<Range2<yaml_tag_directive_t>> {
    // SAFETY: start..end is a valid range of directives by the C contract (both NULL, or one array).
    unsafe {
        if start == end || start.is_null() || end.is_null() {
            return Some(Range2 {
                start: ptr::null_mut(),
                end: ptr::null_mut(),
            });
        }
        let n = end.offset_from(start);
        if n <= 0 {
            return Some(Range2 {
                start: ptr::null_mut(),
                end: ptr::null_mut(),
            });
        }
        let n = n as usize;
        // Validate everything before allocating so a failure leaks nothing.
        for i in 0..n {
            let d = *start.add(i);
            if d.handle.is_null() || d.prefix.is_null() {
                return None;
            }
            let handle = cstr_bytes(d.handle);
            let prefix = cstr_bytes(d.prefix);
            if std::str::from_utf8(handle).is_err() || !check_utf8(prefix) {
                return None;
            }
        }
        let out = alloc_array::<yaml_tag_directive_t>(n);
        for i in 0..n {
            let d = *start.add(i);
            out.add(i).write(yaml_tag_directive_t {
                handle: yaml_strdup(d.handle),
                prefix: yaml_strdup(d.prefix),
            });
        }
        Some(Range2 {
            start: out,
            end: out.add(n),
        })
    }
}

/// Rust directives -> a malloc'd array (NULL/NULL when empty).
pub(crate) unsafe fn tag_directives_to_c(
    dirs: &[yaml::TagDirective],
) -> Range2<yaml_tag_directive_t> {
    if dirs.is_empty() {
        return Range2 {
            start: ptr::null_mut(),
            end: ptr::null_mut(),
        };
    }
    // SAFETY: `out` has room for `dirs.len()` elements.
    unsafe {
        let out = alloc_array::<yaml_tag_directive_t>(dirs.len());
        for (i, d) in dirs.iter().enumerate() {
            out.add(i).write(yaml_tag_directive_t {
                handle: dup_bytes(d.handle.as_bytes()),
                prefix: dup_bytes(&d.prefix),
            });
        }
        Range2 {
            start: out,
            end: out.add(dirs.len()),
        }
    }
}

/// C array -> Rust directives; `None` on a NULL string or a handle that is not valid UTF-8.
pub(crate) unsafe fn tag_directives_from_c(
    start: *const yaml_tag_directive_t,
    end: *const yaml_tag_directive_t,
) -> Option<Vec<yaml::TagDirective>> {
    let mut v = Vec::new();
    if start.is_null() || end.is_null() {
        return Some(v);
    }
    // SAFETY: start..end is a valid range by the C contract.
    unsafe {
        let mut p = start;
        while p < end {
            let d = *p;
            if d.handle.is_null() || d.prefix.is_null() {
                return None;
            }
            v.push(yaml::TagDirective {
                handle: to_string(cstr_bytes(d.handle))?,
                prefix: cstr_bytes(d.prefix).to_vec(),
            });
            p = p.add(1);
        }
    }
    Some(v)
}

/// Frees an array made by `copy_tag_directives` / `tag_directives_to_c` together with its strings.
pub(crate) unsafe fn free_tag_directives(
    start: *mut yaml_tag_directive_t,
    end: *mut yaml_tag_directive_t,
) {
    if start.is_null() {
        return;
    }
    // SAFETY: start..end are the live elements of one malloc'd array.
    unsafe {
        let mut p = start;
        while p < end {
            yaml_free((*p).handle as *mut c_void);
            yaml_free((*p).prefix as *mut c_void);
            p = p.add(1);
        }
        yaml_free(start as *mut c_void);
    }
}

pub(crate) unsafe fn copy_version_directive(
    v: *const yaml_version_directive_t,
) -> *mut yaml_version_directive_t {
    if v.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: `v` is a valid directive; the copy is a fresh allocation.
    unsafe {
        let out = alloc_array::<yaml_version_directive_t>(1);
        out.write(*v);
        out
    }
}

// ---- constructors ---------------------------------------------------------------------------------------------

fn zero_event() -> yaml_event_t {
    // SAFETY: an all-zero yaml_event_t is a valid (NO_EVENT) value: integers and NULL pointers only.
    unsafe { std::mem::zeroed() }
}

/// An optional C string argument: `Ok(None)` for NULL, `Ok(Some(copy))` when valid, `Err` when the check fails.
/// `strict` additionally requires valid Rust UTF-8 (anchors); tags only need the C check.
unsafe fn dup_checked(s: *const yaml_char_t, strict: bool) -> Result<*mut yaml_char_t, ()> {
    if s.is_null() {
        return Ok(ptr::null_mut());
    }
    // SAFETY: `s` is NUL-terminated by the caller's contract.
    unsafe {
        let b = cstr_bytes(s);
        let ok = if strict {
            std::str::from_utf8(b).is_ok()
        } else {
            check_utf8(b)
        };
        if ok {
            Ok(dup_bytes(b))
        } else {
            Err(())
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn yaml_stream_start_event_initialize(
    event: *mut yaml_event_t,
    encoding: c_int,
) -> c_int {
    guard(0, || {
        if event.is_null() {
            return 0;
        }
        let mut e = zero_event();
        e.r#type = YAML_STREAM_START_EVENT;
        e.data.stream_start = EventStreamStart { encoding };
        // SAFETY: `event` is a valid out-pointer.
        unsafe { event.write(e) };
        1
    })
}

#[no_mangle]
pub unsafe extern "C" fn yaml_stream_end_event_initialize(event: *mut yaml_event_t) -> c_int {
    simple_event(event, YAML_STREAM_END_EVENT)
}

#[no_mangle]
pub unsafe extern "C" fn yaml_sequence_end_event_initialize(event: *mut yaml_event_t) -> c_int {
    simple_event(event, YAML_SEQUENCE_END_EVENT)
}

#[no_mangle]
pub unsafe extern "C" fn yaml_mapping_end_event_initialize(event: *mut yaml_event_t) -> c_int {
    simple_event(event, YAML_MAPPING_END_EVENT)
}

fn simple_event(event: *mut yaml_event_t, kind: c_int) -> c_int {
    guard(0, || {
        if event.is_null() {
            return 0;
        }
        let mut e = zero_event();
        e.r#type = kind;
        // SAFETY: `event` is a valid out-pointer.
        unsafe { event.write(e) };
        1
    })
}

#[no_mangle]
pub unsafe extern "C" fn yaml_document_start_event_initialize(
    event: *mut yaml_event_t,
    version_directive: *mut yaml_version_directive_t,
    tag_directives_start: *mut yaml_tag_directive_t,
    tag_directives_end: *mut yaml_tag_directive_t,
    implicit: c_int,
) -> c_int {
    guard(0, || {
        if event.is_null() || (tag_directives_start.is_null() != tag_directives_end.is_null()) {
            return 0;
        }
        // SAFETY: the directive range is valid by the C contract; the copies are fresh allocations.
        unsafe {
            let Some(dirs) = copy_tag_directives(tag_directives_start, tag_directives_end) else {
                return 0;
            };
            let mut e = zero_event();
            e.r#type = YAML_DOCUMENT_START_EVENT;
            e.data.document_start = EventDocumentStart {
                version_directive: copy_version_directive(version_directive),
                tag_directives: dirs,
                implicit,
            };
            event.write(e);
        }
        1
    })
}

#[no_mangle]
pub unsafe extern "C" fn yaml_document_end_event_initialize(
    event: *mut yaml_event_t,
    implicit: c_int,
) -> c_int {
    guard(0, || {
        if event.is_null() {
            return 0;
        }
        let mut e = zero_event();
        e.r#type = YAML_DOCUMENT_END_EVENT;
        e.data.document_end = EventDocumentEnd { implicit };
        // SAFETY: `event` is a valid out-pointer.
        unsafe { event.write(e) };
        1
    })
}

#[no_mangle]
pub unsafe extern "C" fn yaml_alias_event_initialize(
    event: *mut yaml_event_t,
    anchor: *const yaml_char_t,
) -> c_int {
    guard(0, || {
        if event.is_null() || anchor.is_null() {
            return 0;
        }
        // SAFETY: `anchor` is NUL-terminated; `event` is a valid out-pointer.
        unsafe {
            let Ok(copy) = dup_checked(anchor, true) else {
                return 0;
            };
            let mut e = zero_event();
            e.r#type = YAML_ALIAS_EVENT;
            e.data.alias = EventAlias { anchor: copy };
            event.write(e);
        }
        1
    })
}

#[no_mangle]
pub unsafe extern "C" fn yaml_scalar_event_initialize(
    event: *mut yaml_event_t,
    anchor: *const yaml_char_t,
    tag: *const yaml_char_t,
    value: *const yaml_char_t,
    length: c_int,
    plain_implicit: c_int,
    quoted_implicit: c_int,
    style: c_int,
) -> c_int {
    guard(0, || {
        if event.is_null() || value.is_null() {
            return 0;
        }
        // SAFETY: strings are NUL-terminated (value: `length` bytes) by the C contract.
        unsafe {
            let Ok(anchor_copy) = dup_checked(anchor, true) else {
                return 0;
            };
            let Ok(tag_copy) =
                dup_checked(tag, false).inspect_err(|_| yaml_free(anchor_copy as *mut c_void))
            else {
                return 0;
            };
            let len = if length < 0 {
                libc::strlen(value as *const libc::c_char)
            } else {
                length as usize
            };
            let bytes = raw_bytes(value, len);
            if std::str::from_utf8(bytes).is_err() {
                yaml_free(anchor_copy as *mut c_void);
                yaml_free(tag_copy as *mut c_void);
                return 0;
            }
            let value_copy = dup_bytes(bytes);
            let mut e = zero_event();
            e.r#type = YAML_SCALAR_EVENT;
            e.data.scalar = EventScalar {
                anchor: anchor_copy,
                tag: tag_copy,
                value: value_copy,
                length: len,
                plain_implicit,
                quoted_implicit,
                style,
            };
            event.write(e);
        }
        1
    })
}

unsafe fn collection_start(
    event: *mut yaml_event_t,
    kind: c_int,
    anchor: *const yaml_char_t,
    tag: *const yaml_char_t,
    implicit: c_int,
    style: c_int,
) -> c_int {
    guard(0, || {
        if event.is_null() {
            return 0;
        }
        // SAFETY: strings are NUL-terminated by the C contract.
        unsafe {
            let Ok(anchor_copy) = dup_checked(anchor, true) else {
                return 0;
            };
            let Ok(tag_copy) =
                dup_checked(tag, false).inspect_err(|_| yaml_free(anchor_copy as *mut c_void))
            else {
                return 0;
            };
            let mut e = zero_event();
            e.r#type = kind;
            let data = EventCollectionStart {
                anchor: anchor_copy,
                tag: tag_copy,
                implicit,
                style,
            };
            if kind == YAML_SEQUENCE_START_EVENT {
                e.data.sequence_start = data;
            } else {
                e.data.mapping_start = data;
            }
            event.write(e);
        }
        1
    })
}

#[no_mangle]
pub unsafe extern "C" fn yaml_sequence_start_event_initialize(
    event: *mut yaml_event_t,
    anchor: *const yaml_char_t,
    tag: *const yaml_char_t,
    implicit: c_int,
    style: c_int,
) -> c_int {
    // SAFETY: forwards the caller's contract.
    unsafe {
        collection_start(
            event,
            YAML_SEQUENCE_START_EVENT,
            anchor,
            tag,
            implicit,
            style,
        )
    }
}

#[no_mangle]
pub unsafe extern "C" fn yaml_mapping_start_event_initialize(
    event: *mut yaml_event_t,
    anchor: *const yaml_char_t,
    tag: *const yaml_char_t,
    implicit: c_int,
    style: c_int,
) -> c_int {
    // SAFETY: forwards the caller's contract.
    unsafe {
        collection_start(
            event,
            YAML_MAPPING_START_EVENT,
            anchor,
            tag,
            implicit,
            style,
        )
    }
}

/// C: `yaml_event_delete`.
#[no_mangle]
pub unsafe extern "C" fn yaml_event_delete(event: *mut yaml_event_t) {
    guard((), || {
        if event.is_null() {
            return;
        }
        // SAFETY: `event` is a valid event whose pointers came from this library (or are NULL).
        unsafe {
            match (*event).r#type {
                YAML_DOCUMENT_START_EVENT => {
                    let d = (*event).data.document_start;
                    yaml_free(d.version_directive as *mut c_void);
                    free_tag_directives(d.tag_directives.start, d.tag_directives.end);
                }
                YAML_ALIAS_EVENT => yaml_free((*event).data.alias.anchor as *mut c_void),
                YAML_SCALAR_EVENT => {
                    let s = (*event).data.scalar;
                    yaml_free(s.anchor as *mut c_void);
                    yaml_free(s.tag as *mut c_void);
                    yaml_free(s.value as *mut c_void);
                }
                YAML_SEQUENCE_START_EVENT => {
                    let s = (*event).data.sequence_start;
                    yaml_free(s.anchor as *mut c_void);
                    yaml_free(s.tag as *mut c_void);
                }
                YAML_MAPPING_START_EVENT => {
                    let s = (*event).data.mapping_start;
                    yaml_free(s.anchor as *mut c_void);
                    yaml_free(s.tag as *mut c_void);
                }
                _ => {}
            }
            ptr::write_bytes(event, 0, 1);
        }
    })
}

// ---- conversions ----------------------------------------------------------------------------------------------

fn opt_string_to_c(s: &Option<String>) -> *mut yaml_char_t {
    match s {
        // SAFETY: fresh allocation.
        Some(s) => unsafe { dup_bytes(s.as_bytes()) },
        None => ptr::null_mut(),
    }
}

fn opt_bytes_to_c(s: &Option<Vec<u8>>) -> *mut yaml_char_t {
    match s {
        // SAFETY: fresh allocation.
        Some(s) => unsafe { dup_bytes(s) },
        None => ptr::null_mut(),
    }
}

/// Rust event -> C event (all strings malloc'd). `out` is overwritten (not freed first).
pub(crate) unsafe fn event_to_c(ev: &yaml::Event, out: *mut yaml_event_t) {
    use yaml::EventData as D;
    let mut e = zero_event();
    e.start_mark = mark_to_c(ev.start_mark);
    e.end_mark = mark_to_c(ev.end_mark);
    // SAFETY: only fresh allocations and plain stores into the local event.
    unsafe {
        match &ev.data {
            D::None => {}
            D::StreamStart { encoding } => {
                e.r#type = YAML_STREAM_START_EVENT;
                e.data.stream_start = EventStreamStart {
                    encoding: *encoding as c_int,
                };
            }
            D::StreamEnd => e.r#type = YAML_STREAM_END_EVENT,
            D::DocumentStart {
                version_directive,
                tag_directives,
                implicit,
            } => {
                e.r#type = YAML_DOCUMENT_START_EVENT;
                let vd = match version_directive {
                    Some(v) => {
                        let p = alloc_array::<yaml_version_directive_t>(1);
                        p.write(yaml_version_directive_t {
                            major: v.major,
                            minor: v.minor,
                        });
                        p
                    }
                    None => ptr::null_mut(),
                };
                e.data.document_start = EventDocumentStart {
                    version_directive: vd,
                    tag_directives: tag_directives_to_c(tag_directives),
                    implicit: *implicit as c_int,
                };
            }
            D::DocumentEnd { implicit } => {
                e.r#type = YAML_DOCUMENT_END_EVENT;
                e.data.document_end = EventDocumentEnd {
                    implicit: *implicit as c_int,
                };
            }
            D::Alias { anchor } => {
                e.r#type = YAML_ALIAS_EVENT;
                e.data.alias = EventAlias {
                    anchor: dup_bytes(anchor.as_bytes()),
                };
            }
            D::Scalar {
                anchor,
                tag,
                value,
                plain_implicit,
                quoted_implicit,
                style,
            } => {
                e.r#type = YAML_SCALAR_EVENT;
                e.data.scalar = EventScalar {
                    anchor: opt_string_to_c(anchor),
                    tag: opt_bytes_to_c(tag),
                    value: dup_bytes(value.as_bytes()),
                    length: value.len(),
                    plain_implicit: *plain_implicit as c_int,
                    quoted_implicit: *quoted_implicit as c_int,
                    style: *style as c_int,
                };
            }
            D::SequenceStart {
                anchor,
                tag,
                implicit,
                style,
            } => {
                e.r#type = YAML_SEQUENCE_START_EVENT;
                e.data.sequence_start = EventCollectionStart {
                    anchor: opt_string_to_c(anchor),
                    tag: opt_bytes_to_c(tag),
                    implicit: *implicit as c_int,
                    style: *style as c_int,
                };
            }
            D::SequenceEnd => e.r#type = YAML_SEQUENCE_END_EVENT,
            D::MappingStart {
                anchor,
                tag,
                implicit,
                style,
            } => {
                e.r#type = YAML_MAPPING_START_EVENT;
                e.data.mapping_start = EventCollectionStart {
                    anchor: opt_string_to_c(anchor),
                    tag: opt_bytes_to_c(tag),
                    implicit: *implicit as c_int,
                    style: *style as c_int,
                };
            }
            D::MappingEnd => e.r#type = YAML_MAPPING_END_EVENT,
        }
        out.write(e);
    }
}

unsafe fn opt_string_from_c(p: *const yaml_char_t) -> Option<Option<String>> {
    if p.is_null() {
        return Some(None);
    }
    // SAFETY: NUL-terminated by the C contract.
    unsafe { to_string(cstr_bytes(p)).map(Some) }
}

unsafe fn opt_bytes_from_c(p: *const yaml_char_t) -> Option<Vec<u8>> {
    if p.is_null() {
        None
    } else {
        // SAFETY: NUL-terminated by the C contract.
        Some(unsafe { cstr_bytes(p) }.to_vec())
    }
}

/// C event -> Rust event (strings are copied; the C event is left untouched). `None` when a string that the Rust
/// types hold as `String` is not valid UTF-8, or a required pointer is NULL.
pub(crate) unsafe fn event_from_c(e: *const yaml_event_t) -> Option<yaml::Event> {
    use yaml::EventData as D;
    // SAFETY: `e` is a valid event; the union member read matches `type`.
    unsafe {
        let ev = &*e;
        let data = match ev.r#type {
            YAML_STREAM_START_EVENT => D::StreamStart {
                encoding: encoding_from_c(ev.data.stream_start.encoding),
            },
            YAML_STREAM_END_EVENT => D::StreamEnd,
            YAML_DOCUMENT_START_EVENT => {
                let d = ev.data.document_start;
                let version_directive = if d.version_directive.is_null() {
                    None
                } else {
                    Some(yaml::VersionDirective {
                        major: (*d.version_directive).major,
                        minor: (*d.version_directive).minor,
                    })
                };
                D::DocumentStart {
                    version_directive,
                    tag_directives: tag_directives_from_c(
                        d.tag_directives.start,
                        d.tag_directives.end,
                    )?,
                    implicit: d.implicit != 0,
                }
            }
            YAML_DOCUMENT_END_EVENT => D::DocumentEnd {
                implicit: ev.data.document_end.implicit != 0,
            },
            YAML_ALIAS_EVENT => {
                let p = ev.data.alias.anchor;
                if p.is_null() {
                    return None;
                }
                D::Alias {
                    anchor: to_string(cstr_bytes(p))?,
                }
            }
            YAML_SCALAR_EVENT => {
                let s = ev.data.scalar;
                D::Scalar {
                    anchor: opt_string_from_c(s.anchor)?,
                    tag: opt_bytes_from_c(s.tag),
                    value: to_string(raw_bytes(s.value, s.length))?,
                    plain_implicit: s.plain_implicit != 0,
                    quoted_implicit: s.quoted_implicit != 0,
                    style: scalar_style_from_c(s.style),
                }
            }
            YAML_SEQUENCE_START_EVENT => {
                let s = ev.data.sequence_start;
                D::SequenceStart {
                    anchor: opt_string_from_c(s.anchor)?,
                    tag: opt_bytes_from_c(s.tag),
                    implicit: s.implicit != 0,
                    style: sequence_style_from_c(s.style),
                }
            }
            YAML_SEQUENCE_END_EVENT => D::SequenceEnd,
            YAML_MAPPING_START_EVENT => {
                let s = ev.data.mapping_start;
                D::MappingStart {
                    anchor: opt_string_from_c(s.anchor)?,
                    tag: opt_bytes_from_c(s.tag),
                    implicit: s.implicit != 0,
                    style: mapping_style_from_c(s.style),
                }
            }
            YAML_MAPPING_END_EVENT => D::MappingEnd,
            _ => D::None,
        };
        Some(yaml::Event {
            data,
            start_mark: mark_from_c(ev.start_mark),
            end_mark: mark_from_c(ev.end_mark),
        })
    }
}
