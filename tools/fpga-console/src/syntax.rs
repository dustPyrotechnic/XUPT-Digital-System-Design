use egui::Color32;

use crate::models::SourceLanguage;

/// Semantic token category for syntax highlighting across HDL and companion files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Plain,
    Keyword,
    Type,
    Directive,
    SystemTask,
    Number,
    String,
    Comment,
    Attribute,
    PortName,
    Operator,
    Variable,
}

/// Half-open UTF-8 byte range `[start, end)` within a single [`HighlightedLine::text`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HighlightSpan {
    pub start: usize,
    pub end: usize,
    pub kind: TokenKind,
}

/// One pre-expanded line of source text together with its continuous, non-overlapping spans.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightedLine {
    pub text: String,
    pub spans: Vec<HighlightSpan>,
}

/// Maps a [`TokenKind`] to its calibrated dark-obsidian foreground color.
pub fn token_color(kind: TokenKind) -> Color32 {
    match kind {
        TokenKind::Plain => Color32::from_rgb(0xDC, 0xE4, 0xEE),
        TokenKind::Keyword => Color32::from_rgb(0xC0, 0x84, 0xFC),
        TokenKind::Type => Color32::from_rgb(0x38, 0xBD, 0xF8),
        TokenKind::Directive => Color32::from_rgb(0xFB, 0x71, 0x85),
        TokenKind::SystemTask => Color32::from_rgb(0x2D, 0xD4, 0xBF),
        TokenKind::Number => Color32::from_rgb(0xFB, 0xBF, 0x24),
        TokenKind::String => Color32::from_rgb(0x34, 0xD3, 0x99),
        TokenKind::Comment => Color32::from_rgb(0x6F, 0x83, 0x9D),
        TokenKind::Attribute => Color32::from_rgb(0xF5, 0x9E, 0x0B),
        TokenKind::PortName => Color32::from_rgb(0x7D, 0xD3, 0xFC),
        TokenKind::Operator => Color32::from_rgb(0x93, 0xB4, 0xD8),
        TokenKind::Variable => Color32::from_rgb(0xF4, 0x72, 0xB6),
    }
}

/// Expands ASCII tab characters to `tab_width`-column tab stops.
pub fn expand_tabs(line: &str, tab_width: usize) -> String {
    if tab_width == 0 || !line.contains('\t') {
        return line.to_owned();
    }
    let mut out = String::with_capacity(line.len() + 8);
    let mut col = 0usize;
    for ch in line.chars() {
        if ch == '\t' {
            let spaces = tab_width - (col % tab_width);
            for _ in 0..spaces {
                out.push(' ');
            }
            col += spaces;
        } else {
            out.push(ch);
            col += 1;
        }
    }
    out
}

/// Highlights an entire source document with multi-line state preserved across lines.
///
/// Each returned [`HighlightedLine`] has trailing `\r` stripped, tabs expanded to 4-column
/// stops, and sorted, non-overlapping spans continuously covering `0..text.len()`.
pub fn highlight_document(source: &str, lang: SourceLanguage) -> Vec<HighlightedLine> {
    let mut verilog_state = VerilogState::Normal;
    let mut block_comment = false;
    let mut py_triple: Option<u8> = None;
    let mut md_in_fence = false;

    source
        .lines()
        .map(|raw| {
            let trimmed_cr = raw.strip_suffix('\r').unwrap_or(raw);
            let is_makefile_recipe = trimmed_cr.starts_with('\t');
            let text = expand_tabs(trimmed_cr, 4);
            let spans = if text.is_empty() {
                Vec::new()
            } else {
                match lang {
                    SourceLanguage::Verilog | SourceLanguage::SystemVerilog => {
                        highlight_verilog_line(&text, &mut verilog_state)
                    }
                    SourceLanguage::Xdc => highlight_xdc_line(&text),
                    SourceLanguage::Makefile => {
                        highlight_makefile_line(&text, is_makefile_recipe)
                    }
                    SourceLanguage::Shell => highlight_shell_line(&text),
                    SourceLanguage::Python => highlight_python_line(&text, &mut py_triple),
                    SourceLanguage::Cpp => highlight_cpp_line(&text, &mut block_comment),
                    SourceLanguage::Web => highlight_web_line(&text, &mut block_comment),
                    SourceLanguage::Markdown => highlight_markdown_line(&text, &mut md_in_fence),
                    SourceLanguage::Plain => vec![HighlightSpan {
                        start: 0,
                        end: text.len(),
                        kind: TokenKind::Plain,
                    }],
                }
            };
            HighlightedLine { text, spans }
        })
        .collect()
}

/// Accumulates sorted, non-overlapping spans and coalesces adjacent spans of equal kind.
struct SpanBuilder {
    spans: Vec<HighlightSpan>,
    cursor: usize,
}

impl SpanBuilder {
    fn new() -> Self {
        Self {
            spans: Vec::new(),
            cursor: 0,
        }
    }

    fn push_raw(&mut self, start: usize, end: usize, kind: TokenKind) {
        if start >= end {
            return;
        }
        if let Some(last) = self.spans.last_mut() {
            if last.kind == kind && last.end == start {
                last.end = end;
                return;
            }
        }
        self.spans.push(HighlightSpan { start, end, kind });
    }

    fn push(&mut self, start: usize, end: usize, kind: TokenKind) {
        if start >= end {
            return;
        }
        if start > self.cursor {
            self.push_raw(self.cursor, start, TokenKind::Plain);
        }
        self.push_raw(start, end, kind);
        self.cursor = end;
    }

    fn finish(mut self, total_len: usize) -> Vec<HighlightSpan> {
        if self.cursor < total_len {
            self.push_raw(self.cursor, total_len, TokenKind::Plain);
        }
        self.spans
    }
}

/// Returns the byte length of the UTF-8 character starting at `idx`.
/// Caller must ensure `idx` is on a valid UTF-8 character boundary and `idx < s.len()`.
#[inline]
fn char_len_at(s: &str, idx: usize) -> usize {
    let b = s.as_bytes()[idx];
    if b < 0x80 {
        1
    } else {
        s[idx..].chars().next().map_or(1, char::len_utf8)
    }
}

#[inline]
fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

#[inline]
fn is_ident_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

#[inline]
fn is_verilog_ident_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$'
}

