//! Tokenizer. C: src/scanner.c.
//!
//! The C macros of `yaml_private.h` / `scanner.c` (CACHE, CHECK, IS_*, SKIP, READ, ...) are ported as small
//! `sc_*` helper methods (the prefix keeps them from clashing with helpers of the other modules, which are all
//! `impl Parser`). Reads go through [`Parser::sc_at`], which indexes the fixed input buffer exactly like the C
//! pointer arithmetic does, so the same look-ahead bytes (stale or zero) are seen.

use crate::api::Parser;
use crate::types::*;

/// Turns a byte string built by the scanner into a `String`. The reader only admits valid UTF-8 and escape code
/// points are range-checked, so this cannot fail for scalars, anchors, aliases and handles.
fn bytes_to_string(bytes: Vec<u8>) -> String {
    match String::from_utf8(bytes) {
        Ok(s) => s,
        Err(e) => {
            debug_assert!(false, "the scanner built invalid UTF-8");
            String::from_utf8_lossy(e.as_bytes()).into_owned()
        }
    }
}

/// Every C consumer treats tag suffixes and `%TAG` prefixes as NUL-terminated C strings.
fn cut_at_nul(mut bytes: Vec<u8>) -> Vec<u8> {
    if let Some(p) = bytes.iter().position(|&b| b == 0) {
        bytes.truncate(p);
    }
    bytes
}

/// C: `MAX_NUMBER_LENGTH`.
const MAX_NUMBER_LENGTH: usize = 9;

impl Parser {
    // ---------------------------------------------------------------------------------------------------------
    // Macros of yaml_private.h and scanner.c.
    // ---------------------------------------------------------------------------------------------------------

    /// C: `CACHE`. Ensure that the buffer contains at least `length` characters.
    #[inline]
    fn sc_cache(&mut self, length: usize) -> Result<(), Fail> {
        if self.unread >= length {
            Ok(())
        } else {
            self.update_buffer(length)
        }
    }

    /// The byte at `buffer.pointer[offset]`. The buffer is the full `INPUT_BUFFER_SIZE` block as in C; an index
    /// beyond it (a heap over-read in the C) reads as 0.
    #[inline]
    fn sc_at(&self, offset: usize) -> u8 {
        self.buffer
            .get(self.buf_ptr.wrapping_add(offset))
            .copied()
            .unwrap_or(0)
    }

    /// C: `CHECK_AT`.
    #[inline]
    fn sc_check_at(&self, octet: u8, offset: usize) -> bool {
        self.sc_at(offset) == octet
    }

    /// C: `CHECK`.
    #[inline]
    fn sc_check(&self, octet: u8) -> bool {
        self.sc_at(0) == octet
    }

    /// C: `IS_ALPHA`.
    #[inline]
    fn sc_is_alpha(&self) -> bool {
        let c = self.sc_at(0);
        c.is_ascii_alphanumeric() || c == b'_' || c == b'-'
    }

    /// C: `IS_DIGIT`.
    #[inline]
    fn sc_is_digit(&self) -> bool {
        self.sc_at(0).is_ascii_digit()
    }

    /// C: `AS_DIGIT`.
    #[inline]
    fn sc_as_digit(&self) -> i32 {
        i32::from(self.sc_at(0)) - i32::from(b'0')
    }

    /// C: `IS_HEX_AT`.
    #[inline]
    fn sc_is_hex_at(&self, offset: usize) -> bool {
        self.sc_at(offset).is_ascii_hexdigit()
    }

    /// C: `AS_HEX_AT`.
    #[inline]
    fn sc_as_hex_at(&self, offset: usize) -> u32 {
        let c = self.sc_at(offset);
        if c.is_ascii_uppercase() {
            u32::from(c) - u32::from(b'A') + 10
        } else if c.is_ascii_lowercase() {
            u32::from(c) - u32::from(b'a') + 10
        } else {
            u32::from(c).wrapping_sub(u32::from(b'0'))
        }
    }

    /// C: `IS_Z`.
    #[inline]
    fn sc_is_z(&self) -> bool {
        self.sc_at(0) == 0
    }

    /// C: `IS_BOM`.
    #[inline]
    fn sc_is_bom(&self) -> bool {
        self.sc_at(0) == 0xEF && self.sc_at(1) == 0xBB && self.sc_at(2) == 0xBF
    }

    /// C: `IS_SPACE`.
    #[inline]
    fn sc_is_space(&self) -> bool {
        self.sc_at(0) == b' '
    }

    /// C: `IS_TAB`.
    #[inline]
    fn sc_is_tab(&self) -> bool {
        self.sc_at(0) == b'\t'
    }

    /// C: `IS_BLANK_AT`.
    #[inline]
    fn sc_is_blank_at(&self, offset: usize) -> bool {
        let c = self.sc_at(offset);
        c == b' ' || c == b'\t'
    }

    /// C: `IS_BLANK`.
    #[inline]
    fn sc_is_blank(&self) -> bool {
        self.sc_is_blank_at(0)
    }

    /// C: `IS_BREAK_AT`.
    #[inline]
    fn sc_is_break_at(&self, offset: usize) -> bool {
        let c = self.sc_at(offset);
        c == b'\r'
            || c == b'\n'
            || (c == 0xC2 && self.sc_at(offset + 1) == 0x85)
            || (c == 0xE2
                && self.sc_at(offset + 1) == 0x80
                && (self.sc_at(offset + 2) == 0xA8 || self.sc_at(offset + 2) == 0xA9))
    }

    /// C: `IS_BREAK`.
    #[inline]
    fn sc_is_break(&self) -> bool {
        self.sc_is_break_at(0)
    }

    /// C: `IS_CRLF`.
    #[inline]
    fn sc_is_crlf(&self) -> bool {
        self.sc_at(0) == b'\r' && self.sc_at(1) == b'\n'
    }

    /// C: `IS_BREAKZ_AT`.
    #[inline]
    fn sc_is_breakz_at(&self, offset: usize) -> bool {
        self.sc_is_break_at(offset) || self.sc_at(offset) == 0
    }

    /// C: `IS_BREAKZ`.
    #[inline]
    fn sc_is_breakz(&self) -> bool {
        self.sc_is_breakz_at(0)
    }

    /// C: `IS_BLANKZ_AT`.
    #[inline]
    fn sc_is_blankz_at(&self, offset: usize) -> bool {
        self.sc_is_blank_at(offset) || self.sc_is_breakz_at(offset)
    }

    /// C: `IS_BLANKZ`.
    #[inline]
    fn sc_is_blankz(&self) -> bool {
        self.sc_is_blankz_at(0)
    }

    /// C: `WIDTH`.
    #[inline]
    fn sc_width(&self) -> usize {
        let c = self.sc_at(0);
        if c & 0x80 == 0x00 {
            1
        } else if c & 0xE0 == 0xC0 {
            2
        } else if c & 0xF0 == 0xE0 {
            3
        } else if c & 0xF8 == 0xF0 {
            4
        } else {
            0
        }
    }

    /// C: `SKIP`.
    #[inline]
    fn sc_skip(&mut self) {
        self.mark.index += 1;
        self.mark.column += 1;
        self.unread = self.unread.wrapping_sub(1);
        self.buf_ptr += self.sc_width();
    }

    /// C: `SKIP_LINE`.
    #[inline]
    fn sc_skip_line(&mut self) {
        if self.sc_is_crlf() {
            self.mark.index += 2;
            self.mark.column = 0;
            self.mark.line += 1;
            self.unread = self.unread.wrapping_sub(2);
            self.buf_ptr += 2;
        } else if self.sc_is_break() {
            self.mark.index += 1;
            self.mark.column = 0;
            self.mark.line += 1;
            self.unread = self.unread.wrapping_sub(1);
            self.buf_ptr += self.sc_width();
        }
    }

    /// C: `READ`. Copy one whole character to `string` and advance.
    #[inline]
    fn sc_read(&mut self, string: &mut Vec<u8>) {
        let width = self.sc_width();
        for i in 0..width {
            string.push(self.sc_at(i));
        }
        self.buf_ptr += width;
        self.mark.index += 1;
        self.mark.column += 1;
        self.unread = self.unread.wrapping_sub(1);
    }

    /// C: `READ_LINE`. Copy a line break to `string` (CR LF, CR, LF and NEL become LF; LS and PS are copied).
    #[inline]
    fn sc_read_line(&mut self, string: &mut Vec<u8>) {
        if self.sc_check_at(b'\r', 0) && self.sc_check_at(b'\n', 1) {
            string.push(b'\n');
            self.buf_ptr += 2;
            self.mark.index += 2;
            self.mark.column = 0;
            self.mark.line += 1;
            self.unread = self.unread.wrapping_sub(2);
        } else if self.sc_check_at(b'\r', 0) || self.sc_check_at(b'\n', 0) {
            string.push(b'\n');
            self.buf_ptr += 1;
            self.mark.index += 1;
            self.mark.column = 0;
            self.mark.line += 1;
            self.unread = self.unread.wrapping_sub(1);
        } else if self.sc_check_at(0xC2, 0) && self.sc_check_at(0x85, 1) {
            string.push(b'\n');
            self.buf_ptr += 2;
            self.mark.index += 1;
            self.mark.column = 0;
            self.mark.line += 1;
            self.unread = self.unread.wrapping_sub(1);
        } else if self.sc_check_at(0xE2, 0)
            && self.sc_check_at(0x80, 1)
            && (self.sc_check_at(0xA8, 2) || self.sc_check_at(0xA9, 2))
        {
            for i in 0..3 {
                string.push(self.sc_at(i));
            }
            self.buf_ptr += 3;
            self.mark.index += 1;
            self.mark.column = 0;
            self.mark.line += 1;
            self.unread = self.unread.wrapping_sub(1);
        }
    }

