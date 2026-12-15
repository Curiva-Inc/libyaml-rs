//! Tokens: `yaml_token_delete` and the `yaml::Token` -> `yaml_token_t` conversion. C: src/api.c, src/scanner.c.

use crate::memory::*;
use crate::structs::*;
use crate::util::*;
use libc::c_void;
use std::ptr;

/// C: `yaml_token_delete`.
#[no_mangle]
pub unsafe extern "C" fn yaml_token_delete(token: *mut yaml_token_t) {
    guard((), || {
        if token.is_null() {
            return;
        }
        // SAFETY: `token` is a valid token whose pointers came from this library (or are NULL).
        unsafe {
            match (*token).r#type {
                YAML_TAG_DIRECTIVE_TOKEN => {
                    let d = (*token).data.tag_directive;
                    yaml_free(d.handle as *mut c_void);
                    yaml_free(d.prefix as *mut c_void);
                }
                YAML_ALIAS_TOKEN => yaml_free((*token).data.alias.value as *mut c_void),
                YAML_ANCHOR_TOKEN => yaml_free((*token).data.anchor.value as *mut c_void),
                YAML_TAG_TOKEN => {
                    let t = (*token).data.tag;
                    yaml_free(t.handle as *mut c_void);
                    yaml_free(t.suffix as *mut c_void);
                }
                YAML_SCALAR_TOKEN => yaml_free((*token).data.scalar.value as *mut c_void),
                _ => {}
            }
            ptr::write_bytes(token, 0, 1);
        }
    })
}

/// Rust token -> C token (strings malloc'd, NUL-terminated). `out` is overwritten.
pub(crate) unsafe fn token_to_c(tok: &yaml::Token, out: *mut yaml_token_t) {
    use yaml::TokenData as T;
    // SAFETY: an all-zero token is the valid NO_TOKEN value.
    let mut t: yaml_token_t = unsafe { std::mem::zeroed() };
    t.start_mark = mark_to_c(tok.start_mark);
    t.end_mark = mark_to_c(tok.end_mark);
    // SAFETY: fresh allocations and plain stores.
    unsafe {
        match &tok.data {
            T::None => {}
            T::StreamStart { encoding } => {
                t.r#type = YAML_STREAM_START_TOKEN;
                t.data.stream_start = TokenStreamStart {
                    encoding: *encoding as libc::c_int,
                };
            }
            T::StreamEnd => t.r#type = YAML_STREAM_END_TOKEN,
            T::VersionDirective { major, minor } => {
                t.r#type = YAML_VERSION_DIRECTIVE_TOKEN;
                t.data.version_directive = TokenVersionDirective {
                    major: *major,
                    minor: *minor,
                };
            }
            T::TagDirective { handle, prefix } => {
                t.r#type = YAML_TAG_DIRECTIVE_TOKEN;
                t.data.tag_directive = yaml_tag_directive_t {
                    handle: dup_bytes(handle.as_bytes()),
                    prefix: dup_bytes(prefix),
                };
            }
            T::DocumentStart => t.r#type = YAML_DOCUMENT_START_TOKEN,
            T::DocumentEnd => t.r#type = YAML_DOCUMENT_END_TOKEN,
            T::BlockSequenceStart => t.r#type = YAML_BLOCK_SEQUENCE_START_TOKEN,
            T::BlockMappingStart => t.r#type = YAML_BLOCK_MAPPING_START_TOKEN,
            T::BlockEnd => t.r#type = YAML_BLOCK_END_TOKEN,
            T::FlowSequenceStart => t.r#type = YAML_FLOW_SEQUENCE_START_TOKEN,
            T::FlowSequenceEnd => t.r#type = YAML_FLOW_SEQUENCE_END_TOKEN,
            T::FlowMappingStart => t.r#type = YAML_FLOW_MAPPING_START_TOKEN,
            T::FlowMappingEnd => t.r#type = YAML_FLOW_MAPPING_END_TOKEN,
            T::BlockEntry => t.r#type = YAML_BLOCK_ENTRY_TOKEN,
            T::FlowEntry => t.r#type = YAML_FLOW_ENTRY_TOKEN,
            T::Key => t.r#type = YAML_KEY_TOKEN,
            T::Value => t.r#type = YAML_VALUE_TOKEN,
            T::Alias { value } => {
                t.r#type = YAML_ALIAS_TOKEN;
                t.data.alias = TokenAlias {
                    value: dup_bytes(value.as_bytes()),
                };
            }
            T::Anchor { value } => {
                t.r#type = YAML_ANCHOR_TOKEN;
                t.data.anchor = TokenAnchor {
                    value: dup_bytes(value.as_bytes()),
                };
            }
            T::Tag { handle, suffix } => {
                t.r#type = YAML_TAG_TOKEN;
                t.data.tag = TokenTag {
                    handle: dup_bytes(handle.as_bytes()),
                    suffix: dup_bytes(suffix),
                };
            }
            T::Scalar { value, style } => {
                t.r#type = YAML_SCALAR_TOKEN;
                t.data.scalar = TokenScalar {
                    value: dup_bytes(value.as_bytes()),
                    length: value.len(),
                    style: *style as libc::c_int,
                };
            }
        }
        out.write(t);
    }
}