fn find_two_bytes(bytes: &[u8], start: usize, a: u8, b: u8) -> Option<usize> {
    if start + 1 >= bytes.len() {
        return None;
    }
    let mut i = start;
    while i + 1 < bytes.len() {
        if bytes[i] == a && bytes[i + 1] == b {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Scans a quoted string starting at `start` (where `bytes[start] == quote`) on a single line.
fn scan_quoted_string(line: &str, start: usize, quote: u8) -> usize {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = start + 1;
    while i < len {
        let b = bytes[i];
        if b == b'\\' {
            i += 1;
            if i < len {
                i += char_len_at(line, i);
            }
            continue;
        }
        if b == quote {
            return i + 1;
        }
        i += char_len_at(line, i);
    }
    len
}

/// Scans until closing `*)` for a Verilog synthesis attribute, ignoring `*)` inside `"..."`.
fn find_attribute_end(line: &str, start: usize) -> Option<usize> {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = start;
    while i < len {
        let b = bytes[i];
        if b == b'"' {
            i = scan_quoted_string(line, i, b'"');
            continue;
        }
        if b == b'*' && i + 1 < len && bytes[i + 1] == b')' {
            return Some(i + 2);
        }
        i += char_len_at(line, i);
    }
    None
}

// ============================================================================
// Verilog-2001 / SystemVerilog-2012 Stateful Lexer
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VerilogState {
    Normal,
    BlockComment,
    Attribute,
}

fn prev_prevents_port_name(prev: Option<u8>) -> bool {
    matches!(
        prev,
        Some(b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'$' | b')' | b']')
    )
}

#[inline]
fn is_based_digit(base: u8, b: u8) -> bool {
    match base.to_ascii_lowercase() {
        b'b' => matches!(b, b'0' | b'1' | b'x' | b'X' | b'z' | b'Z' | b'?' | b'_'),
        b'o' => matches!(b, b'0'..=b'7' | b'x' | b'X' | b'z' | b'Z' | b'?' | b'_'),
        b'd' => matches!(b, b'0'..=b'9' | b'x' | b'X' | b'z' | b'Z' | b'?' | b'_'),
        b'h' => {
            b.is_ascii_hexdigit() || matches!(b, b'x' | b'X' | b'z' | b'Z' | b'?' | b'_')
        }
        _ => false,
    }
}

/// Matches a Verilog based-literal tail starting at `'` (e.g. `'d1000`, `'sd-1`, `'hFF`, `'b 10xx_zz00`).
fn match_based_tail(bytes: &[u8], tick_pos: usize) -> Option<usize> {
    let len = bytes.len();
    if tick_pos >= len || bytes[tick_pos] != b'\'' {
        return None;
    }
    let mut j = tick_pos + 1;
    if j < len && matches!(bytes[j], b's' | b'S') {
        j += 1;
    }
    if j >= len || !matches!(bytes[j], b'b' | b'B' | b'o' | b'O' | b'd' | b'D' | b'h' | b'H') {
        return None;
    }
    let base = bytes[j];
    j += 1;

    while j < len && matches!(bytes[j], b' ' | b'\t') {
        j += 1;
    }

    // Permit an optional '-' right after base (e.g. `16'sd-1`) only if followed by a base digit.
    if j + 1 < len && bytes[j] == b'-' && is_based_digit(base, bytes[j + 1]) {
        j += 1;
    }

    let digit_start = j;
    while j < len && is_based_digit(base, bytes[j]) {
        j += 1;
    }
    if j > digit_start {
        Some(j)
    } else {
        None
    }
}

/// Matches an unsized based literal (`'hFF`, `'b1010`) or SV fill literal (`'0`, `'1`, `'x`, `'z`).
fn match_verilog_tick_literal(bytes: &[u8], start: usize) -> Option<usize> {
    if let Some(end) = match_based_tail(bytes, start) {
        return Some(end);
    }
    if start + 1 < bytes.len()
        && bytes[start] == b'\''
        && matches!(bytes[start + 1], b'0' | b'1' | b'x' | b'X' | b'z' | b'Z')
    {
        let next = start + 2;
        if next >= bytes.len() || !is_verilog_ident_cont(bytes[next]) {
            return Some(next);
        }
    }
    None
}

/// Matches a Verilog numeric literal starting with an ASCII digit:
/// sized based (`20'd1000000`, `8'b10xx_zz00`), float/scientific (`3.14`, `1e-6`),
/// time literal (`1ns`, `1ps`, `2.5us`), or plain integer (`100_000`).
fn match_verilog_number(bytes: &[u8], start: usize) -> usize {
    let len = bytes.len();
    let mut j = start;
    while j < len && (bytes[j].is_ascii_digit() || bytes[j] == b'_') {
        j += 1;
    }

    // Check for sized based literal: `[0-9][0-9_]*[ \t]*'<base><digits>`.
    let mut k = j;
    while k < len && matches!(bytes[k], b' ' | b'\t') {
        k += 1;
    }
    if k < len && bytes[k] == b'\'' {
        if let Some(end) = match_based_tail(bytes, k) {
            return end;
        }
    }

    // Optional fractional part: `.[0-9][0-9_]*`.
    if j + 1 < len && bytes[j] == b'.' && bytes[j + 1].is_ascii_digit() {
        j += 1;
        while j < len && (bytes[j].is_ascii_digit() || bytes[j] == b'_') {
            j += 1;
        }
    }

    // Optional scientific exponent: `[eE][+-]?[0-9][0-9_]*`.
    if j < len && matches!(bytes[j], b'e' | b'E') {
        let mut e = j + 1;
        if e < len && matches!(bytes[e], b'+' | b'-') {
            e += 1;
        }
        if e < len && bytes[e].is_ascii_digit() {
            while e < len && (bytes[e].is_ascii_digit() || bytes[e] == b'_') {
                e += 1;
            }
            j = e;
        }
    }

    // Optional Verilog time unit suffix (`fs`, `ps`, `ns`, `us`, `ms`, `s`) at word boundary.
    let unit_len = if j + 2 <= len
        && matches!(
            &bytes[j..j + 2],
            b"fs" | b"ps" | b"ns" | b"us" | b"ms"
        ) {
        2
    } else if j < len && bytes[j] == b's' {
        1
    } else {
        0
    };
    if unit_len > 0 {
        let after = j + unit_len;
        if after >= len || !is_verilog_ident_cont(bytes[after]) {
            j = after;
        }
    }

    j
}

fn match_verilog_operator(bytes: &[u8], i: usize) -> Option<usize> {
    let rem = &bytes[i..];
    if rem.len() >= 3
        && matches!(
            &rem[..3],
            b"===" | b"!==" | b"<<<" | b">>>" | b"==?" | b"!=?"
        )
    {
        return Some(3);
    }
    if rem.len() >= 2
        && matches!(
            &rem[..2],
            b"<="
                | b">="
                | b"=="
                | b"!="
                | b"+:"
                | b"-:"
                | b"&&"
                | b"||"
                | b"<<"
                | b">>"
                | b"->"
                | b"::"
                | b"**"
                | b"~&"
                | b"~|"
                | b"~^"
                | b"^~"
                | b"+="
                | b"-="
                | b"*="
                | b"/="
                | b"%="
                | b"&="
                | b"|="
                | b"^="
        )
    {
        return Some(2);
    }
    if matches!(
        bytes[i],
        b'#' | b'?'
            | b':'
            | b'@'
            | b'='
            | b'<'
            | b'>'
            | b'+'
            | b'-'
            | b'*'
            | b'/'
            | b'%'
            | b'&'
            | b'|'
            | b'^'
            | b'~'
            | b'!'
    ) {
        return Some(1);
    }
    None
}

fn verilog_word_kind(word: &str) -> TokenKind {
    match word {
        "module"
        | "endmodule"
        | "macromodule"
        | "begin"
        | "end"
        | "if"
        | "else"
        | "case"
        | "casex"
        | "casez"
        | "default"
        | "endcase"
        | "for"
        | "while"
        | "repeat"
        | "forever"
        | "do"
        | "always"
        | "always_ff"
        | "always_comb"
        | "always_latch"
        | "initial"
        | "final"
        | "assign"
        | "deassign"
        | "force"
        | "release"
        | "generate"
        | "endgenerate"
        | "function"
        | "endfunction"
        | "task"
        | "endtask"
        | "posedge"
        | "negedge"
        | "edge"
        | "or"
        | "and"
        | "not"
        | "nand"
        | "nor"
        | "xor"
        | "xnor"
        | "buf"
        | "return"
        | "break"
        | "continue"
        | "disable"
        | "fork"
        | "join"
        | "join_any"
        | "join_none"
        | "wait"
        | "package"
        | "endpackage"
        | "interface"
        | "endinterface"
        | "modport"
        | "import"
        | "export"
        | "typedef"
        | "struct"
        | "union"
        | "enum"
        | "packed"
        | "unique"
        | "priority"
        | "assert"
        | "assume"
        | "cover"
        | "property"
        | "endproperty"
        | "sequence"
        | "endsequence"
        | "automatic"
        | "static"
        | "const"
        | "ref"
        | "inside"
        | "with"
        | "specify"
        | "endspecify"
        | "primitive"
        | "endprimitive"
        | "table"
        | "endtable"
        | "class"
        | "endclass"
        | "extends"
        | "virtual"
        | "foreach"
        | "null" => TokenKind::Keyword,

        "input"
        | "output"
        | "inout"
        | "wire"
        | "reg"
        | "logic"
        | "bit"
        | "byte"
        | "shortint"
        | "int"
        | "longint"
        | "integer"
        | "real"
        | "shortreal"
        | "realtime"
        | "time"
        | "string"
        | "void"
        | "signed"
        | "unsigned"
        | "parameter"
        | "localparam"
        | "defparam"
        | "genvar"
        | "tri"
        | "tri0"
        | "tri1"
        | "triand"
        | "trior"
        | "trireg"
        | "wand"
        | "wor"
        | "supply0"
        | "supply1"
        | "uwire"
        | "event"
        | "chandle" => TokenKind::Type,

        _ => TokenKind::Plain,
    }
}

fn highlight_verilog_line(line: &str, state: &mut VerilogState) -> Vec<HighlightSpan> {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut out = SpanBuilder::new();
    let mut i = 0usize;
    let mut prev_non_ws: Option<u8> = None;

    while i < len {
        match *state {
            VerilogState::BlockComment => {
                if let Some(end_pos) = find_two_bytes(bytes, i, b'*', b'/') {
                    let end = end_pos + 2;
                    out.push(i, end, TokenKind::Comment);
                    i = end;
                    *state = VerilogState::Normal;
                } else {
                    out.push(i, len, TokenKind::Comment);
                    break;
                }
            }
            VerilogState::Attribute => {
                if let Some(end) = find_attribute_end(line, i) {
                    out.push(i, end, TokenKind::Attribute);
                    i = end;
                    *state = VerilogState::Normal;
                } else {
                    out.push(i, len, TokenKind::Attribute);
                    break;
                }
            }
            VerilogState::Normal => {
                let b = bytes[i];

                // Whitespace does not alter `prev_non_ws`.
                if matches!(b, b' ' | b'\t' | b'\r') {
                    i += 1;
                    continue;
                }

                // Line comment `// ...`
                if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
                    out.push(i, len, TokenKind::Comment);
                    break;
                }

                // Block comment `/* ... */`
                if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    if let Some(end_pos) = find_two_bytes(bytes, i + 2, b'*', b'/') {
                        let end = end_pos + 2;
                        out.push(i, end, TokenKind::Comment);
                        i = end;
                    } else {
                        out.push(i, len, TokenKind::Comment);
                        *state = VerilogState::BlockComment;
                        break;
                    }
                    continue;
                }

                // Synthesis attribute `(* ... *)` — guard against `always @(*)` wildcard!
                if b == b'('
                    && i + 1 < len
                    && bytes[i + 1] == b'*'
                    && prev_non_ws != Some(b'@')
                    && bytes.get(i + 2) != Some(&b')')
                {
                    if let Some(end) = find_attribute_end(line, i + 2) {
                        out.push(i, end, TokenKind::Attribute);
                        i = end;
                    } else {
                        out.push(i, len, TokenKind::Attribute);
                        *state = VerilogState::Attribute;
                        break;
                    }
                    continue;
                }

                // String literal `"..."`
                if b == b'"' {
                    let end = scan_quoted_string(line, i, b'"');
                    out.push(i, end, TokenKind::String);
                    prev_non_ws = Some(b'"');
                    i = end;
                    continue;
                }

                // Compiler directive `` `timescale ``, `` `define ``, `` `MACRO ``
                if b == b'`' && i + 1 < len && is_ident_start(bytes[i + 1]) {
                    let mut end = i + 2;
                    while end < len && is_ident_cont(bytes[end]) {
                        end += 1;
                    }
                    out.push(i, end, TokenKind::Directive);
                    prev_non_ws = Some(bytes[end - 1]);
                    i = end;
                    continue;
                }

                // System task / function `$display`, `$clog2`, `$finish`
                if b == b'$' && i + 1 < len && is_ident_start(bytes[i + 1]) {
                    let mut end = i + 2;
                    while end < len && is_verilog_ident_cont(bytes[end]) {
                        end += 1;
                    }
                    out.push(i, end, TokenKind::SystemTask);
                    prev_non_ws = Some(bytes[end - 1]);
                    i = end;
                    continue;
                }

                // Escaped Verilog identifier `\foo.bar ` (terminated by whitespace)
                if b == b'\\' && i + 1 < len && !bytes[i + 1].is_ascii_whitespace() {
                    let mut end = i + 1;
                    while end < len && !bytes[end].is_ascii_whitespace() {
                        end += char_len_at(line, end);
                    }
                    out.push(i, end, TokenKind::Plain);
                    prev_non_ws = Some(b'_');
                    i = end;
                    continue;
                }

                // Unsized based literal (`'hFF`, `'b1010`) or SV fill literal (`'0`, `'1`, `'x`, `'z`)
                if b == b'\'' {
                    if let Some(end) = match_verilog_tick_literal(bytes, i) {
                        out.push(i, end, TokenKind::Number);
                        prev_non_ws = Some(bytes[end - 1]);
                        i = end;
                        continue;
                    }
                    prev_non_ws = Some(b'\'');
                    i += 1;
                    continue;
                }

                // Sized based, decimal, float, scientific, or time literal
                if b.is_ascii_digit() {
                    let end = match_verilog_number(bytes, i);
                    out.push(i, end, TokenKind::Number);
                    prev_non_ws = Some(bytes[end - 1]);
                    i = end;
                    continue;
                }

                // Named port or parameter connection (`.clk(CLK)`, `.DEBOUNCE_CYCLES(...)`)
                if b == b'.'
                    && i + 1 < len
                    && is_ident_start(bytes[i + 1])
                    && !prev_prevents_port_name(prev_non_ws)
                {
                    let mut end = i + 2;
                    while end < len && is_verilog_ident_cont(bytes[end]) {
                        end += 1;
                    }
                    out.push(i, end, TokenKind::PortName);
                    prev_non_ws = Some(bytes[end - 1]);
                    i = end;
                    continue;
                }

                // Identifier / keyword / type
                if is_ident_start(b) {
                    let mut end = i + 1;
                    while end < len && is_verilog_ident_cont(bytes[end]) {
                        end += 1;
                    }
                    let kind = verilog_word_kind(&line[i..end]);
                    out.push(i, end, kind);
                    prev_non_ws = Some(bytes[end - 1]);
                    i = end;
                    continue;
                }

                // Multi-character and single-character operators
                if let Some(op_len) = match_verilog_operator(bytes, i) {
                    let end = i + op_len;
                    out.push(i, end, TokenKind::Operator);
                    prev_non_ws = Some(bytes[end - 1]);
                    i = end;
                    continue;
                }

                // Punctuation or non-ASCII text
                let step = char_len_at(line, i);
                prev_non_ws = Some(if step == 1 { b } else { 0xFF });
                i += step;
            }
        }
    }

    out.finish(len)
}

// ============================================================================
// XDC / Tcl Constraint Lexer
// ============================================================================

fn xdc_word_kind(word: &str) -> TokenKind {
    match word {
        "set_property"
        | "create_clock"
        | "create_generated_clock"
        | "get_ports"
        | "get_pins"
        | "get_nets"
        | "get_clocks"
        | "get_cells"
        | "set_false_path"
        | "set_max_delay"
        | "set_min_delay"
        | "set_multicycle_path"
        | "set_input_delay"
        | "set_output_delay"
        | "set_clock_groups"
        | "set_clock_uncertainty"
        | "set_clock_latency"
        | "set_load"
        | "set_case_analysis"
        | "current_design"
        | "list"
        | "dict"
        | "set"
        | "foreach"
        | "if"
        | "else"
        | "elseif"
        | "for"
        | "while"
        | "proc"
        | "return"
        | "expr"
        | "source" => TokenKind::Keyword,

        "PACKAGE_PIN"
        | "IOSTANDARD"
        | "LVCMOS33"
        | "LVCMOS25"
        | "LVCMOS18"
        | "LVCMOS15"
        | "LVCMOS12"
        | "LVDS_25"
        | "TMDS_33"
        | "SSTL135"
        | "SSTL15"
        | "SSTL18_I"
        | "SSTL18_II"
        | "DIFF_SSTL135"
        | "DIFF_SSTL15"
        | "HSTL_I"
        | "SLEW"
        | "FAST"
        | "SLOW"
        | "DRIVE"
        | "PULLUP"
        | "PULLDOWN"
        | "KEEPER"
        | "CLOCK_DEDICATED_ROUTE"
        | "DIFF_TERM"
        | "LOC"
        | "BEL"
        | "IOB"
        | "TRUE"
        | "FALSE"
        | "BITSTREAM"
        | "CONFIG_VOLTAGE"
        | "CFGBVS"
        | "VCCO"
        | "GND"
        | "DONT_TOUCH"
        | "MARK_DEBUG"
        | "ASYNC_REG" => TokenKind::Type,

        _ => TokenKind::Plain,
    }
}

fn highlight_xdc_line(line: &str) -> Vec<HighlightSpan> {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut out = SpanBuilder::new();
    let mut i = 0usize;
    let mut prev_is_delim = true;

    while i < len {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            prev_is_delim = true;
            i += 1;
            continue;
        }
        if b == b'#' {
            out.push(i, len, TokenKind::Comment);
            break;
        }
        if b == b'"' {
            let end = scan_quoted_string(line, i, b'"');
            out.push(i, end, TokenKind::String);
            prev_is_delim = false;
            i = end;
            continue;
        }
        if b == b'$' {
            if let Some(end) = scan_dollar_variable(bytes, i) {
                out.push(i, end, TokenKind::Variable);
                prev_is_delim = false;
                i = end;
                continue;
            }
        }
        // XDC / Tcl option flags: `-dict`, `-name`, `-period`, `-waveform`, `-add`, ...
        if b == b'-' && prev_is_delim && i + 1 < len && bytes[i + 1].is_ascii_alphabetic() {
            let mut end = i + 2;
            while end < len && (is_ident_cont(bytes[end]) || bytes[end] == b'-') {
                end += 1;
            }
            out.push(i, end, TokenKind::Type);
            prev_is_delim = false;
            i = end;
            continue;
        }
        if b.is_ascii_digit() && prev_is_delim {
            let end = scan_generic_number(bytes, i);
            out.push(i, end, TokenKind::Number);
            prev_is_delim = false;
            i = end;
            continue;
        }
        if is_ident_start(b) {
            let mut end = i + 1;
            while end < len && is_ident_cont(bytes[end]) {
                end += 1;
            }
            let kind = xdc_word_kind(&line[i..end]);
            out.push(i, end, kind);
            prev_is_delim = false;
            i = end;
            continue;
        }

        let step = char_len_at(line, i);
        prev_is_delim = step == 1 && matches!(b, b'[' | b']' | b'{' | b'}' | b'(' | b')' | b';' | b',');
        i += step;
    }

    out.finish(len)
}