    /// C: `yaml_parser_set_scanner_error`. Sets the error state and returns the failure marker.
    // C: src/scanner.c:782
    fn set_scanner_error(
        &mut self,
        context: Option<&'static str>,
        context_mark: Mark,
        problem: &'static str,
    ) -> Fail {
        self.err.kind = ErrorType::Scanner;
        self.err.context = context;
        self.err.context_mark = context_mark;
        self.err.problem = Some(problem);
        self.err.problem_mark = self.mark;
        Fail
    }

    /// The C sets `parser->error = YAML_MEMORY_ERROR` (no problem string) on the INT_MAX overflow checks.
    fn set_memory_error(&mut self) -> Fail {
        self.err.kind = ErrorType::Memory;
        Fail
    }

    // ---------------------------------------------------------------------------------------------------------
    // Public API.
    // ---------------------------------------------------------------------------------------------------------

    /// Reads the next token: the lowest layer, useful for syntax highlighting and the like. Tags are not resolved
    /// and nothing is checked beyond the lexical rules.
    ///
    /// C: `yaml_parser_scan`. Returns a token whose data is `TokenData::None` once the stream has ended or after
    /// an error (as the C function returns 1 with `YAML_NO_TOKEN`). Do not mix with [`Parser::parse`] or
    /// [`Parser::load`] on the same parser.
    ///
    /// ```
    /// use yaml::{Parser, TokenData};
    ///
    /// let mut parser = Parser::new();
    /// parser.set_input_string(b"[a]");
    /// let mut count = 0;
    /// while parser.scan()?.data != TokenData::None {
    ///     count += 1;
    /// }
    /// assert_eq!(count, 5); // STREAM-START [ a ] STREAM-END
    /// # Ok::<(), yaml::Error>(())
    /// ```
    // C: src/scanner.c:742
    pub fn scan(&mut self) -> Result<Token, Error> {
        // No tokens after STREAM-END or error.
        if self.stream_end_produced || self.err.kind != ErrorType::NoError {
            return Ok(Token::default());
        }

        // Ensure that the tokens queue contains enough tokens.
        if !self.token_available && self.fetch_more_tokens().is_err() {
            return Err(self.fail_error());
        }

        // Fetch the next token from the queue.
        let token = match self.tokens.pop_front() {
            Some(token) => token,
            None => {
                debug_assert!(false, "fetch_more_tokens left the queue empty");
                Token::default()
            }
        };
        self.token_available = false;
        self.tokens_parsed += 1;

        if token.data == TokenData::StreamEnd {
            self.stream_end_produced = true;
        }

        Ok(token)
    }

    /// C: `yaml_parser_fetch_more_tokens`: ensure that the token queue holds at least one token ready.
    // C: src/scanner.c:800
    pub(crate) fn fetch_more_tokens(&mut self) -> Result<(), Fail> {
        // While we need more tokens to fetch, do it.
        loop {
            // Check if we really need to fetch more tokens.
            let mut need_more_tokens = false;

            if self.tokens.is_empty() {
                // Queue is empty.
                need_more_tokens = true;
            } else {
                // Check if any potential simple key may occupy the head position.
                self.stale_simple_keys()?;

                for simple_key in &self.simple_keys {
                    if simple_key.possible && simple_key.token_number == self.tokens_parsed {
                        need_more_tokens = true;
                        break;
                    }
                }
            }

            // We are finished.
            if !need_more_tokens {
                break;
            }

            // Fetch the next token.
            self.fetch_next_token()?;
        }

        self.token_available = true;

        Ok(())
    }

    // ---------------------------------------------------------------------------------------------------------
    // The dispatcher for token fetchers.
    // ---------------------------------------------------------------------------------------------------------

    /// C: `yaml_parser_fetch_next_token`.
    // C: src/scanner.c:860
    fn fetch_next_token(&mut self) -> Result<(), Fail> {
        // Ensure that the buffer is initialized.
        self.sc_cache(1)?;

        // Check if we just started scanning. Fetch STREAM-START then.
        if !self.stream_start_produced {
            return self.fetch_stream_start();
        }

        // Eat whitespaces and comments until we reach the next token.
        self.scan_to_next_token()?;

        // Remove obsolete potential simple keys.
        self.stale_simple_keys()?;

        // Check the indentation level against the current column.
        self.unroll_indent(self.mark.column as isize)?;

        // Ensure that the buffer contains at least 4 characters. 4 is the length of the longest indicators
        // ('--- ' and '... ').
        self.sc_cache(4)?;

        // Is it the end of the stream?
        if self.sc_is_z() {
            return self.fetch_stream_end();
        }

        // Is it a directive?
        if self.mark.column == 0 && self.sc_check(b'%') {
            return self.fetch_directive();
        }

        // Is it the document start indicator?
        if self.mark.column == 0
            && self.sc_check_at(b'-', 0)
            && self.sc_check_at(b'-', 1)
            && self.sc_check_at(b'-', 2)
            && self.sc_is_blankz_at(3)
        {
            return self.fetch_document_indicator(TokenData::DocumentStart);
        }

        // Is it the document end indicator?
        if self.mark.column == 0
            && self.sc_check_at(b'.', 0)
            && self.sc_check_at(b'.', 1)
            && self.sc_check_at(b'.', 2)
            && self.sc_is_blankz_at(3)
        {
            return self.fetch_document_indicator(TokenData::DocumentEnd);
        }

        // Is it the flow sequence start indicator?
        if self.sc_check(b'[') {
            return self.fetch_flow_collection_start(TokenData::FlowSequenceStart);
        }

        // Is it the flow mapping start indicator?
        if self.sc_check(b'{') {
            return self.fetch_flow_collection_start(TokenData::FlowMappingStart);
        }

        // Is it the flow sequence end indicator?
        if self.sc_check(b']') {
            return self.fetch_flow_collection_end(TokenData::FlowSequenceEnd);
        }

        // Is it the flow mapping end indicator?
        if self.sc_check(b'}') {
            return self.fetch_flow_collection_end(TokenData::FlowMappingEnd);
        }

        // Is it the flow entry indicator?
        if self.sc_check(b',') {
            return self.fetch_flow_entry();
        }

        // Is it the block entry indicator?
        if self.sc_check(b'-') && self.sc_is_blankz_at(1) {
            return self.fetch_block_entry();
        }

        // Is it the key indicator?
        if self.sc_check(b'?') && (self.flow_level != 0 || self.sc_is_blankz_at(1)) {
            return self.fetch_key();
        }

        // Is it the value indicator?
        if self.sc_check(b':') && (self.flow_level != 0 || self.sc_is_blankz_at(1)) {
            return self.fetch_value();
        }

        // Is it an alias?
        if self.sc_check(b'*') {
            return self.fetch_anchor(true);
        }

        // Is it an anchor?
        if self.sc_check(b'&') {
            return self.fetch_anchor(false);
        }

        // Is it a tag?
        if self.sc_check(b'!') {
            return self.fetch_tag();
        }

        // Is it a literal scalar?
        if self.sc_check(b'|') && self.flow_level == 0 {
            return self.fetch_block_scalar(true);
        }

        // Is it a folded scalar?
        if self.sc_check(b'>') && self.flow_level == 0 {
            return self.fetch_block_scalar(false);
        }

        // Is it a single-quoted scalar?
        if self.sc_check(b'\'') {
            return self.fetch_flow_scalar(true);
        }

        // Is it a double-quoted scalar?
        if self.sc_check(b'"') {
            return self.fetch_flow_scalar(false);
        }

        // Is it a plain scalar? A plain scalar may start with any non-blank characters except
        //   '-', '?', ':', ',', '[', ']', '{', '}', '#', '&', '*', '!', '|', '>', '\'', '\"', '%', '@', '`'.
        // In the block context (and, for the '-' indicator, in the flow context too), it may also start with
        // '-', '?', ':' if it is followed by a non-space character.
        let c = self.sc_at(0);
        let indicator = matches!(
            c,
            b'-' | b'?'
                | b':'
                | b','
                | b'['
                | b']'
                | b'{'
                | b'}'
                | b'#'
                | b'&'
                | b'*'
                | b'!'
                | b'|'
                | b'>'
                | b'\''
                | b'"'
                | b'%'
                | b'@'
                | b'`'
        );
        if !(self.sc_is_blankz() || indicator)
            || (c == b'-' && !self.sc_is_blank_at(1))
            || (self.flow_level == 0 && (c == b'?' || c == b':') && !self.sc_is_blankz_at(1))
        {
            return self.fetch_plain_scalar();
        }

        // If we don't determine the token type so far, it is an error.
        Err(self.set_scanner_error(
            Some("while scanning for the next token"),
            self.mark,
            "found character that cannot start any token",
        ))
    }

    // ---------------------------------------------------------------------------------------------------------
    // Simple keys and indentation.
    // ---------------------------------------------------------------------------------------------------------

    /// C: `yaml_parser_stale_simple_keys`. Remove the potential simple keys that cannot contain simple keys
    /// anymore.
    // C: src/scanner.c:1056
    fn stale_simple_keys(&mut self) -> Result<(), Fail> {
        // Check for a potential simple key for each flow level.
        for i in 0..self.simple_keys.len() {
            let simple_key = self.simple_keys[i];

            // The specification requires that a simple key is limited to a single line and is shorter than
            // 1024 characters.
            if simple_key.possible
                && (simple_key.mark.line < self.mark.line
                    || simple_key.mark.index.wrapping_add(1024) < self.mark.index)
            {
                // Check if the potential simple key to be removed is required.
                if simple_key.required {
                    return Err(self.set_scanner_error(
                        Some("while scanning a simple key"),
                        simple_key.mark,
                        "could not find expected ':'",
                    ));
                }

                self.simple_keys[i].possible = false;
            }
        }

        Ok(())
    }

    /// C: `yaml_parser_save_simple_key`. Check if a simple key may start at the current position and add it if
    /// needed.
    // C: src/scanner.c:1097
    fn save_simple_key(&mut self) -> Result<(), Fail> {
        // A simple key is required at the current position if the scanner is in the block context and the
        // current column coincides with the indentation level.
        let required = self.flow_level == 0 && self.indent as i64 == self.mark.column as i64;

        // If the current position may start a simple key, save it.
        if self.simple_key_allowed {
            let simple_key = SimpleKey {
                possible: true,
                required,
                token_number: self.tokens_parsed.wrapping_add(self.tokens.len()),
                mark: self.mark,
            };

            self.remove_simple_key()?;

            if let Some(top) = self.simple_keys.last_mut() {
                *top = simple_key;
            }
        }

        Ok(())
    }

    /// C: `yaml_parser_remove_simple_key`. Remove a potential simple key at the current flow level.
    // C: src/scanner.c:1134
    fn remove_simple_key(&mut self) -> Result<(), Fail> {
        let simple_key = match self.simple_keys.last().copied() {
            Some(simple_key) => simple_key,
            None => {
                debug_assert!(false, "simple key stack is empty");
                return Ok(());
            }
        };

        if simple_key.possible {
            // If the key is required, it is an error.
            if simple_key.required {
                return Err(self.set_scanner_error(
                    Some("while scanning a simple key"),
                    simple_key.mark,
                    "could not find expected ':'",
                ));
            }
        }

        // Remove the key from the stack.
        if let Some(top) = self.simple_keys.last_mut() {
            top.possible = false;
        }

        Ok(())
    }

    /// C: `yaml_parser_increase_flow_level`. Increase the flow level and resize the simple key list if needed.
    // C: src/scanner.c:1161
    fn increase_flow_level(&mut self) -> Result<(), Fail> {
        // Reset the simple key on the next level.
        self.simple_keys.push(SimpleKey::default());

        // Increase the flow level.
        if self.flow_level == i32::MAX {
            return Err(self.set_memory_error());
        }

        self.flow_level += 1;

        Ok(())
    }

    /// C: `yaml_parser_decrease_flow_level`.
    // C: src/scanner.c:1187
    fn decrease_flow_level(&mut self) -> Result<(), Fail> {
        if self.flow_level != 0 {
            self.flow_level -= 1;
            self.simple_keys.pop();
        }

        Ok(())
    }

    /// C: `yaml_parser_roll_indent`. Push the current indentation level to the stack and set the new level if
    /// the current column is greater than the indentation level. In this case, append or insert the specified
    /// token into the token queue (`number` is the token number to insert at; `None` appends).
    // C: src/scanner.c:1205
    fn roll_indent(
        &mut self,
        column: isize,
        number: Option<usize>,
        data: TokenData,
        mark: Mark,
    ) -> Result<(), Fail> {
        // In the flow context, do nothing.
        if self.flow_level != 0 {
            return Ok(());
        }

        if (self.indent as isize) < column {
            // Push the current indentation level to the stack and set the new indentation level.
            self.indents.push(self.indent);

            if column > i32::MAX as isize {
                return Err(self.set_memory_error());
            }

            self.indent = column as i32;

            // Create a token and insert it into the queue.
            let token = Token::new(data, mark, mark);

            match number {
                None => self.tokens.push_back(token),
                Some(number) => {
                    let index = number.wrapping_sub(self.tokens_parsed);
                    debug_assert!(index <= self.tokens.len());
                    let index = index.min(self.tokens.len());
                    self.tokens.insert(index, token);
                }
            }
        }

        Ok(())
    }

    /// C: `yaml_parser_unroll_indent`. Pop indentation levels from the indents stack until the current level
    /// becomes less or equal to the column. For each indentation level, append the BLOCK-END token.
    // C: src/scanner.c:1258
    fn unroll_indent(&mut self, column: isize) -> Result<(), Fail> {
        // In the flow context, do nothing.
        if self.flow_level != 0 {
            return Ok(());
        }

        // Loop through the indentation levels in the stack.
        while (self.indent as isize) > column {
            // Create a token and append it to the queue.
            self.tokens
                .push_back(Token::new(TokenData::BlockEnd, self.mark, self.mark));

            // Pop the indentation level.
            match self.indents.pop() {
                Some(indent) => self.indent = indent,
                None => {
                    debug_assert!(false, "indents stack is empty");
                    return Ok(());
                }
            }
        }

        Ok(())
    }

    // ---------------------------------------------------------------------------------------------------------
    // Token fetchers.
    // ---------------------------------------------------------------------------------------------------------

    /// C: `yaml_parser_fetch_stream_start`. Initialize the scanner and produce the STREAM-START token.
    // C: src/scanner.c:1291
    fn fetch_stream_start(&mut self) -> Result<(), Fail> {
        // Set the initial indentation.
        self.indent = -1;

        // Initialize the simple key stack.
        self.simple_keys.push(SimpleKey::default());

        // A simple key is allowed at the beginning of the stream.
        self.simple_key_allowed = true;

        // We have started.
        self.stream_start_produced = true;

        // Create the STREAM-START token and append it to the queue.
        let token = Token::new(
            TokenData::StreamStart {
                encoding: self.encoding,
            },
            self.mark,
            self.mark,
        );
        self.tokens.push_back(token);

        Ok(())
    }

    /// C: `yaml_parser_fetch_stream_end`. Produce the STREAM-END token and shut down the scanner.
    // C: src/scanner.c:1329
    fn fetch_stream_end(&mut self) -> Result<(), Fail> {
        // Force new line.
        if self.mark.column != 0 {
            self.mark.column = 0;
            self.mark.line += 1;
        }

        // Reset the indentation level.
        self.unroll_indent(-1)?;

        // Reset simple keys.
        self.remove_simple_key()?;

        self.simple_key_allowed = false;

        // Create the STREAM-END token and append it to the queue.
        self.tokens
            .push_back(Token::new(TokenData::StreamEnd, self.mark, self.mark));

        Ok(())
    }

    /// C: `yaml_parser_fetch_directive`. Produce a VERSION-DIRECTIVE or TAG-DIRECTIVE token.
    // C: src/scanner.c:1367
    fn fetch_directive(&mut self) -> Result<(), Fail> {
        // Reset the indentation level.
        self.unroll_indent(-1)?;

        // Reset simple keys.
        self.remove_simple_key()?;

        self.simple_key_allowed = false;

        // Create the YAML-DIRECTIVE or TAG-DIRECTIVE token.
        let token = self.scan_directive()?;

        // Append the token to the queue.
        self.tokens.push_back(token);

        Ok(())
    }

    /// C: `yaml_parser_fetch_document_indicator`. Produce the DOCUMENT-START or DOCUMENT-END token.
    // C: src/scanner.c:1403
    fn fetch_document_indicator(&mut self, data: TokenData) -> Result<(), Fail> {
        // Reset the indentation level.
        self.unroll_indent(-1)?;

        // Reset simple keys.
        self.remove_simple_key()?;

        self.simple_key_allowed = false;

        // Consume the token.
        let start_mark = self.mark;

        self.sc_skip();
        self.sc_skip();
        self.sc_skip();

        let end_mark = self.mark;

        // Create the DOCUMENT-START or DOCUMENT-END token and append it to the queue.
        self.tokens
            .push_back(Token::new(data, start_mark, end_mark));

        Ok(())
    }

    /// C: `yaml_parser_fetch_flow_collection_start`. Produce the FLOW-SEQUENCE-START or FLOW-MAPPING-START
    /// token.
    // C: src/scanner.c:1448
    fn fetch_flow_collection_start(&mut self, data: TokenData) -> Result<(), Fail> {
        // The indicators '[' and '{' may start a simple key.
        self.save_simple_key()?;

        // Increase the flow level.
        self.increase_flow_level()?;

        // A simple key may follow the indicators '[' and '{'.
        self.simple_key_allowed = true;

        // Consume the token.
        let start_mark = self.mark;
        self.sc_skip();
        let end_mark = self.mark;

        // Create the FLOW-SEQUENCE-START of FLOW-MAPPING-START token and append it to the queue.
        self.tokens
            .push_back(Token::new(data, start_mark, end_mark));

        Ok(())
    }