// ============================================================================
// Makefile Lexer
// ============================================================================

/// Scans a Makefile variable reference starting at `$`:
/// `$(VAR)`, `${VAR}`, `$$var`, `$@`, `$<`, `$^`, `$+`, `$?`, `$*`, `$%`, or `$X`.
fn scan_make_variable(bytes: &[u8], start: usize) -> Option<usize> {
    let len = bytes.len();
    if start >= len || bytes[start] != b'$' || start + 1 >= len {
        return None;
    }
    let next = bytes[start + 1];
    if next == b'(' || next == b'{' {
        let open = next;
        let close = if open == b'(' { b')' } else { b'}' };
        let mut depth = 1usize;
        let mut j = start + 2;
        while j < len {
            if bytes[j] == open {
                depth += 1;
            } else if bytes[j] == close {
                depth -= 1;
                if depth == 0 {
                    return Some(j + 1);
                }
            }
            j += 1;
        }
        return Some(len);
    }
    if next == b'$' {
        let mut j = start + 2;
        if j < len && (bytes[j] == b'(' || bytes[j] == b'{') {
            return Some(j);
        }
        while j < len && is_ident_cont(bytes[j]) {
            j += 1;
        }
        return Some(j);
    }
    if matches!(next, b'@' | b'<' | b'^' | b'+' | b'?' | b'*' | b'%')
        || next.is_ascii_alphanumeric()
        || next == b'_'
    {
        return Some(start + 2);
    }
    None
}