    /// C: `yaml_parser_fetch_flow_collection_end`. Produce the FLOW-SEQUENCE-END or FLOW-MAPPING-END token.
    // C: src/scanner.c:1491
    fn fetch_flow_collection_end(&mut self, data: TokenData) -> Result<(), Fail> {
        // Reset any potential simple key on the current flow level.
        self.remove_simple_key()?;

        // Decrease the flow level.
        self.decrease_flow_level()?;

        // No simple keys after the indicators ']' and '}'.
        self.simple_key_allowed = false;

        // Consume the token.
        let start_mark = self.mark;
        self.sc_skip();
        let end_mark = self.mark;

        // Create the FLOW-SEQUENCE-END of FLOW-MAPPING-END token and append it to the queue.
        self.tokens
            .push_back(Token::new(data, start_mark, end_mark));

        Ok(())
    }

    /// C: `yaml_parser_fetch_flow_entry`. Produce the FLOW-ENTRY token.
    // C: src/scanner.c:1534
    fn fetch_flow_entry(&mut self) -> Result<(), Fail> {
        // Reset any potential simple keys on the current flow level.
        self.remove_simple_key()?;

        // Simple keys are allowed after ','.
        self.simple_key_allowed = true;

        // Consume the token.
        let start_mark = self.mark;
        self.sc_skip();
        let end_mark = self.mark;

        // Create the FLOW-ENTRY token and append it to the queue.
        self.tokens
            .push_back(Token::new(TokenData::FlowEntry, start_mark, end_mark));

        Ok(())
    }

    /// C: `yaml_parser_fetch_block_entry`. Produce the BLOCK-ENTRY token.
    // C: src/scanner.c:1569
    fn fetch_block_entry(&mut self) -> Result<(), Fail> {
        // Check if the scanner is in the block context.
        if self.flow_level == 0 {
            // Check if we are allowed to start a new entry.
            if !self.simple_key_allowed {
                return Err(self.set_scanner_error(
                    None,
                    self.mark,
                    "block sequence entries are not allowed in this context",
                ));
            }

            // Add the BLOCK-SEQUENCE-START token if needed.
            self.roll_indent(
                self.mark.column as isize,
                None,
                TokenData::BlockSequenceStart,
                self.mark,
            )?;
        } else {
            // It is an error for the '-' indicator to occur in the flow context, but we let the Parser detect
            // and report about it because the Parser is able to point to the context.
        }

        // Reset any potential simple keys on the current flow level.
        self.remove_simple_key()?;

        // Simple keys are allowed after '-'.
        self.simple_key_allowed = true;

        // Consume the token.
        let start_mark = self.mark;
        self.sc_skip();
        let end_mark = self.mark;

        // Create the BLOCK-ENTRY token and append it to the queue.
        self.tokens
            .push_back(Token::new(TokenData::BlockEntry, start_mark, end_mark));

        Ok(())
    }

    /// C: `yaml_parser_fetch_key`. Produce the KEY token.
    // C: src/scanner.c:1630
    fn fetch_key(&mut self) -> Result<(), Fail> {
        // In the block context, additional checks are required.
        if self.flow_level == 0 {
            // Check if we are allowed to start a new key (not necessary simple).
            if !self.simple_key_allowed {
                return Err(self.set_scanner_error(
                    None,
                    self.mark,
                    "mapping keys are not allowed in this context",
                ));
            }

            // Add the BLOCK-MAPPING-START token if needed.
            self.roll_indent(
                self.mark.column as isize,
                None,
                TokenData::BlockMappingStart,
                self.mark,
            )?;
        }

        // Reset any potential simple keys on the current flow level.
        self.remove_simple_key()?;

        // Simple keys are allowed after '?' in the block context.
        self.simple_key_allowed = self.flow_level == 0;

        // Consume the token.
        let start_mark = self.mark;
        self.sc_skip();
        let end_mark = self.mark;

        // Create the KEY token and append it to the queue.
        self.tokens
            .push_back(Token::new(TokenData::Key, start_mark, end_mark));

        Ok(())
    }

    /// C: `yaml_parser_fetch_value`. Produce the VALUE token.
    // C: src/scanner.c:1683
    fn fetch_value(&mut self) -> Result<(), Fail> {
        let simple_key = match self.simple_keys.last().copied() {
            Some(simple_key) => simple_key,
            None => {
                debug_assert!(false, "simple key stack is empty");
                SimpleKey::default()
            }
        };

        // Have we found a simple key?
        if simple_key.possible {
            // Create the KEY token and insert it into the queue.
            let token = Token::new(TokenData::Key, simple_key.mark, simple_key.mark);

            let index = simple_key.token_number.wrapping_sub(self.tokens_parsed);
            debug_assert!(index <= self.tokens.len());
            let index = index.min(self.tokens.len());
            self.tokens.insert(index, token);

            // In the block context, we may need to add the BLOCK-MAPPING-START token.
            self.roll_indent(
                simple_key.mark.column as isize,
                Some(simple_key.token_number),
                TokenData::BlockMappingStart,
                simple_key.mark,
            )?;

            // Remove the simple key.
            if let Some(top) = self.simple_keys.last_mut() {
                top.possible = false;
            }

            // A simple key cannot follow another simple key.
            self.simple_key_allowed = false;
        } else {
            // The ':' indicator follows a complex key.

            // In the block context, extra checks are required.
            if self.flow_level == 0 {
                // Check if we are allowed to start a complex value.
                if !self.simple_key_allowed {
                    return Err(self.set_scanner_error(
                        None,
                        self.mark,
                        "mapping values are not allowed in this context",
                    ));
                }

                // Add the BLOCK-MAPPING-START token if needed.
                self.roll_indent(
                    self.mark.column as isize,
                    None,
                    TokenData::BlockMappingStart,
                    self.mark,
                )?;
            }

            // Simple keys after ':' are allowed in the block context.
            self.simple_key_allowed = self.flow_level == 0;
        }

        // Consume the token.
        let start_mark = self.mark;
        self.sc_skip();
        let end_mark = self.mark;

        // Create the VALUE token and append it to the queue.
        self.tokens
            .push_back(Token::new(TokenData::Value, start_mark, end_mark));

        Ok(())
    }

    /// C: `yaml_parser_fetch_anchor`. Produce the ALIAS or ANCHOR token.
    // C: src/scanner.c:1765
    fn fetch_anchor(&mut self, alias: bool) -> Result<(), Fail> {
        // An anchor or an alias could be a simple key.
        self.save_simple_key()?;

        // A simple key cannot follow an anchor or an alias.
        self.simple_key_allowed = false;

        // Create the ALIAS or ANCHOR token and append it to the queue.
        let token = self.scan_anchor(alias)?;
        self.tokens.push_back(token);

        Ok(())
    }

    /// C: `yaml_parser_fetch_tag`. Produce the TAG token.
    // C: src/scanner.c:1795
    fn fetch_tag(&mut self) -> Result<(), Fail> {
        // A tag could be a simple key.
        self.save_simple_key()?;

        // A simple key cannot follow a tag.
        self.simple_key_allowed = false;

        // Create the TAG token and append it to the queue.
        let token = self.scan_tag()?;
        self.tokens.push_back(token);

        Ok(())
    }

    /// C: `yaml_parser_fetch_block_scalar`. Produce the SCALAR(...,literal) or SCALAR(...,folded) tokens.
    // C: src/scanner.c:1826
    fn fetch_block_scalar(&mut self, literal: bool) -> Result<(), Fail> {
        // Remove any potential simple keys.
        self.remove_simple_key()?;

        // A simple key may follow a block scalar.
        self.simple_key_allowed = true;

        // Create the SCALAR token and append it to the queue.
        let token = self.scan_block_scalar(literal)?;
        self.tokens.push_back(token);

        Ok(())
    }

    /// C: `yaml_parser_fetch_flow_scalar`. Produce the SCALAR(...,single-quoted) or SCALAR(...,double-quoted)
    /// tokens.
    // C: src/scanner.c:1857
    fn fetch_flow_scalar(&mut self, single: bool) -> Result<(), Fail> {
        // A plain scalar could be a simple key.
        self.save_simple_key()?;

        // A simple key cannot follow a flow scalar.
        self.simple_key_allowed = false;

        // Create the SCALAR token and append it to the queue.
        let token = self.scan_flow_scalar(single)?;
        self.tokens.push_back(token);

        Ok(())
    }

    /// C: `yaml_parser_fetch_plain_scalar`. Produce the SCALAR(...,plain) token.
    // C: src/scanner.c:1888
    fn fetch_plain_scalar(&mut self) -> Result<(), Fail> {
        // A plain scalar could be a simple key.
        self.save_simple_key()?;

        // A simple key cannot follow a flow scalar.
        self.simple_key_allowed = false;

        // Create the SCALAR token and append it to the queue.
        let token = self.scan_plain_scalar()?;
        self.tokens.push_back(token);

        Ok(())
    }

    // ---------------------------------------------------------------------------------------------------------
    // Token scanners.
    // ---------------------------------------------------------------------------------------------------------

    /// C: `yaml_parser_scan_to_next_token`. Eat whitespaces and comments until the next token is found.
    // C: src/scanner.c:1919
    fn scan_to_next_token(&mut self) -> Result<(), Fail> {
        // Until the next token is not found.
        loop {
            // Allow the BOM mark to start a line.
            self.sc_cache(1)?;

            if self.mark.column == 0 && self.sc_is_bom() {
                self.sc_skip();
            }

            // Eat whitespaces. Tabs are allowed in the flow context, and in the block context, but not at the
            // beginning of the line or after '-', '?', or ':' (complex value).
            self.sc_cache(1)?;

            while self.sc_check(b' ')
                || ((self.flow_level != 0 || !self.simple_key_allowed) && self.sc_check(b'\t'))
            {
                self.sc_skip();
                self.sc_cache(1)?;
            }

            // Eat a comment until a line break.
            if self.sc_check(b'#') {
                while !self.sc_is_breakz() {
                    self.sc_skip();
                    self.sc_cache(1)?;
                }
            }

            // If it is a line break, eat it.
            if self.sc_is_break() {
                self.sc_cache(2)?;
                self.sc_skip_line();

                // In the block context, a new line may start a simple key.
                if self.flow_level == 0 {
                    self.simple_key_allowed = true;
                }
            } else {
                // We have found a token.
                break;
            }
        }

        Ok(())
    }

    /// C: `yaml_parser_scan_directive`. Scan a YAML-DIRECTIVE or TAG-DIRECTIVE token.
    // C: src/scanner.c:1995
    fn scan_directive(&mut self) -> Result<Token, Fail> {
        // Eat '%'.
        let start_mark = self.mark;

        self.sc_skip();

        // Scan the directive name.
        let name = self.scan_directive_name(start_mark)?;

        // Is it a YAML directive?
        let token = if name == b"YAML" {
            // Scan the VERSION directive value.
            let (major, minor) = self.scan_version_directive_value(start_mark)?;

            let end_mark = self.mark;

            // Create a VERSION-DIRECTIVE token.
            Token::new(
                TokenData::VersionDirective { major, minor },
                start_mark,
                end_mark,
            )
        }
        // Is it a TAG directive?
        else if name == b"TAG" {
            // Scan the TAG directive value.
            let (handle, prefix) = self.scan_tag_directive_value(start_mark)?;

            let end_mark = self.mark;

            // Create a TAG-DIRECTIVE token.
            Token::new(
                TokenData::TagDirective {
                    handle: bytes_to_string(handle),
                    prefix: cut_at_nul(prefix),
                },
                start_mark,
                end_mark,
            )
        }
        // Unknown directive.
        else {
            return Err(self.set_scanner_error(
                Some("while scanning a directive"),
                start_mark,
                "found unknown directive name",
            ));
        };

        // Eat the rest of the line including any comments.
        self.sc_cache(1)?;

        while self.sc_is_blank() {
            self.sc_skip();
            self.sc_cache(1)?;
        }

        if self.sc_check(b'#') {
            while !self.sc_is_breakz() {
                self.sc_skip();
                self.sc_cache(1)?;
            }
        }

        // Check if we are at the end of the line.
        if !self.sc_is_breakz() {
            return Err(self.set_scanner_error(
                Some("while scanning a directive"),
                start_mark,
                "did not find expected comment or line break",
            ));
        }

        // Eat a line break.
        if self.sc_is_break() {
            self.sc_cache(2)?;
            self.sc_skip_line();
        }

        Ok(token)
    }

    /// C: `yaml_parser_scan_directive_name`. Scan the directive name.
    // C: src/scanner.c:2111
    fn scan_directive_name(&mut self, start_mark: Mark) -> Result<Vec<u8>, Fail> {
        let mut string = Vec::new();

        // Consume the directive name.
        self.sc_cache(1)?;

        while self.sc_is_alpha() {
            self.sc_read(&mut string);
            self.sc_cache(1)?;
        }

        // Check if the name is empty.
        if string.is_empty() {
            return Err(self.set_scanner_error(
                Some("while scanning a directive"),
                start_mark,
                "could not find expected directive name",
            ));
        }

        // Check for an blank character after the name.
        if !self.sc_is_blankz() {
            return Err(self.set_scanner_error(
                Some("while scanning a directive"),
                start_mark,
                "found unexpected non-alphabetical character",
            ));
        }

        Ok(string)
    }

    /// C: `yaml_parser_scan_version_directive_value`. Scan the value of VERSION-DIRECTIVE.
    // C: src/scanner.c:2162
    fn scan_version_directive_value(&mut self, start_mark: Mark) -> Result<(i32, i32), Fail> {
        // Eat whitespaces.
        self.sc_cache(1)?;

        while self.sc_is_blank() {
            self.sc_skip();
            self.sc_cache(1)?;
        }

        // Consume the major version number.
        let major = self.scan_version_directive_number(start_mark)?;

        // Eat '.'.
        if !self.sc_check(b'.') {
            return Err(self.set_scanner_error(
                Some("while scanning a %YAML directive"),
                start_mark,
                "did not find expected digit or '.' character",
            ));
        }

        self.sc_skip();

        // Consume the minor version number.
        let minor = self.scan_version_directive_number(start_mark)?;

        Ok((major, minor))
    }

    /// C: `yaml_parser_scan_version_directive_number`. Scan the version number of VERSION-DIRECTIVE.
    // C: src/scanner.c:2209
    fn scan_version_directive_number(&mut self, start_mark: Mark) -> Result<i32, Fail> {
        let mut value: i32 = 0;
        let mut length: usize = 0;

        // Repeat while the next character is digit.
        self.sc_cache(1)?;

        while self.sc_is_digit() {
            // Check if the number is too long.
            length += 1;
            if length > MAX_NUMBER_LENGTH {
                return Err(self.set_scanner_error(
                    Some("while scanning a %YAML directive"),
                    start_mark,
                    "found extremely long version number",
                ));
            }

            value = value.wrapping_mul(10).wrapping_add(self.sc_as_digit());

            self.sc_skip();

            self.sc_cache(1)?;
        }

        // Check if the number was present.
        if length == 0 {
            return Err(self.set_scanner_error(
                Some("while scanning a %YAML directive"),
                start_mark,
                "did not find expected version number",
            ));
        }

        Ok(value)
    }

    /// C: `yaml_parser_scan_tag_directive_value`. Scan the value of a TAG-DIRECTIVE token.
    // C: src/scanner.c:2256
    fn scan_tag_directive_value(&mut self, start_mark: Mark) -> Result<(Vec<u8>, Vec<u8>), Fail> {
        // Eat whitespaces.
        self.sc_cache(1)?;

        while self.sc_is_blank() {
            self.sc_skip();
            self.sc_cache(1)?;
        }

        // Scan a handle.
        let handle_value = self.scan_tag_handle(true, start_mark)?;

        // Expect a whitespace.
        self.sc_cache(1)?;

        if !self.sc_is_blank() {
            return Err(self.set_scanner_error(
                Some("while scanning a %TAG directive"),
                start_mark,
                "did not find expected whitespace",
            ));
        }

        // Eat whitespaces.
        while self.sc_is_blank() {
            self.sc_skip();
            self.sc_cache(1)?;
        }

        // Scan a prefix.
        let prefix_value = self.scan_tag_uri(true, true, None, start_mark)?;

        // Expect a whitespace or line break.
        self.sc_cache(1)?;

        if !self.sc_is_blankz() {
            return Err(self.set_scanner_error(
                Some("while scanning a %TAG directive"),
                start_mark,
                "did not find expected whitespace or line break",
            ));
        }

        Ok((handle_value, prefix_value))
    }

    /// C: `yaml_parser_scan_anchor`. Scan an ALIAS or ANCHOR token.
    // C: src/scanner.c:2320
    fn scan_anchor(&mut self, alias: bool) -> Result<Token, Fail> {
        let mut length = 0;
        let mut string = Vec::new();

        // Eat the indicator character.
        let start_mark = self.mark;

        self.sc_skip();

        // Consume the value.
        self.sc_cache(1)?;

        while self.sc_is_alpha() {
            self.sc_read(&mut string);
            self.sc_cache(1)?;
            length += 1;
        }

        let end_mark = self.mark;

        // Check if length of the anchor is greater than 0 and it is followed by a whitespace character or one
        // of the indicators: '?', ':', ',', ']', '}', '%', '@', '`'.
        if length == 0
            || !(self.sc_is_blankz()
                || self.sc_check(b'?')
                || self.sc_check(b':')
                || self.sc_check(b',')
                || self.sc_check(b']')
                || self.sc_check(b'}')
                || self.sc_check(b'%')
                || self.sc_check(b'@')
                || self.sc_check(b'`'))
        {
            return Err(self.set_scanner_error(
                Some(if alias {
                    "while scanning an alias"
                } else {
                    "while scanning an anchor"
                }),
                start_mark,
                "did not find expected alphabetic or numeric character",
            ));
        }

        // Create a token.
        let value = bytes_to_string(string);
        let data = if alias {
            TokenData::Alias { value }
        } else {
            TokenData::Anchor { value }
        };

        Ok(Token::new(data, start_mark, end_mark))
    }