/// Scans a Makefile expression slice `[start..end)` highlighting variables, strings,
/// operators, and `#` comments.
fn highlight_makefile_segment(
    line: &str,
    start: usize,
    end: usize,
    default_kind: TokenKind,
    allow_comments: bool,
    out: &mut SpanBuilder,
) {
    let bytes = line.as_bytes();
    let mut i = start;
    while i < end {
        let b = bytes[i];
        if allow_comments && b == b'#' {
            out.push(i, end, TokenKind::Comment);
            break;
        }
        if b == b'$' {
            if let Some(var_end) = scan_make_variable(bytes, i) {
                let clamped = var_end.min(end);
                out.push(i, clamped, TokenKind::Variable);
                i = clamped;
                continue;
            }
        }
        if b == b'"' || b == b'\'' {
            let quote = b;
            let str_end = scan_quoted_string(&line[..end], i, quote);
            if quote == b'"' {
                // Keep `$(VAR)` highlighted inside double-quoted Makefile strings.
                let mut s = i;
                let mut seg_start = i;
                while s < str_end {
                    if bytes[s] == b'$' {
                        if let Some(var_end) = scan_make_variable(bytes, s) {
                            let clamped = var_end.min(str_end);
                            out.push(seg_start, s, TokenKind::String);
                            out.push(s, clamped, TokenKind::Variable);
                            s = clamped;
                            seg_start = clamped;
                            continue;
                        }
                    }
                    s += char_len_at(line, s);
                }
                out.push(seg_start, str_end, TokenKind::String);
            } else {
                out.push(i, str_end, TokenKind::String);
            }
            i = str_end;
            continue;
        }
        if default_kind == TokenKind::Plain {
            if i + 2 <= end && matches!(&bytes[i..i + 2], b":=" | b"?=" | b"+=" | b"!=" | b"&&" | b"||")
            {
                out.push(i, i + 2, TokenKind::Operator);
                i += 2;
                continue;
            }
            if matches!(b, b'|' | b'>' | b'=') {
                out.push(i, i + 1, TokenKind::Operator);
                i += 1;
                continue;
            }
        }
        let step = char_len_at(line, i);
        if default_kind != TokenKind::Plain && !b.is_ascii_whitespace() {
            out.push(i, i + step, default_kind);
        }
        i += step;
    }
}

/// Checks if a non-recipe Makefile line is a variable assignment (`NAME := val`, etc.),
/// returning `(name_end, op_start, op_end)`.
fn find_makefile_assignment(bytes: &[u8], start: usize) -> Option<(usize, usize, usize)> {
    let len = bytes.len();
    let mut j = start;
    if j >= len || !is_ident_start(bytes[j]) {
        return None;
    }
    while j < len && (is_ident_cont(bytes[j]) || bytes[j] == b'-' || bytes[j] == b'.') {
        j += 1;
    }
    let name_end = j;
    while j < len && matches!(bytes[j], b' ' | b'\t') {
        j += 1;
    }
    let op_start = j;
    if op_start + 3 <= len && &bytes[op_start..op_start + 3] == b"::=" {
        Some((name_end, op_start, op_start + 3))
    } else if op_start + 2 <= len
        && matches!(&bytes[op_start..op_start + 2], b":=" | b"?=" | b"+=" | b"!=")
    {
        Some((name_end, op_start, op_start + 2))
    } else if op_start < len && bytes[op_start] == b'=' {
        Some((name_end, op_start, op_start + 1))
    } else {
        None
    }
}

/// Finds a rule separator `:` (or `::`) outside `$(...)`/`${...}` and quotes on a Makefile line.
fn find_makefile_rule_colon(bytes: &[u8], start: usize) -> Option<(usize, usize)> {
    let len = bytes.len();
    let mut j = start;
    let mut depth = 0usize;
    while j < len {
        let b = bytes[j];
        if b == b'#' && depth == 0 {
            return None;
        }
        if b == b'$' && j + 1 < len && (bytes[j + 1] == b'(' || bytes[j + 1] == b'{') {
            depth += 1;
            j += 2;
            continue;
        }
        if depth > 0 && (b == b')' || b == b'}') {
            depth -= 1;
            j += 1;
            continue;
        }
        if depth == 0 && b == b':' {
            // Exclude assignment operators `:=` and `::=`.
            if j + 1 < len && bytes[j + 1] == b'=' {
                return None;
            }
            if j + 2 < len && bytes[j + 1] == b':' && bytes[j + 2] == b'=' {
                return None;
            }
            let op_end = if j + 1 < len && bytes[j + 1] == b':' {
                j + 2
            } else {
                j + 1
            };
            return Some((j, op_end));
        }
        j += 1;
    }
    None
}