    /// C: `yaml_parser_scan_tag`. Scan a TAG token.
    // C: src/scanner.c:2386
    fn scan_tag(&mut self) -> Result<Token, Fail> {
        let handle: Vec<u8>;
        let suffix: Vec<u8>;

        let start_mark = self.mark;

        // Check if the tag is in the canonical form.
        self.sc_cache(2)?;

        if self.sc_check_at(b'<', 1) {
            // Set the handle to ''.
            handle = Vec::new();

            // Eat '!<'.
            self.sc_skip();
            self.sc_skip();

            // Consume the tag value.
            suffix = cut_at_nul(self.scan_tag_uri(true, false, None, start_mark)?);

            // Check for '>' and eat it.
            if !self.sc_check(b'>') {
                return Err(self.set_scanner_error(
                    Some("while scanning a tag"),
                    start_mark,
                    "did not find the expected '>'",
                ));
            }

            self.sc_skip();
        } else {
            // The tag has either the '!suffix' or the '!handle!suffix' form.

            // First, try to scan a handle.
            let scanned = self.scan_tag_handle(false, start_mark)?;

            // Check if it is, indeed, handle.
            if scanned[0] == b'!' && scanned.len() > 1 && scanned[scanned.len() - 1] == b'!' {
                // Scan the suffix now.
                suffix = cut_at_nul(self.scan_tag_uri(false, false, None, start_mark)?);
                handle = scanned;
            } else {
                // It wasn't a handle after all. Scan the rest of the tag.
                let rest =
                    cut_at_nul(self.scan_tag_uri(false, false, Some(&scanned), start_mark)?);

                // A special case: the '!' tag. Set the handle to '' and the suffix to '!'; otherwise the handle
                // is '!'.
                if rest.is_empty() {
                    handle = Vec::new();
                    suffix = b"!".to_vec();
                } else {
                    handle = b"!".to_vec();
                    suffix = rest;
                }
            }
        }

        // Check the character which ends the tag.
        self.sc_cache(1)?;

        if !self.sc_is_blankz() && (self.flow_level == 0 || !self.sc_check(b',')) {
            return Err(self.set_scanner_error(
                Some("while scanning a tag"),
                start_mark,
                "did not find expected whitespace or line break",
            ));
        }

        let end_mark = self.mark;

        // Create a token.
        Ok(Token::new(
            TokenData::Tag {
                handle: bytes_to_string(handle),
                suffix,
            },
            start_mark,
            end_mark,
        ))
    }

    /// C: `yaml_parser_scan_tag_handle`. Scan a tag handle.
    // C: src/scanner.c:2503
    fn scan_tag_handle(&mut self, directive: bool, start_mark: Mark) -> Result<Vec<u8>, Fail> {
        let mut string = Vec::new();

        // Check the initial '!' character.
        self.sc_cache(1)?;

        if !self.sc_check(b'!') {
            return Err(self.set_scanner_error(
                Some(if directive {
                    "while scanning a tag directive"
                } else {
                    "while scanning a tag"
                }),
                start_mark,
                "did not find expected '!'",
            ));
        }

        // Copy the '!' character.
        self.sc_read(&mut string);

        // Copy all subsequent alphabetical and numerical characters.
        self.sc_cache(1)?;

        while self.sc_is_alpha() {
            self.sc_read(&mut string);
            self.sc_cache(1)?;
        }

        // Check if the trailing character is '!' and copy it.
        if self.sc_check(b'!') {
            self.sc_read(&mut string);
        } else {
            // It's either the '!' tag or not really a tag handle. If it's a %TAG directive, it's an error. If
            // it's a tag token, it must be a part of URI.
            if directive && string != b"!" {
                return Err(self.set_scanner_error(
                    Some("while parsing a tag directive"),
                    start_mark,
                    "did not find expected '!'",
                ));
            }
        }

        Ok(string)
    }

    /// C: `yaml_parser_scan_tag_uri`. Scan a tag URI. `head` is the already scanned handle (its leading '!' is
    /// not copied). The result is a byte string that may contain NUL (from `%00`).
    // C: src/scanner.c:2570
    fn scan_tag_uri(
        &mut self,
        uri_char: bool,
        directive: bool,
        head: Option<&[u8]>,
        start_mark: Mark,
    ) -> Result<Vec<u8>, Fail> {
        let mut length = head.map_or(0, <[u8]>::len);
        let mut string = Vec::new();

        // Copy the head if needed. Note that we don't copy the leading '!' character.
        if let Some(head) = head {
            if length > 1 {
                string.extend_from_slice(&head[1..length]);
            }
        }

        // Scan the tag.
        self.sc_cache(1)?;

        // The set of characters that may appear in URI is as follows:
        //   '0'-'9', 'A'-'Z', 'a'-'z', '_', '-', ';', '/', '?', ':', '@', '&', '=', '+', '$', '.', '!', '~',
        //   '*', '\'', '(', ')', '%'.
        // If we are inside a verbatim tag <...> (parameter uri_char is true) then also the following flow
        // indicators are allowed: ',', '[', ']'.
        while self.sc_is_alpha()
            || self.sc_check(b';')
            || self.sc_check(b'/')
            || self.sc_check(b'?')
            || self.sc_check(b':')
            || self.sc_check(b'@')
            || self.sc_check(b'&')
            || self.sc_check(b'=')
            || self.sc_check(b'+')
            || self.sc_check(b'$')
            || self.sc_check(b'.')
            || self.sc_check(b'%')
            || self.sc_check(b'!')
            || self.sc_check(b'~')
            || self.sc_check(b'*')
            || self.sc_check(b'\'')
            || self.sc_check(b'(')
            || self.sc_check(b')')
            || (uri_char && (self.sc_check(b',') || self.sc_check(b'[') || self.sc_check(b']')))
        {
            // Check if it is a URI-escape sequence.
            if self.sc_check(b'%') {
                self.scan_uri_escapes(directive, start_mark, &mut string)?;
            } else {
                self.sc_read(&mut string);
            }

            length += 1;
            self.sc_cache(1)?;
        }

        // Check if the tag is non-empty.
        if length == 0 {
            return Err(self.set_scanner_error(
                Some(if directive {
                    "while parsing a %TAG directive"
                } else {
                    "while parsing a tag"
                }),
                start_mark,
                "did not find expected tag URI",
            ));
        }

        Ok(string)
    }

    /// C: `yaml_parser_scan_uri_escapes`. Decode a URI-escape sequence corresponding to a single UTF-8
    /// character.
    // C: src/scanner.c:2671
    fn scan_uri_escapes(
        &mut self,
        directive: bool,
        start_mark: Mark,
        string: &mut Vec<u8>,
    ) -> Result<(), Fail> {
        let context = if directive {
            "while parsing a %TAG directive"
        } else {
            "while parsing a tag"
        };
        let mut width: u32 = 0;

        // Decode the required number of characters.
        loop {
            // Check for a URI-escaped octet.
            self.sc_cache(3)?;

            if !(self.sc_check(b'%') && self.sc_is_hex_at(1) && self.sc_is_hex_at(2)) {
                return Err(self.set_scanner_error(
                    Some(context),
                    start_mark,
                    "did not find URI escaped octet",
                ));
            }

            // Get the octet.
            let octet = ((self.sc_as_hex_at(1) << 4) + self.sc_as_hex_at(2)) as u8;

            // If it is the leading octet, determine the length of the UTF-8 sequence.
            if width == 0 {
                width = if octet & 0x80 == 0x00 {
                    1
                } else if octet & 0xE0 == 0xC0 {
                    2
                } else if octet & 0xF0 == 0xE0 {
                    3
                } else if octet & 0xF8 == 0xF0 {
                    4
                } else {
                    0
                };
                if width == 0 {
                    return Err(self.set_scanner_error(
                        Some(context),
                        start_mark,
                        "found an incorrect leading UTF-8 octet",
                    ));
                }
            } else {
                // Check if the trailing octet is correct.
                if octet & 0xC0 != 0x80 {
                    return Err(self.set_scanner_error(
                        Some(context),
                        start_mark,
                        "found an incorrect trailing UTF-8 octet",
                    ));
                }
            }

            // Copy the octet and move the pointers.
            string.push(octet);
            self.sc_skip();
            self.sc_skip();
            self.sc_skip();

            width -= 1;
            if width == 0 {
                break;
            }
        }

        Ok(())
    }