fn is_makefile_special_directive(word: &str) -> bool {
    matches!(
        word,
        ".PHONY"
            | ".DELETE_ON_ERROR"
            | ".DEFAULT_GOAL"
            | ".SILENT"
            | ".PRECIOUS"
            | ".SECONDARY"
            | ".SUFFIXES"
            | ".ONESHELL"
            | ".EXPORT_ALL_VARIABLES"
            | ".NOTPARALLEL"
            | ".INTERMEDIATE"
            | ".SECONDEXPANSION"
    )
}

fn is_makefile_keyword_directive(word: &str) -> bool {
    matches!(
        word,
        "ifeq"
            | "ifneq"
            | "ifdef"
            | "ifndef"
            | "else"
            | "endif"
            | "include"
            | "-include"
            | "sinclude"
            | "export"
            | "unexport"
            | "override"
            | "define"
            | "endef"
            | "vpath"
    )
}

fn highlight_makefile_line(line: &str, is_recipe: bool) -> Vec<HighlightSpan> {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut out = SpanBuilder::new();

    let mut start = 0usize;
    while start < len && matches!(bytes[start], b' ' | b'\t') {
        start += 1;
    }
    if start >= len {
        return out.finish(len);
    }
    if bytes[start] == b'#' {
        out.push(start, len, TokenKind::Comment);
        return out.finish(len);
    }

    if !is_recipe {
        // Check leading directive keyword (`ifeq`, `include`, `export`, etc.).
        let mut w_end = start;
        while w_end < len
            && (is_ident_cont(bytes[w_end]) || bytes[w_end] == b'.' || bytes[w_end] == b'-')
        {
            w_end += 1;
        }
        let first_word = &line[start..w_end];
        if is_makefile_special_directive(first_word) {
            out.push(start, w_end, TokenKind::Directive);
            let mut rest = w_end;
            if rest < len && bytes[rest] == b':' {
                out.push(rest, rest + 1, TokenKind::Operator);
                rest += 1;
            }
            highlight_makefile_segment(line, rest, len, TokenKind::Plain, true, &mut out);
            return out.finish(len);
        }
        if is_makefile_keyword_directive(first_word)
            && (w_end == len || bytes[w_end].is_ascii_whitespace())
        {
            out.push(start, w_end, TokenKind::Directive);
            highlight_makefile_segment(line, w_end, len, TokenKind::Plain, true, &mut out);
            return out.finish(len);
        }

        // Variable assignment: `VAR := value`.
        if let Some((name_end, op_start, op_end)) = find_makefile_assignment(bytes, start) {
            out.push(start, name_end, TokenKind::Variable);
            out.push(op_start, op_end, TokenKind::Operator);
            highlight_makefile_segment(line, op_end, len, TokenKind::Plain, true, &mut out);
            return out.finish(len);
        }

        // Rule target: `target: prereqs`.
        if let Some((colon_pos, colon_end)) = find_makefile_rule_colon(bytes, start) {
            highlight_makefile_segment(line, start, colon_pos, TokenKind::Keyword, false, &mut out);
            out.push(colon_pos, colon_end, TokenKind::Operator);
            highlight_makefile_segment(line, colon_end, len, TokenKind::Plain, true, &mut out);
            return out.finish(len);
        }
    }

    highlight_makefile_segment(line, start, len, TokenKind::Plain, true, &mut out);
    out.finish(len)
}

// ============================================================================
// Shared Helpers for Companion Languages
// ============================================================================

fn scan_dollar_variable(bytes: &[u8], start: usize) -> Option<usize> {
    let len = bytes.len();
    if start >= len || bytes[start] != b'$' || start + 1 >= len {
        return None;
    }
    let next = bytes[start + 1];
    if next == b'{' {
        let mut j = start + 2;
        while j < len {
            if bytes[j] == b'}' {
                return Some(j + 1);
            }
            j += 1;
        }
        return Some(len);
    }
    if is_ident_start(next) {
        let mut j = start + 2;
        while j < len && is_ident_cont(bytes[j]) {
            j += 1;
        }
        return Some(j);
    }
    if next.is_ascii_digit() || matches!(next, b'@' | b'*' | b'?' | b'#' | b'$' | b'!' | b'-') {
        return Some(start + 2);
    }
    None
}

fn scan_generic_number(bytes: &[u8], start: usize) -> usize {
    let len = bytes.len();
    let mut j = start;
    if j + 2 <= len && bytes[j] == b'0' && matches!(bytes[j + 1], b'x' | b'X' | b'b' | b'B' | b'o' | b'O')
    {
        j += 2;
        while j < len && (bytes[j].is_ascii_hexdigit() || bytes[j] == b'_') {
            j += 1;
        }
        return j;
    }
    while j < len && (bytes[j].is_ascii_digit() || bytes[j] == b'_') {
        j += 1;
    }
    if j + 1 < len && bytes[j] == b'.' && bytes[j + 1].is_ascii_digit() {
        j += 1;
        while j < len && (bytes[j].is_ascii_digit() || bytes[j] == b'_') {
            j += 1;
        }
    }
    if j < len && matches!(bytes[j], b'e' | b'E') {
        let mut e = j + 1;
        if e < len && matches!(bytes[e], b'+' | b'-') {
            e += 1;
        }
        if e < len && bytes[e].is_ascii_digit() {
            while e < len && (bytes[e].is_ascii_digit() || bytes[e] == b'_') {
                e += 1;
            }
            j = e;
        }
    }
    // Optional C/C++ numeric suffixes (`u`, `l`, `f`, etc.)
    while j < len && matches!(bytes[j], b'u' | b'U' | b'l' | b'L' | b'f' | b'F') {
        j += 1;
    }
    j
}

// ============================================================================
// Shell Lexer
// ============================================================================

fn highlight_shell_line(line: &str) -> Vec<HighlightSpan> {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut out = SpanBuilder::new();
    let mut i = 0usize;

    while i < len {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'#' {
            if i == 0 && len >= 2 && bytes[1] == b'!' {
                out.push(0, len, TokenKind::Directive);
            } else {
                out.push(i, len, TokenKind::Comment);
            }
            break;
        }
        if b == b'"' || b == b'\'' {
            let end = scan_quoted_string(line, i, b);
            out.push(i, end, TokenKind::String);
            i = end;
            continue;
        }
        if b == b'$' {
            if let Some(end) = scan_dollar_variable(bytes, i) {
                out.push(i, end, TokenKind::Variable);
                i = end;
                continue;
            }
        }
        if b.is_ascii_digit() && (i == 0 || !is_ident_cont(bytes[i - 1])) {
            let end = scan_generic_number(bytes, i);
            out.push(i, end, TokenKind::Number);
            i = end;
            continue;
        }
        if is_ident_start(b) {
            let mut end = i + 1;
            while end < len && is_ident_cont(bytes[end]) {
                end += 1;
            }
            let kind = match &line[i..end] {
                "if" | "then" | "else" | "elif" | "fi" | "for" | "in" | "do" | "done"
                | "while" | "until" | "case" | "esac" | "function" | "return" | "exit"
                | "export" | "local" | "readonly" | "unset" | "set" | "shift" | "break"
                | "continue" | "source" | "eval" | "exec" | "trap" | "true" | "false" => {
                    TokenKind::Keyword
                }
                _ => TokenKind::Plain,
            };
            out.push(i, end, kind);
            i = end;
            continue;
        }
        if i + 2 <= len && matches!(&bytes[i..i + 2], b"&&" | b"||" | b">>" | b"<<" | b"==" | b"!=") {
            out.push(i, i + 2, TokenKind::Operator);
            i += 2;
            continue;
        }
        if matches!(b, b'|' | b'>' | b'<' | b'=' | b'&' | b';') {
            out.push(i, i + 1, TokenKind::Operator);
            i += 1;
            continue;
        }

        i += char_len_at(line, i);
    }

    out.finish(len)
}

// ============================================================================
// Python Lexer
// ============================================================================

fn find_triple_quote(bytes: &[u8], start: usize, quote: u8) -> Option<usize> {
    let mut i = start;
    while i + 2 < bytes.len() {
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == quote && bytes[i + 1] == quote && bytes[i + 2] == quote {
            return Some(i + 3);
        }
        i += 1;
    }
    None
}