    /// C: `yaml_parser_scan_block_scalar`. Scan a block scalar.
    // C: src/scanner.c:2740
    fn scan_block_scalar(&mut self, literal: bool) -> Result<Token, Fail> {
        let mut string: Vec<u8> = Vec::new();
        let mut leading_break: Vec<u8> = Vec::new();
        let mut trailing_breaks: Vec<u8> = Vec::new();
        let mut chomping: i32 = 0;
        let mut increment: i32 = 0;
        let mut indent: i32 = 0;
        let mut leading_blank;
        let mut trailing_blank;

        // Eat the indicator '|' or '>'.
        let start_mark = self.mark;

        self.sc_skip();

        // Scan the additional block scalar indicators.
        self.sc_cache(1)?;

        // Check for a chomping indicator.
        if self.sc_check(b'+') || self.sc_check(b'-') {
            // Set the chomping method and eat the indicator.
            chomping = if self.sc_check(b'+') { 1 } else { -1 };

            self.sc_skip();

            // Check for an indentation indicator.
            self.sc_cache(1)?;

            if self.sc_is_digit() {
                // Check that the indentation is greater than 0.
                if self.sc_check(b'0') {
                    return Err(self.set_scanner_error(
                        Some("while scanning a block scalar"),
                        start_mark,
                        "found an indentation indicator equal to 0",
                    ));
                }

                // Get the indentation level and eat the indicator.
                increment = self.sc_as_digit();

                self.sc_skip();
            }
        }
        // Do the same as above, but in the opposite order.
        else if self.sc_is_digit() {
            if self.sc_check(b'0') {
                return Err(self.set_scanner_error(
                    Some("while scanning a block scalar"),
                    start_mark,
                    "found an indentation indicator equal to 0",
                ));
            }

            increment = self.sc_as_digit();

            self.sc_skip();

            self.sc_cache(1)?;

            if self.sc_check(b'+') || self.sc_check(b'-') {
                chomping = if self.sc_check(b'+') { 1 } else { -1 };

                self.sc_skip();
            }
        }

        // Eat whitespaces and comments to the end of the line.
        self.sc_cache(1)?;

        while self.sc_is_blank() {
            self.sc_skip();
            self.sc_cache(1)?;
        }

        if self.sc_check(b'#') {
            while !self.sc_is_breakz() {
                self.sc_skip();
                self.sc_cache(1)?;
            }
        }

        // Check if we are at the end of the line.
        if !self.sc_is_breakz() {
            return Err(self.set_scanner_error(
                Some("while scanning a block scalar"),
                start_mark,
                "did not find expected comment or line break",
            ));
        }

        // Eat a line break.
        if self.sc_is_break() {
            self.sc_cache(2)?;
            self.sc_skip_line();
        }

        let mut end_mark = self.mark;

        // Set the indentation level if it was specified.
        if increment != 0 {
            indent = if self.indent >= 0 {
                (i64::from(self.indent) + i64::from(increment)) as i32
            } else {
                increment
            };
        }

        // Scan the leading line breaks and determine the indentation level if needed.
        self.scan_block_scalar_breaks(
            &mut indent,
            &mut trailing_breaks,
            start_mark,
            &mut end_mark,
        )?;

        // Scan the block scalar content.
        self.sc_cache(1)?;

        leading_blank = false;

        while self.mark.column as i32 == indent && !self.sc_is_z() {
            // We are at the beginning of a non-empty line.

            // Is it a trailing whitespace?
            trailing_blank = self.sc_is_blank();

            // Check if we need to fold the leading line break.
            if !literal
                && leading_break.first() == Some(&b'\n')
                && !leading_blank
                && !trailing_blank
            {
                // Do we need to join the lines by space?
                if trailing_breaks.is_empty() {
                    string.push(b' ');
                }

                leading_break.clear();
            } else {
                string.append(&mut leading_break);
            }

            // Append the remaining line breaks.
            string.append(&mut trailing_breaks);

            // Is it a leading whitespace?
            leading_blank = self.sc_is_blank();

            // Consume the current line.
            while !self.sc_is_breakz() {
                self.sc_read(&mut string);
                self.sc_cache(1)?;
            }

            // Consume the line break.
            self.sc_cache(2)?;

            self.sc_read_line(&mut leading_break);

            // Eat the following indentation spaces and line breaks.
            self.scan_block_scalar_breaks(
                &mut indent,
                &mut trailing_breaks,
                start_mark,
                &mut end_mark,
            )?;
        }

        // Chomp the tail.
        if chomping != -1 {
            string.append(&mut leading_break);
        }
        if chomping == 1 {
            string.append(&mut trailing_breaks);
        }

        // Create a token.
        Ok(Token::new(
            TokenData::Scalar {
                value: bytes_to_string(string),
                style: if literal {
                    ScalarStyle::Literal
                } else {
                    ScalarStyle::Folded
                },
            },
            start_mark,
            end_mark,
        ))
    }

    /// C: `yaml_parser_scan_block_scalar_breaks`. Scan indentation spaces and line breaks for a block scalar.
    /// Determine the indentation level if needed.
    // C: src/scanner.c:2962
    fn scan_block_scalar_breaks(
        &mut self,
        indent: &mut i32,
        breaks: &mut Vec<u8>,
        start_mark: Mark,
        end_mark: &mut Mark,
    ) -> Result<(), Fail> {
        let mut max_indent: i32 = 0;

        *end_mark = self.mark;

        // Eat the indentation spaces and line breaks.
        loop {
            // Eat the indentation spaces.
            self.sc_cache(1)?;

            while (*indent == 0 || (self.mark.column as i32) < *indent) && self.sc_is_space() {
                self.sc_skip();
                self.sc_cache(1)?;
            }

            if self.mark.column as i32 > max_indent {
                max_indent = self.mark.column as i32;
            }

            // Check for a tab character messing the indentation.
            if (*indent == 0 || (self.mark.column as i32) < *indent) && self.sc_is_tab() {
                return Err(self.set_scanner_error(
                    Some("while scanning a block scalar"),
                    start_mark,
                    "found a tab character where an indentation space is expected",
                ));
            }

            // Have we found a non-empty line?
            if !self.sc_is_break() {
                break;
            }

            // Consume the line break.
            self.sc_cache(2)?;
            self.sc_read_line(breaks);
            *end_mark = self.mark;
        }

        // Determine the indentation level if needed.
        if *indent == 0 {
            *indent = max_indent;
            if i64::from(*indent) < i64::from(self.indent) + 1 {
                *indent = (i64::from(self.indent) + 1) as i32;
            }
            if *indent < 1 {
                *indent = 1;
            }
        }

        Ok(())
    }

    /// C: `yaml_parser_scan_flow_scalar`. Scan a quoted scalar.
    // C: src/scanner.c:3024
    fn scan_flow_scalar(&mut self, single: bool) -> Result<Token, Fail> {
        let mut string: Vec<u8> = Vec::new();
        let mut leading_break: Vec<u8> = Vec::new();
        let mut trailing_breaks: Vec<u8> = Vec::new();
        let mut whitespaces: Vec<u8> = Vec::new();
        let mut leading_blanks;

        // Eat the left quote.
        let start_mark = self.mark;

        self.sc_skip();

        // Consume the content of the quoted scalar.
        loop {
            // Check that there are no document indicators at the beginning of the line.
            self.sc_cache(4)?;

            if self.mark.column == 0
                && ((self.sc_check_at(b'-', 0)
                    && self.sc_check_at(b'-', 1)
                    && self.sc_check_at(b'-', 2))
                    || (self.sc_check_at(b'.', 0)
                        && self.sc_check_at(b'.', 1)
                        && self.sc_check_at(b'.', 2)))
                && self.sc_is_blankz_at(3)
            {
                return Err(self.set_scanner_error(
                    Some("while scanning a quoted scalar"),
                    start_mark,
                    "found unexpected document indicator",
                ));
            }

            // Check for EOF.
            if self.sc_is_z() {
                return Err(self.set_scanner_error(
                    Some("while scanning a quoted scalar"),
                    start_mark,
                    "found unexpected end of stream",
                ));
            }

            // Consume non-blank characters.
            self.sc_cache(2)?;

            leading_blanks = false;

            while !self.sc_is_blankz() {
                // Check for an escaped single quote.
                if single && self.sc_check_at(b'\'', 0) && self.sc_check_at(b'\'', 1) {
                    string.push(b'\'');
                    self.sc_skip();
                    self.sc_skip();
                }
                // Check for the right quote.
                else if self.sc_check(if single { b'\'' } else { b'"' }) {
                    break;
                }
                // Check for an escaped line break.
                else if !single && self.sc_check(b'\\') && self.sc_is_break_at(1) {
                    self.sc_cache(3)?;
                    self.sc_skip();
                    self.sc_skip_line();
                    leading_blanks = true;
                    break;
                }
                // Check for an escape sequence.
                else if !single && self.sc_check(b'\\') {
                    let mut code_length: usize = 0;

                    // Check the escape character.
                    match self.sc_at(1) {
                        b'0' => string.push(0x00),
                        b'a' => string.push(0x07),
                        b'b' => string.push(0x08),
                        b't' | b'\t' => string.push(0x09),
                        b'n' => string.push(0x0A),
                        b'v' => string.push(0x0B),
                        b'f' => string.push(0x0C),
                        b'r' => string.push(0x0D),
                        b'e' => string.push(0x1B),
                        b' ' => string.push(0x20),
                        b'"' => string.push(b'"'),
                        b'/' => string.push(b'/'),
                        b'\\' => string.push(b'\\'),
                        // NEL (#x85)
                        b'N' => string.extend_from_slice(&[0xC2, 0x85]),
                        // #xA0
                        b'_' => string.extend_from_slice(&[0xC2, 0xA0]),
                        // LS (#x2028)
                        b'L' => string.extend_from_slice(&[0xE2, 0x80, 0xA8]),
                        // PS (#x2029)
                        b'P' => string.extend_from_slice(&[0xE2, 0x80, 0xA9]),
                        b'x' => code_length = 2,
                        b'u' => code_length = 4,
                        b'U' => code_length = 8,
                        _ => {
                            return Err(self.set_scanner_error(
                                Some("while parsing a quoted scalar"),
                                start_mark,
                                "found unknown escape character",
                            ));
                        }
                    }

                    self.sc_skip();
                    self.sc_skip();

                    // Consume an arbitrary escape code.
                    if code_length != 0 {
                        let mut value: u32 = 0;

                        // Scan the character value.
                        self.sc_cache(code_length)?;

                        for k in 0..code_length {
                            if !self.sc_is_hex_at(k) {
                                return Err(self.set_scanner_error(
                                    Some("while parsing a quoted scalar"),
                                    start_mark,
                                    "did not find expected hexdecimal number",
                                ));
                            }
                            value = (value << 4).wrapping_add(self.sc_as_hex_at(k));
                        }

                        // Check the value and write the character.
                        if (0xD800..=0xDFFF).contains(&value) || value > 0x10FFFF {
                            return Err(self.set_scanner_error(
                                Some("while parsing a quoted scalar"),
                                start_mark,
                                "found invalid Unicode character escape code",
                            ));
                        }

                        if value <= 0x7F {
                            string.push(value as u8);
                        } else if value <= 0x7FF {
                            string.push((0xC0 + (value >> 6)) as u8);
                            string.push((0x80 + (value & 0x3F)) as u8);
                        } else if value <= 0xFFFF {
                            string.push((0xE0 + (value >> 12)) as u8);
                            string.push((0x80 + ((value >> 6) & 0x3F)) as u8);
                            string.push((0x80 + (value & 0x3F)) as u8);
                        } else {
                            string.push((0xF0 + (value >> 18)) as u8);
                            string.push((0x80 + ((value >> 12) & 0x3F)) as u8);
                            string.push((0x80 + ((value >> 6) & 0x3F)) as u8);
                            string.push((0x80 + (value & 0x3F)) as u8);
                        }

                        // Advance the pointer.
                        for _ in 0..code_length {
                            self.sc_skip();
                        }
                    }
                } else {
                    // It is a non-escaped non-blank character.
                    self.sc_read(&mut string);
                }

                self.sc_cache(2)?;
            }

            // Check if we are at the end of the scalar.
            self.sc_cache(1)?;
            if self.sc_check(if single { b'\'' } else { b'"' }) {
                break;
            }

            // Consume blank characters.
            self.sc_cache(1)?;

            while self.sc_is_blank() || self.sc_is_break() {
                if self.sc_is_blank() {
                    // Consume a space or a tab character.
                    if !leading_blanks {
                        self.sc_read(&mut whitespaces);
                    } else {
                        self.sc_skip();
                    }
                } else {
                    self.sc_cache(2)?;

                    // Check if it is a first line break.
                    if !leading_blanks {
                        whitespaces.clear();
                        self.sc_read_line(&mut leading_break);
                        leading_blanks = true;
                    } else {
                        self.sc_read_line(&mut trailing_breaks);
                    }
                }
                self.sc_cache(1)?;
            }

            // Join the whitespaces or fold line breaks.
            if leading_blanks {
                // Do we need to fold line breaks?
                if leading_break.first() == Some(&b'\n') {
                    if trailing_breaks.is_empty() {
                        string.push(b' ');
                    } else {
                        string.append(&mut trailing_breaks);
                    }
                    leading_break.clear();
                } else {
                    string.append(&mut leading_break);
                    string.append(&mut trailing_breaks);
                }
            } else {
                string.append(&mut whitespaces);
            }
        }

        // Eat the right quote.
        self.sc_skip();

        let end_mark = self.mark;

        // Create a token.
        Ok(Token::new(
            TokenData::Scalar {
                value: bytes_to_string(string),
                style: if single {
                    ScalarStyle::SingleQuoted
                } else {
                    ScalarStyle::DoubleQuoted
                },
            },
            start_mark,
            end_mark,
        ))
    }

    /// C: `yaml_parser_scan_plain_scalar`. Scan a plain scalar.
    // C: src/scanner.c:3397
    fn scan_plain_scalar(&mut self) -> Result<Token, Fail> {
        let mut string: Vec<u8> = Vec::new();
        let mut leading_break: Vec<u8> = Vec::new();
        let mut trailing_breaks: Vec<u8> = Vec::new();
        let mut whitespaces: Vec<u8> = Vec::new();
        let mut leading_blanks = false;
        let indent = (i64::from(self.indent) + 1) as i32;

        let start_mark = self.mark;
        let mut end_mark = self.mark;

        // Consume the content of the plain scalar.
        loop {
            // Check for a document indicator.
            self.sc_cache(4)?;

            if self.mark.column == 0
                && ((self.sc_check_at(b'-', 0)
                    && self.sc_check_at(b'-', 1)
                    && self.sc_check_at(b'-', 2))
                    || (self.sc_check_at(b'.', 0)
                        && self.sc_check_at(b'.', 1)
                        && self.sc_check_at(b'.', 2)))
                && self.sc_is_blankz_at(3)
            {
                break;
            }

            // Check for a comment.
            if self.sc_check(b'#') {
                break;
            }

            // Consume non-blank characters.
            while !self.sc_is_blankz() {
                // Check for "x:" + one of ',?[]{}' in the flow context.
                if self.flow_level != 0
                    && self.sc_check(b':')
                    && (self.sc_check_at(b',', 1)
                        || self.sc_check_at(b'?', 1)
                        || self.sc_check_at(b'[', 1)
                        || self.sc_check_at(b']', 1)
                        || self.sc_check_at(b'{', 1)
                        || self.sc_check_at(b'}', 1))
                {
                    return Err(self.set_scanner_error(
                        Some("while scanning a plain scalar"),
                        start_mark,
                        "found unexpected ':'",
                    ));
                }

                // Check for indicators that may end a plain scalar.
                if (self.sc_check(b':') && self.sc_is_blankz_at(1))
                    || (self.flow_level != 0
                        && (self.sc_check(b',')
                            || self.sc_check(b'[')
                            || self.sc_check(b']')
                            || self.sc_check(b'{')
                            || self.sc_check(b'}')))
                {
                    break;
                }

                // Check if we need to join whitespaces and breaks.
                if leading_blanks || !whitespaces.is_empty() {
                    if leading_blanks {
                        // Do we need to fold line breaks?
                        if leading_break.first() == Some(&b'\n') {
                            if trailing_breaks.is_empty() {
                                string.push(b' ');
                            } else {
                                string.append(&mut trailing_breaks);
                            }
                            leading_break.clear();
                        } else {
                            string.append(&mut leading_break);
                            string.append(&mut trailing_breaks);
                        }

                        leading_blanks = false;
                    } else {
                        string.append(&mut whitespaces);
                    }
                }

                // Copy the character.
                self.sc_read(&mut string);

                end_mark = self.mark;

                self.sc_cache(2)?;
            }

            // Is it the end?
            if !(self.sc_is_blank() || self.sc_is_break()) {
                break;
            }

            // Consume blank characters.
            self.sc_cache(1)?;

            while self.sc_is_blank() || self.sc_is_break() {
                if self.sc_is_blank() {
                    // Check for tab characters that abuse indentation.
                    if leading_blanks && (self.mark.column as i32) < indent && self.sc_is_tab() {
                        return Err(self.set_scanner_error(
                            Some("while scanning a plain scalar"),
                            start_mark,
                            "found a tab character that violates indentation",
                        ));
                    }

                    // Consume a space or a tab character.
                    if !leading_blanks {
                        self.sc_read(&mut whitespaces);
                    } else {
                        self.sc_skip();
                    }
                } else {
                    self.sc_cache(2)?;

                    // Check if it is a first line break.
                    if !leading_blanks {
                        whitespaces.clear();
                        self.sc_read_line(&mut leading_break);
                        leading_blanks = true;
                    } else {
                        self.sc_read_line(&mut trailing_breaks);
                    }
                }
                self.sc_cache(1)?;
            }

            // Check indentation level.
            if self.flow_level == 0 && (self.mark.column as i32) < indent {
                break;
            }
        }

        // Create a token.
        let token = Token::new(
            TokenData::Scalar {
                value: bytes_to_string(string),
                style: ScalarStyle::Plain,
            },
            start_mark,
            end_mark,
        );

        // Note that we change the 'simple_key_allowed' flag.
        if leading_blanks {
            self.simple_key_allowed = true;
        }

        Ok(token)
    }
}

impl Parser {
    /// The public face of `yaml_parser_fetch_more_tokens`, for the C ABI crate.
    #[doc(hidden)]
    pub fn scanner_fetch_more_tokens(&mut self) -> Result<(), Error> {
        self.fetch_more_tokens().map_err(|_| self.fail_error())
    }
}