fn highlight_python_line(line: &str, triple_quote: &mut Option<u8>) -> Vec<HighlightSpan> {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut out = SpanBuilder::new();
    let mut i = 0usize;

    while i < len {
        if let Some(q) = *triple_quote {
            if let Some(end) = find_triple_quote(bytes, i, q) {
                out.push(i, end, TokenKind::String);
                i = end;
                *triple_quote = None;
            } else {
                out.push(i, len, TokenKind::String);
                break;
            }
            continue;
        }

        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'#' {
            out.push(i, len, TokenKind::Comment);
            break;
        }
        if (b == b'"' || b == b'\'') && i + 2 < len && bytes[i + 1] == b && bytes[i + 2] == b {
            if let Some(end) = find_triple_quote(bytes, i + 3, b) {
                out.push(i, end, TokenKind::String);
                i = end;
            } else {
                out.push(i, len, TokenKind::String);
                *triple_quote = Some(b);
                break;
            }
            continue;
        }
        if b == b'"' || b == b'\'' {
            let end = scan_quoted_string(line, i, b);
            out.push(i, end, TokenKind::String);
            i = end;
            continue;
        }
        if b == b'@' && i + 1 < len && is_ident_start(bytes[i + 1]) {
            let mut end = i + 2;
            while end < len && (is_ident_cont(bytes[end]) || bytes[end] == b'.') {
                end += 1;
            }
            out.push(i, end, TokenKind::Directive);
            i = end;
            continue;
        }
        if b.is_ascii_digit() {
            let end = scan_generic_number(bytes, i);
            out.push(i, end, TokenKind::Number);
            i = end;
            continue;
        }
        if is_ident_start(b) {
            let mut end = i + 1;
            while end < len && is_ident_cont(bytes[end]) {
                end += 1;
            }
            let kind = match &line[i..end] {
                "def" | "class" | "return" | "if" | "elif" | "else" | "for" | "while" | "in"
                | "not" | "and" | "or" | "is" | "import" | "from" | "as" | "with" | "try"
                | "except" | "finally" | "raise" | "pass" | "break" | "continue" | "yield"
                | "lambda" | "async" | "await" | "assert" | "del" | "global" | "nonlocal"
                | "match" | "case" | "True" | "False" | "None" => TokenKind::Keyword,
                "int" | "float" | "str" | "bool" | "bytes" | "list" | "dict" | "set" | "tuple"
                | "object" | "type" | "self" | "cls" => TokenKind::Type,
                _ => TokenKind::Plain,
            };
            out.push(i, end, kind);
            i = end;
            continue;
        }
        if i + 2 <= len
            && matches!(
                &bytes[i..i + 2],
                b"=="
                    | b"!="
                    | b"<="
                    | b">="
                    | b"->"
                    | b":="
                    | b"**"
                    | b"//"
                    | b"<<"
                    | b">>"
                    | b"+="
                    | b"-="
                    | b"*="
                    | b"/="
            )
        {
            out.push(i, i + 2, TokenKind::Operator);
            i += 2;
            continue;
        }
        if matches!(
            b,
            b'=' | b'+' | b'-' | b'*' | b'/' | b'%' | b'<' | b'>' | b'&' | b'|' | b'^' | b'~' | b':'
        ) {
            out.push(i, i + 1, TokenKind::Operator);
            i += 1;
            continue;
        }

        i += char_len_at(line, i);
    }

    out.finish(len)
}

// ============================================================================
// C / C++ Lexer
// ============================================================================

fn highlight_cpp_line(line: &str, in_block_comment: &mut bool) -> Vec<HighlightSpan> {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut out = SpanBuilder::new();
    let mut i = 0usize;

    // Preprocessor directive at start of line (when not inside block comment).
    if !*in_block_comment {
        let mut ws = 0usize;
        while ws < len && matches!(bytes[ws], b' ' | b'\t') {
            ws += 1;
        }
        if ws < len && bytes[ws] == b'#' {
            let mut end = ws + 1;
            while end < len && matches!(bytes[end], b' ' | b'\t') {
                end += 1;
            }
            while end < len && is_ident_cont(bytes[end]) {
                end += 1;
            }
            out.push(ws, end, TokenKind::Directive);
            i = end;
        }
    }

    while i < len {
        if *in_block_comment {
            if let Some(pos) = find_two_bytes(bytes, i, b'*', b'/') {
                out.push(i, pos + 2, TokenKind::Comment);
                i = pos + 2;
                *in_block_comment = false;
            } else {
                out.push(i, len, TokenKind::Comment);
                break;
            }
            continue;
        }

        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            out.push(i, len, TokenKind::Comment);
            break;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            if let Some(pos) = find_two_bytes(bytes, i + 2, b'*', b'/') {
                out.push(i, pos + 2, TokenKind::Comment);
                i = pos + 2;
            } else {
                out.push(i, len, TokenKind::Comment);
                *in_block_comment = true;
                break;
            }
            continue;
        }
        if b == b'"' || b == b'\'' {
            let end = scan_quoted_string(line, i, b);
            out.push(i, end, TokenKind::String);
            i = end;
            continue;
        }
        if b.is_ascii_digit() {
            let end = scan_generic_number(bytes, i);
            out.push(i, end, TokenKind::Number);
            i = end;
            continue;
        }
        if is_ident_start(b) {
            let mut end = i + 1;
            while end < len && is_ident_cont(bytes[end]) {
                end += 1;
            }
            let kind = match &line[i..end] {
                "if" | "else" | "for" | "while" | "do" | "switch" | "case" | "default"
                | "break" | "continue" | "return" | "goto" | "sizeof" | "typedef" | "struct"
                | "union" | "enum" | "class" | "namespace" | "using" | "template" | "typename"
                | "public" | "private" | "protected" | "virtual" | "override" | "final"
                | "const" | "constexpr" | "static" | "extern" | "inline" | "volatile"
                | "mutable" | "new" | "delete" | "try" | "catch" | "throw" | "nullptr" | "true"
                | "false" | "this" | "auto" | "operator" | "friend" | "explicit" | "noexcept" => {
                    TokenKind::Keyword
                }
                "void" | "bool" | "char" | "short" | "int" | "long" | "float" | "double"
                | "signed" | "unsigned" | "size_t" | "ssize_t" | "ptrdiff_t" | "int8_t"
                | "int16_t" | "int32_t" | "int64_t" | "uint8_t" | "uint16_t" | "uint32_t"
                | "uint64_t" | "string" | "vector" => TokenKind::Type,
                _ => TokenKind::Plain,
            };
            out.push(i, end, kind);
            i = end;
            continue;
        }
        if i + 2 <= len
            && matches!(
                &bytes[i..i + 2],
                b"::"
                    | b"->"
                    | b"<="
                    | b">="
                    | b"=="
                    | b"!="
                    | b"&&"
                    | b"||"
                    | b"<<"
                    | b">>"
                    | b"++"
                    | b"--"
                    | b"+="
                    | b"-="
                    | b"*="
                    | b"/="
            )
        {
            out.push(i, i + 2, TokenKind::Operator);
            i += 2;
            continue;
        }
        if matches!(
            b,
            b'=' | b'<'
                | b'>'
                | b'+'
                | b'-'
                | b'*'
                | b'/'
                | b'%'
                | b'&'
                | b'|'
                | b'^'
                | b'~'
                | b'!'
                | b'?'
                | b':'
        ) {
            out.push(i, i + 1, TokenKind::Operator);
            i += 1;
            continue;
        }

        i += char_len_at(line, i);
    }

    out.finish(len)
}

// ============================================================================
// Web (JS / TS / JSON / HTML / CSS) Lexer
// ============================================================================

fn highlight_web_line(line: &str, in_block_comment: &mut bool) -> Vec<HighlightSpan> {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut out = SpanBuilder::new();
    let mut i = 0usize;

    while i < len {
        if *in_block_comment {
            if let Some(pos) = find_two_bytes(bytes, i, b'*', b'/') {
                out.push(i, pos + 2, TokenKind::Comment);
                i = pos + 2;
                *in_block_comment = false;
            } else {
                out.push(i, len, TokenKind::Comment);
                break;
            }
            continue;
        }

        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            out.push(i, len, TokenKind::Comment);
            break;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            if let Some(pos) = find_two_bytes(bytes, i + 2, b'*', b'/') {
                out.push(i, pos + 2, TokenKind::Comment);
                i = pos + 2;
            } else {
                out.push(i, len, TokenKind::Comment);
                *in_block_comment = true;
                break;
            }
            continue;
        }
        if b == b'"' || b == b'\'' || b == b'`' {
            let end = scan_quoted_string(line, i, b);
            out.push(i, end, TokenKind::String);
            i = end;
            continue;
        }
        if b.is_ascii_digit() {
            let end = scan_generic_number(bytes, i);
            out.push(i, end, TokenKind::Number);
            i = end;
            continue;
        }
        if is_ident_start(b) {
            let mut end = i + 1;
            while end < len && is_ident_cont(bytes[end]) {
                end += 1;
            }
            let kind = match &line[i..end] {
                "function" | "const" | "let" | "var" | "return" | "if" | "else" | "for"
                | "while" | "do" | "switch" | "case" | "default" | "break" | "continue"
                | "class" | "extends" | "new" | "this" | "super" | "import" | "export" | "from"
                | "async" | "await" | "try" | "catch" | "finally" | "throw" | "typeof"
                | "instanceof" | "in" | "of" | "true" | "false" | "null" | "undefined"
                | "interface" | "type" | "enum" | "public" | "private" | "readonly" => {
                    TokenKind::Keyword
                }
                "string" | "number" | "boolean" | "void" | "any" | "unknown" | "never"
                | "object" | "Array" | "Promise" | "Record" | "Map" | "Set" => TokenKind::Type,
                _ => TokenKind::Plain,
            };
            out.push(i, end, kind);
            i = end;
            continue;
        }
        if i + 3 <= len && matches!(&bytes[i..i + 3], b"===" | b"!==") {
            out.push(i, i + 3, TokenKind::Operator);
            i += 3;
            continue;
        }
        if i + 2 <= len
            && matches!(
                &bytes[i..i + 2],
                b"=>" | b"<=" | b">=" | b"==" | b"!=" | b"&&" | b"||" | b"??" | b"?."
            )
        {
            out.push(i, i + 2, TokenKind::Operator);
            i += 2;
            continue;
        }
        if matches!(
            b,
            b'=' | b'<' | b'>' | b'+' | b'-' | b'*' | b'/' | b'%' | b'!' | b'?' | b':'
        ) {
            out.push(i, i + 1, TokenKind::Operator);
            i += 1;
            continue;
        }

        i += char_len_at(line, i);
    }

    out.finish(len)
}

// ============================================================================
// Markdown Lexer
// ============================================================================

fn highlight_markdown_line(line: &str, in_fence: &mut bool) -> Vec<HighlightSpan> {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let trimmed = line.trim_start();

    if trimmed.starts_with("```") {
        *in_fence = !*in_fence;
        return vec![HighlightSpan {
            start: 0,
            end: len,
            kind: TokenKind::Directive,
        }];
    }
    if *in_fence {
        return vec![HighlightSpan {
            start: 0,
            end: len,
            kind: TokenKind::Plain,
        }];
    }
    if trimmed.starts_with('#') {
        return vec![HighlightSpan {
            start: 0,
            end: len,
            kind: TokenKind::Keyword,
        }];
    }
    if trimmed.starts_with('>') {
        return vec![HighlightSpan {
            start: 0,
            end: len,
            kind: TokenKind::Comment,
        }];
    }

    let mut out = SpanBuilder::new();
    let mut i = 0usize;
    while i < len && bytes[i] == b' ' {
        i += 1;
    }
    // Bullet list marker `- `, `* `, `+ `
    if i + 1 < len && matches!(bytes[i], b'-' | b'*' | b'+') && bytes[i + 1] == b' ' {
        out.push(i, i + 1, TokenKind::Operator);
        i += 2;
    }

    while i < len {
        if bytes[i] == b'`' {
            let mut end = i + 1;
            while end < len && bytes[end] != b'`' {
                end += char_len_at(line, end);
            }
            if end < len {
                end += 1;
            }
            out.push(i, end, TokenKind::String);
            i = end;
            continue;
        }
        if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'*' {
            if let Some(close) = find_two_bytes(bytes, i + 2, b'*', b'*') {
                out.push(i, close + 2, TokenKind::Type);
                i = close + 2;
                continue;
            }
        }
        i += char_len_at(line, i);
    }

    out.finish(len)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verifies invariants on every line: sorted, non-overlapping, valid UTF-8 char boundaries,
    /// non-empty spans continuously covering `0..line.text.len()`.
    fn assert_valid_lines(lines: &[HighlightedLine]) {
        for (line_idx, line) in lines.iter().enumerate() {
            if line.text.is_empty() {
                assert!(
                    line.spans.is_empty(),
                    "line {line_idx}: empty text should have no spans"
                );
                continue;
            }
            let mut expected_start = 0usize;
            for span in &line.spans {
                assert!(
                    span.start < span.end,
                    "line {line_idx}: empty or reversed span {span:?}"
                );
                assert_eq!(
                    span.start, expected_start,
                    "line {line_idx}: gap or overlap before {span:?}"
                );
                assert!(
                    span.end <= line.text.len(),
                    "line {line_idx}: span end {} exceeds len {}",
                    span.end,
                    line.text.len()
                );
                assert!(
                    line.text.is_char_boundary(span.start)
                        && line.text.is_char_boundary(span.end),
                    "line {line_idx}: invalid UTF-8 boundary in {span:?} for {:?}",
                    line.text
                );
                expected_start = span.end;
            }
            assert_eq!(
                expected_start,
                line.text.len(),
                "line {line_idx}: spans did not cover entire line"
            );
        }
    }

    fn tokens_of(line: &HighlightedLine) -> Vec<(&str, TokenKind)> {
        line.spans
            .iter()
            .map(|s| (&line.text[s.start..s.end], s.kind))
            .collect()
    }

    fn has_token(line: &HighlightedLine, needle: &str, expected: TokenKind) -> bool {
        line.spans
            .iter()
            .any(|s| &line.text[s.start..s.end] == needle && s.kind == expected)
    }

    #[test]
    fn expand_tabs_aligns_to_tab_stops() {
        assert_eq!(expand_tabs("\tfoo", 4), "    foo");
        assert_eq!(expand_tabs("a\tb", 4), "a   b");
        assert_eq!(expand_tabs("abcd\te", 4), "abcd    e");
        assert_eq!(expand_tabs("中文\tx", 4), "中文  x");
        assert_eq!(expand_tabs("no_tabs", 4), "no_tabs");
    }

    #[test]
    fn verilog_multiline_block_comment_and_resume() {
        let src = "\
/* first line comment
   middle line with module wire 8'hFF
   closing line */ assign LED = 1'b1;";
        let lines = highlight_document(src, SourceLanguage::Verilog);
        assert_valid_lines(&lines);
        assert_eq!(lines.len(), 3);

        assert_eq!(tokens_of(&lines[0]), vec![("/* first line comment", TokenKind::Comment)]);
        assert_eq!(
            tokens_of(&lines[1]),
            vec![("   middle line with module wire 8'hFF", TokenKind::Comment)]
        );
        assert!(has_token(&lines[2], "   closing line */", TokenKind::Comment));
        assert!(has_token(&lines[2], "assign", TokenKind::Keyword));
        assert!(has_token(&lines[2], "1'b1", TokenKind::Number));
    }

    #[test]
    fn verilog_numeric_literals_and_timescale() {
        let src = "\
`timescale 1ns/1ps
localparam A = 20'd1000000;
localparam B = 4'ha + 8'b10xx_zz00 + 16'sd-1 + 7'b0;
localparam C = 'hFF + 'b1010 + '0 + '1 + 'x + 'z;
localparam D = 100_000 + 3.14 + 1e-6;";
        let lines = highlight_document(src, SourceLanguage::Verilog);
        assert_valid_lines(&lines);

        assert!(has_token(&lines[0], "`timescale", TokenKind::Directive));
        assert!(has_token(&lines[0], "1ns", TokenKind::Number));
        assert!(has_token(&lines[0], "1ps", TokenKind::Number));

        assert!(has_token(&lines[1], "localparam", TokenKind::Type));
        assert!(has_token(&lines[1], "20'd1000000", TokenKind::Number));

        assert!(has_token(&lines[2], "4'ha", TokenKind::Number));
        assert!(has_token(&lines[2], "8'b10xx_zz00", TokenKind::Number));
        assert!(has_token(&lines[2], "16'sd-1", TokenKind::Number));
        assert!(has_token(&lines[2], "7'b0", TokenKind::Number));

        assert!(has_token(&lines[3], "'hFF", TokenKind::Number));
        assert!(has_token(&lines[3], "'b1010", TokenKind::Number));
        assert!(has_token(&lines[3], "'0", TokenKind::Number));
        assert!(has_token(&lines[3], "'1", TokenKind::Number));
        assert!(has_token(&lines[3], "'x", TokenKind::Number));
        assert!(has_token(&lines[3], "'z", TokenKind::Number));

        assert!(has_token(&lines[4], "100_000", TokenKind::Number));
        assert!(has_token(&lines[4], "3.14", TokenKind::Number));
        assert!(has_token(&lines[4], "1e-6", TokenKind::Number));
    }

    #[test]
    fn verilog_attributes_and_always_star_sensitivity() {
        let src = "\
(* keep = \"true\", dont_touch = \"yes\" *)
wire sig;
(* mark_debug = \"true\",
   keep = \"true\" *)
always @(*) begin
    q <= d;
end";
        let lines = highlight_document(src, SourceLanguage::Verilog);
        assert_valid_lines(&lines);

        assert_eq!(
            tokens_of(&lines[0]),
            vec![("(* keep = \"true\", dont_touch = \"yes\" *)", TokenKind::Attribute)]
        );
        assert!(has_token(&lines[1], "wire", TokenKind::Type));
        assert_eq!(
            tokens_of(&lines[2]),
            vec![("(* mark_debug = \"true\",", TokenKind::Attribute)]
        );
        assert_eq!(
            tokens_of(&lines[3]),
            vec![("   keep = \"true\" *)", TokenKind::Attribute)]
        );
        // `always @(*)` must NOT be treated as a synthesis attribute!
        assert!(has_token(&lines[4], "always", TokenKind::Keyword));
        assert!(has_token(&lines[4], "begin", TokenKind::Keyword));
        assert!(
            !lines[4].spans.iter().any(|s| s.kind == TokenKind::Attribute),
            "always @(*) must not produce Attribute spans: {:?}",
            tokens_of(&lines[4])
        );
        assert!(has_token(&lines[5], "<=", TokenKind::Operator));
        assert!(has_token(&lines[6], "end", TokenKind::Keyword));
    }

    #[test]
    fn verilog_port_bindings_vs_hierarchical_refs() {
        let src = "\
keypad #(.DEBOUNCE_CYCLES(DEBOUNCE_CYCLES)) keypad_inst (
    .clk(CLK), .sw_clear(SW0)
);
assign probe = dut.u_core.clk;";
        let lines = highlight_document(src, SourceLanguage::Verilog);
        assert_valid_lines(&lines);

        assert!(has_token(&lines[0], ".DEBOUNCE_CYCLES", TokenKind::PortName));
        assert!(has_token(&lines[1], ".clk", TokenKind::PortName));
        assert!(has_token(&lines[1], ".sw_clear", TokenKind::PortName));

        assert!(
            !lines[3].spans.iter().any(|s| s.kind == TokenKind::PortName),
            "hierarchical ref dut.u_core.clk must not highlight as PortName: {:?}",
            tokens_of(&lines[3])
        );
    }

    #[test]
    fn verilog_directives_system_tasks_and_utf8_comments() {
        let src = "\
`define WIDTH 8
initial begin
\t// 仅在最高可见数字左边的第一个空位显示负号。
\t$display(\"w=%0d\", $clog2(`WIDTH));
\t$finish;
end";
        let lines = highlight_document(src, SourceLanguage::Verilog);
        assert_valid_lines(&lines);

        assert!(has_token(&lines[0], "`define", TokenKind::Directive));
        assert!(has_token(&lines[0], "8", TokenKind::Number));
        assert!(has_token(&lines[1], "initial", TokenKind::Keyword));
        assert!(lines[2].text.starts_with("    // "));
        assert!(has_token(
            &lines[2],
            "// 仅在最高可见数字左边的第一个空位显示负号。",
            TokenKind::Comment
        ));
        assert!(has_token(&lines[3], "$display", TokenKind::SystemTask));
        assert!(has_token(&lines[3], "\"w=%0d\"", TokenKind::String));
        assert!(has_token(&lines[3], "$clog2", TokenKind::SystemTask));
        assert!(has_token(&lines[3], "`WIDTH", TokenKind::Directive));
        assert!(has_token(&lines[4], "$finish", TokenKind::SystemTask));
    }

    #[test]
    fn xdc_highlighting_and_crlf_handling() {
        let src = "\
set_property -dict { PACKAGE_PIN E3 IOSTANDARD LVCMOS33 } [get_ports { CLK }]; #clk\r\n\
create_clock -name sys_clk_pin -period 10.00 [get_ports {CLK}];\r\n";
        let lines = highlight_document(src, SourceLanguage::Xdc);
        assert_valid_lines(&lines);
        assert_eq!(lines.len(), 2);
        assert!(!lines[0].text.ends_with('\r'));

        assert!(has_token(&lines[0], "set_property", TokenKind::Keyword));
        assert!(has_token(&lines[0], "-dict", TokenKind::Type));
        assert!(has_token(&lines[0], "PACKAGE_PIN", TokenKind::Type));
        assert!(has_token(&lines[0], "IOSTANDARD", TokenKind::Type));
        assert!(has_token(&lines[0], "LVCMOS33", TokenKind::Type));
        assert!(has_token(&lines[0], "get_ports", TokenKind::Keyword));
        assert!(has_token(&lines[0], "#clk", TokenKind::Comment));

        assert!(has_token(&lines[1], "create_clock", TokenKind::Keyword));
        assert!(has_token(&lines[1], "-period", TokenKind::Type));
        assert!(has_token(&lines[1], "10.00", TokenKind::Number));
    }

    #[test]
    fn makefile_highlighting() {
        let src = "\
# Nexys 4 DDR 构建规则
TOP ?= top
.PHONY: all lint sim
all: lint sim
$(VVP): $(RTL) | $(BUILD)
\tiverilog -g2012 -o $@ $(RTL)";
        let lines = highlight_document(src, SourceLanguage::Makefile);
        assert_valid_lines(&lines);

        assert_eq!(
            tokens_of(&lines[0]),
            vec![("# Nexys 4 DDR 构建规则", TokenKind::Comment)]
        );
        assert!(has_token(&lines[1], "TOP", TokenKind::Variable));
        assert!(has_token(&lines[1], "?=", TokenKind::Operator));
        assert!(has_token(&lines[2], ".PHONY", TokenKind::Directive));
        assert!(has_token(&lines[3], "all", TokenKind::Keyword));
        assert!(has_token(&lines[3], ":", TokenKind::Operator));
        assert!(has_token(&lines[4], "$(VVP)", TokenKind::Variable));
        assert!(has_token(&lines[4], "$(RTL)", TokenKind::Variable));
        assert!(has_token(&lines[4], "|", TokenKind::Operator));
        assert!(lines[5].text.starts_with("    iverilog"));
        assert!(has_token(&lines[5], "$@", TokenKind::Variable));
        assert!(has_token(&lines[5], "$(RTL)", TokenKind::Variable));
    }

    #[test]
    fn all_token_colors_are_opaque() {
        let kinds = [
            TokenKind::Plain,
            TokenKind::Keyword,
            TokenKind::Type,
            TokenKind::Directive,
            TokenKind::SystemTask,
            TokenKind::Number,
            TokenKind::String,
            TokenKind::Comment,
            TokenKind::Attribute,
            TokenKind::PortName,
            TokenKind::Operator,
            TokenKind::Variable,
        ];
        for kind in kinds {
            assert_eq!(token_color(kind).a(), 255);
        }
    }
}
