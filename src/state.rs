use ropey::Rope;
use tree_sitter::{Parser, Tree};
use regex::RegexBuilder;
use crate::actions::{Action, Direction, Motion, TextObject, SelectionScope};
use crate::highlight::HighlightManager;
use arboard::Clipboard;
use std::time::{Duration, Instant};

pub(crate) const TAB_WIDTH: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cursor {
    pub head: usize,
    pub anchor: Option<usize>,
    pub preferred_column: Option<usize>,
}

impl Cursor {
    pub fn new(head: usize) -> Self {
        Self { head, anchor: None, preferred_column: None }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptType {
    SaveAs,
    Open,
    Find,
    Replace,
    FindForReplace,
    Command,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputContext {
    FindChar(Direction),
    SelectToChar(Direction),
    Surround,
    LeapFirst,
    LeapSecond(char),
    SurroundTag,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SnapshotKind {
    InsertChar,
    InsertStr,
    Delete,
    Replace,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditorMode {
    Normal,
    Prompt {
        prompt_type: PromptType,
        input: String,
        cursor_idx: usize,
        completion_options: Vec<String>,
        selected_option: usize,
        scroll_offset: usize,
        base_dir: std::path::PathBuf,
    },
    WaitingForInput {
        context: InputContext,
    },
}

pub struct EditorState {
    pub buffer: Rope,
    pub cursors: Vec<Cursor>,
    pub main_cursor_idx: usize,
    pub status_message: String,
    pub status_time: Instant,
    pub input_status_message: String, // For "Count: ...", "Surround: ..."
    pub parser: Parser,
    parser_ready: bool,
    pub highlight: HighlightManager,
    pub tree: Option<Tree>,
    pub scroll_line: usize,
    pub scroll_wrap: usize,
    pub file_path: Option<std::path::PathBuf>,
    pub modified: bool,
    pub should_quit: bool,
    pub quit_warning_shown: bool,
    pub clipboard: Option<Clipboard>,
    pub internal_clipboard: String,
    pub undo_stack: Vec<(Rope, Vec<Cursor>)>,
    pub redo_stack: Vec<(Rope, Vec<Cursor>)>,
    pub mode: EditorMode,
    pub pending_open_path: Option<std::path::PathBuf>,
    pub pending_count: String,
    pub find_query: String,
    pub replace_query: String,
    pub find_start_cursor: Option<Cursor>,
    pub last_action: Option<Action>,
    pub surround_tag_buffer: String,
    pub status_timer: usize,
    pub find_regex: bool,
    pub find_case_sensitive: bool,
    pub find_matches: Vec<(usize, usize)>,
    pub find_matches_dirty: bool,
    pub current_match_index: Option<usize>,
    pub count_mode_active: bool,
    last_snapshot_kind: Option<SnapshotKind>,
    tree_dirty: bool,
    last_tree_update: Instant,
}

fn parse_rope(parser: &mut Parser, rope: &Rope, old_tree: Option<&Tree>) -> Option<Tree> {
    parser.parse(rope.to_string(), old_tree)
}

#[allow(
    clippy::collapsible_else_if,
    clippy::collapsible_if,
    clippy::if_same_then_else
)]
impl EditorState {
    pub fn new(file_path: Option<std::path::PathBuf>) -> anyhow::Result<Self> {
        let (buffer, actual_path) = if let Some(ref path) = file_path {
            if path.exists() {
                let content = std::fs::read_to_string(path)?;
                (Rope::from_str(&content), Some(path.clone()))
            } else {
                (Rope::new(), Some(path.clone()))
            }
        } else {
            (Rope::from_str("fn main() {\n    println!(\"Hello, Chord!\");\n}"), None)
        };
        
        let mut parser = Parser::new();
        let mut highlight = HighlightManager::new();
        let mut parser_ready = false;

        if let Some(ref path) = actual_path {
            let ext = path.extension().and_then(|ext| ext.to_str());
            if let Some(lang) = highlight.set_language_for_extension(ext) {
                if parser.set_language(&lang).is_ok() {
                    parser_ready = true;
                }
            }
        } else if let Some(lang) = highlight.set_language_by_name("rust") {
            if parser.set_language(&lang).is_ok() {
                parser_ready = true;
            }
        }

        let tree = if parser_ready {
            parse_rope(&mut parser, &buffer, None)
        } else {
            None
        };
        
        let clipboard = Clipboard::new().ok();

        Ok(Self {
            buffer,
            cursors: vec![Cursor::new(0)],
            main_cursor_idx: 0,
            status_message: String::new(),
            status_time: Instant::now(),
            input_status_message: String::new(),
            parser,
            parser_ready,
            highlight,
            tree,
            scroll_line: 0,
            scroll_wrap: 0,
            file_path: actual_path,
            modified: false,
            should_quit: false,
            quit_warning_shown: false,
            clipboard,
            internal_clipboard: String::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            mode: EditorMode::Normal,
            pending_open_path: None,
            pending_count: String::new(),
            find_query: String::new(),
            replace_query: String::new(),
            find_start_cursor: None,
            last_action: None,
            surround_tag_buffer: String::new(),
            status_timer: 0,
            find_regex: false,
            find_case_sensitive: false,
            find_matches: Vec::new(),
            find_matches_dirty: true,
            current_match_index: None,
            count_mode_active: false,
            last_snapshot_kind: None,
            tree_dirty: false,
            last_tree_update: Instant::now(),
        })
    }

    pub fn byte_to_coord(&self, byte_idx: usize) -> (usize, usize) {
        let line_idx = self.buffer.byte_to_line(byte_idx);
        let line_start_byte = self.buffer.line_to_byte(line_idx);
        let col_idx = byte_idx - line_start_byte;
        (col_idx, line_idx)
    }

    pub(crate) fn clamp_scroll_position(&mut self, content_width: usize) {
        let total_lines = self.buffer.len_lines().max(1);
        if self.scroll_line >= total_lines {
            self.scroll_line = total_lines - 1;
            self.scroll_wrap = 0;
        }
        let wrap_count = self.wrap_count_for_line(self.scroll_line, content_width).max(1);
        if self.scroll_wrap >= wrap_count {
            self.scroll_wrap = wrap_count - 1;
        }
    }

    pub(crate) fn wrap_segments_for_line(&self, line_idx: usize, content_width: usize) -> Vec<(usize, usize)> {
        let line = self.buffer.line(line_idx);
        let width = content_width.max(1);
        let mut segments = Vec::new();
        let mut start_byte = 0;
        let mut current_byte = 0;
        let mut col = 0;

        for c in line.chars() {
            let char_len = c.len_utf8();
            let char_width = if c == '\t' { TAB_WIDTH } else { 1 };

            if c == '\n' {
                if start_byte < current_byte {
                    segments.push((start_byte, current_byte));
                }
                start_byte = current_byte + char_len;
                current_byte += char_len;
                col = 0;
                continue;
            }

            if col + char_width > width && current_byte > start_byte {
                segments.push((start_byte, current_byte));
                start_byte = current_byte;
                col = 0;
            }

            col += char_width;
            current_byte += char_len;
        }

        let line_len = line.len_bytes();
        if start_byte < line_len {
            segments.push((start_byte, line_len));
        }
        if segments.is_empty() {
            segments.push((0, 0));
        }
        segments
    }

    pub(crate) fn wrap_count_for_line(&self, line_idx: usize, content_width: usize) -> usize {
        self.wrap_segments_for_line(line_idx, content_width).len().max(1)
    }

    pub(crate) fn advance_visual_position(
        &self,
        mut line_idx: usize,
        mut wrap_idx: usize,
        mut steps: usize,
        content_width: usize,
    ) -> (usize, usize) {
        let total_lines = self.buffer.len_lines().max(1);
        if line_idx >= total_lines {
            line_idx = total_lines - 1;
            wrap_idx = 0;
        }
        while steps > 0 {
            let wrap_count = self.wrap_count_for_line(line_idx, content_width).max(1);
            if wrap_idx + 1 < wrap_count {
                wrap_idx += 1;
            } else {
                if line_idx + 1 >= total_lines {
                    wrap_idx = wrap_count - 1;
                    break;
                }
                line_idx += 1;
                wrap_idx = 0;
            }
            steps -= 1;
        }
        (line_idx, wrap_idx)
    }

    pub(crate) fn retreat_visual_position(
        &self,
        mut line_idx: usize,
        mut wrap_idx: usize,
        mut steps: usize,
        content_width: usize,
    ) -> (usize, usize) {
        let total_lines = self.buffer.len_lines().max(1);
        if line_idx >= total_lines {
            line_idx = total_lines - 1;
            wrap_idx = self.wrap_count_for_line(line_idx, content_width).saturating_sub(1);
        }
        while steps > 0 {
            if wrap_idx > 0 {
                wrap_idx -= 1;
            } else {
                if line_idx == 0 {
                    return (0, 0);
                }
                line_idx -= 1;
                wrap_idx = self.wrap_count_for_line(line_idx, content_width).saturating_sub(1);
            }
            steps -= 1;
        }
        (line_idx, wrap_idx)
    }

    pub(crate) fn wrap_index_for_byte(&self, line_idx: usize, byte_idx: usize, content_width: usize) -> usize {
        let line_start = self.buffer.line_to_byte(line_idx);
        let relative = byte_idx.saturating_sub(line_start);
        let segments = self.wrap_segments_for_line(line_idx, content_width);
        for (idx, (start, end)) in segments.iter().enumerate() {
            if relative < *end || idx == segments.len() - 1 {
                if relative < *start {
                    return idx;
                }
                return idx;
            }
        }
        segments.len().saturating_sub(1)
    }

    pub(crate) fn byte_for_visual_col(
        &self,
        line_idx: usize,
        wrap_idx: usize,
        col: usize,
        content_width: usize,
    ) -> usize {
        let segments = self.wrap_segments_for_line(line_idx, content_width);
        let line = self.buffer.line(line_idx);
        let line_start = self.buffer.line_to_byte(line_idx);
        let (start_rel, end_rel) = segments
            .get(wrap_idx)
            .copied()
            .unwrap_or_else(|| {
                let len = line.len_bytes();
                (len, len)
            });
        let mut current_col = 0;
        let mut current_byte_rel = start_rel;
        for c in line.byte_slice(start_rel..end_rel).chars() {
            let char_width = if c == '\t' { TAB_WIDTH } else { 1 };
            if current_col + char_width > col {
                break;
            }
            current_col += char_width;
            current_byte_rel += c.len_utf8();
        }
        line_start + current_byte_rel
    }

    pub fn handle_action(&mut self, action: Action) {
        if matches!(self.mode, EditorMode::Prompt { .. }) {
            self.handle_prompt_action(action);
            return;
        }
        
        if let EditorMode::WaitingForInput { context } = &self.mode {
            // Handle input for waiting mode
            if let Action::InsertChar(c) = action {
                let context = context.clone();
                // Don't reset mode yet if we need more input
                match context {
                    InputContext::FindChar(dir) => {
                        self.mode = EditorMode::Normal;
                        self.input_status_message.clear();
                        self.find_char(c, dir, false);
                    },
                    InputContext::SelectToChar(dir) => {
                        self.mode = EditorMode::Normal;
                        self.input_status_message.clear();
                        self.find_char(c, dir, true);
                    },
                    InputContext::Surround => {
                        if c == '<' {
                            self.mode = EditorMode::WaitingForInput { context: InputContext::SurroundTag };
                            self.surround_tag_buffer.clear();
                            self.input_status_message = "Surround Tag: <".to_string();
                        } else {
                            self.mode = EditorMode::Normal;
                            self.input_status_message.clear();
                            self.surround_tag(&c.to_string());
                        }
                    },
                    InputContext::LeapFirst => {
                        self.mode = EditorMode::WaitingForInput { context: InputContext::LeapSecond(c) };
                        self.input_status_message = format!("Leap: {}{}", c, "_");
                    },
                    InputContext::LeapSecond(first) => {
                        self.mode = EditorMode::Normal;
                        self.input_status_message.clear();
                        self.leap(first, c);
                    },
                    InputContext::SurroundTag => {
                        if c == '>' {
                            self.mode = EditorMode::Normal;
                            self.input_status_message.clear();
                            self.surround_tag(&self.surround_tag_buffer.clone());
                        } else {
                            self.surround_tag_buffer.push(c);
                            self.input_status_message = format!("Surround Tag: <{}", self.surround_tag_buffer);
                        }
                    }
                }
                return;
            } else if let Action::ClearSelection | Action::Quit = action {
                self.mode = EditorMode::Normal;
                self.status_message = "Cancelled".to_string();
                self.input_status_message.clear();
                return;
            } else if let Action::InsertNewline = action {
                 if let EditorMode::WaitingForInput { context: InputContext::SurroundTag } = &self.mode {
                     self.mode = EditorMode::Normal;
                     self.input_status_message.clear();
                     self.surround_tag(&self.surround_tag_buffer.clone());
                     return;
                 }
            }
            // Ignore other actions while waiting
            return;
        }

        if self.count_mode_active {
            match action {
                Action::InsertChar(c) => {
                    if c.is_ascii_digit() {
                        self.pending_count.push(c);
                        self.input_status_message = format!("Count: {}", self.pending_count);
                        return;
                    } else {
                        self.cancel_count_mode();
                    }
                }
                Action::Delete(Motion::Char, Direction::Backward) => {
                    self.pending_count.pop();
                    if self.pending_count.is_empty() {
                        self.input_status_message = "Count: ".to_string();
                    } else {
                        self.input_status_message = format!("Count: {}", self.pending_count);
                    }
                    return;
                }
                Action::ClearSelection | Action::Quit => {
                    self.cancel_count_mode();
                    return;
                }
                _ => {
                    self.count_mode_active = false;
                    if self.pending_count.is_empty() {
                        self.input_status_message.clear();
                    } else {
                        self.input_status_message = format!("Count: {}", self.pending_count);
                    }
                }
            }
        }

        // Handle Count Mode Input via quick shortcuts
        if let Action::Debug(ref msg) = action {
            if msg.starts_with("QuickCount ") {
                let digit = msg.trim_start_matches("QuickCount ");
                self.pending_count.push_str(digit);
                self.input_status_message = format!("Count: {}", self.pending_count);
                self.count_mode_active = false;
                return;
            }
        }
        
        let count = if !self.pending_count.is_empty() {
            let c = self.pending_count.parse::<usize>().unwrap_or(1);
            self.pending_count.clear();
            self.count_mode_active = false;
            self.input_status_message.clear();
            c.min(10000)
        } else {
            if self.count_mode_active {
                self.count_mode_active = false;
                self.input_status_message.clear();
            }
            1
        };

        let repeatable = !matches!(
            action,
            Action::Quit
                | Action::ForceQuit
                | Action::Save
                | Action::SaveAs
                | Action::Open
                | Action::Help
                | Action::Redraw
                | Action::CommandPalette
                | Action::EnterCountMode
                | Action::Debug(_)
                | Action::Repeat
                | Action::Undo
                | Action::Redo
                | Action::PromptCancel
                | Action::PromptExit
        );
        
        if repeatable {
            self.last_action = Some(action.clone());
        }
        
        let iterations = if repeatable { count } else { 1 };
        
        for _ in 0..iterations {
            self.perform_action(action.clone());
            if self.should_quit { break; }
        }
    }

    pub fn set_status_message(&mut self, message: String) {
        self.status_message = message;
        self.status_time = Instant::now();
    }

    fn prepare_snapshot(&mut self, kind: SnapshotKind) {
        if self.last_snapshot_kind != Some(kind) {
            self.snapshot();
        }
        self.last_snapshot_kind = Some(kind);
    }

    fn reset_snapshot_kind(&mut self) {
        self.last_snapshot_kind = None;
    }

    fn mark_tree_dirty(&mut self) {
        self.tree_dirty = true;
        self.find_matches_dirty = true;
    }

    fn refresh_tree_if_needed(&mut self) {
        if self.parser_ready && self.tree_dirty && self.last_tree_update.elapsed() >= Duration::from_millis(200) {
            self.update_tree();
        }
    }

    fn configure_language_from_path(&mut self) {
        let ext = self
            .file_path
            .as_ref()
            .and_then(|p| p.extension())
            .and_then(|e| e.to_str());
        
        // Always clear the old tree when switching languages to prevent
        // tree-sitter from using incompatible tree data
        self.tree = None;
        
        if let Some(language) = self.highlight.set_language_for_extension(ext) {
            self.parser_ready = self.parser.set_language(&language).is_ok();
        } else {
            self.parser_ready = false;
        }

        if self.parser_ready {
            self.mark_tree_dirty();
        }
    }

    fn cancel_count_mode(&mut self) {
        self.count_mode_active = false;
        self.pending_count.clear();
        self.input_status_message.clear();
    }

    pub fn on_find_settings_changed(&mut self) {
        self.find_matches_dirty = true;
        let _ = self.ensure_find_matches();
    }

    fn ensure_find_matches(&mut self) -> bool {
        if !self.find_matches_dirty {
            return true;
        }

        if self.find_query.is_empty() {
            self.find_matches.clear();
            self.find_matches_dirty = false;
            self.current_match_index = None;
            return true;
        }

        match self.compute_find_matches() {
            Ok(matches) => {
                self.find_matches = matches;
                self.find_matches_dirty = false;
                self.update_current_match_from_cursor();
                true
            }
            Err(err) => {
                self.find_matches.clear();
                self.find_matches_dirty = false;
                self.current_match_index = None;
                self.set_status_message(format!("Regex error: {}", err));
                false
            }
        }
    }

    fn compute_find_matches(&self) -> Result<Vec<(usize, usize)>, regex::Error> {
        if self.find_query.is_empty() {
            return Ok(Vec::new());
        }

        let pattern = if self.find_regex {
            self.find_query.clone()
        } else {
            regex::escape(&self.find_query)
        };

        let regex = RegexBuilder::new(&pattern)
            .case_insensitive(!self.find_case_sensitive)
            .build()?;

        let text = self.buffer.to_string();
        Ok(regex.find_iter(&text).map(|m| (m.start(), m.end())).collect())
    }

    fn update_current_match_from_cursor(&mut self) {
        let (start, end) = self.current_selection_range();
        self.current_match_index = self.match_index_for_range(start, end);
    }

    fn match_index_for_range(&self, start: usize, end: usize) -> Option<usize> {
        self.find_matches
            .iter()
            .position(|(m_start, m_end)| *m_start == start && *m_end == end)
    }

    fn current_selection_range(&self) -> (usize, usize) {
        let cursor = &self.cursors[self.main_cursor_idx];
        let start = cursor.anchor.unwrap_or(cursor.head).min(cursor.head);
        let end = cursor.anchor.unwrap_or(cursor.head).max(cursor.head);
        (start, end)
    }

    fn jump_to_match(&mut self, idx: usize) {
        if idx >= self.find_matches.len() {
            return;
        }
        let (start, end) = self.find_matches[idx];
        let mut cursor = Cursor::new(end);
        cursor.anchor = Some(start);
        cursor.head = end;
        cursor.preferred_column = None;
        self.cursors = vec![cursor];
        self.main_cursor_idx = 0;
        self.current_match_index = Some(idx);
    }

    fn lower_bound_end(&self, byte: usize) -> usize {
        let mut low = 0;
        let mut high = self.find_matches.len();
        while low < high {
            let mid = (low + high) / 2;
            if self.find_matches[mid].1 <= byte {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        low
    }

    pub fn should_highlight_matches(&self) -> bool {
        self.is_find_prompt_active() && !self.find_query.is_empty() && !self.find_matches.is_empty()
    }

    fn is_find_prompt_active(&self) -> bool {
        matches!(
            self.mode,
            EditorMode::Prompt { prompt_type: PromptType::Find | PromptType::FindForReplace | PromptType::Replace, .. }
        )
    }

    pub fn fill_line_match_ranges(&mut self, start: usize, end: usize, out: &mut Vec<(usize, usize)>) {
        out.clear();
        if self.find_query.is_empty() {
            return;
        }
        if !self.ensure_find_matches() {
            return;
        }
        if self.find_matches.is_empty() {
            return;
        }

        let mut idx = self.lower_bound_end(start);
        if idx > 0 {
            idx -= 1;
            while idx > 0 && self.find_matches[idx - 1].1 > start {
                idx -= 1;
            }
        }

        for &(m_start, m_end) in self.find_matches[idx..].iter() {
            if m_start >= end {
                break;
            }
            if m_end <= start {
                continue;
            }
            let clamped_start = m_start.max(start);
            let clamped_end = m_end.min(end);
            if clamped_start < clamped_end {
                out.push((clamped_start, clamped_end));
            }
        }
    }

    fn adjust_positions_after_edit(&mut self, edit_start: usize, old_len: usize, diff: isize) {
        for cursor in &mut self.cursors {
            Self::adjust_position(&mut cursor.head, edit_start, old_len, diff);
            if let Some(anchor) = &mut cursor.anchor {
                Self::adjust_position(anchor, edit_start, old_len, diff);
            }
        }
    }

    fn adjust_position(value: &mut usize, edit_start: usize, old_len: usize, diff: isize) {
        if *value >= edit_start + old_len {
            *value = (*value as isize + diff) as usize;
        } else if *value > edit_start {
            *value = edit_start;
        }
    }

    fn close_find_prompt(&mut self, restore_cursor: bool) {
        if restore_cursor {
            if let Some(cursor) = self.find_start_cursor.take() {
                self.cursors = vec![cursor];
                self.main_cursor_idx = 0;
            }
        } else {
            self.find_start_cursor = None;
        }
        self.current_match_index = None;
    }

    fn perform_action(&mut self, action: Action) {
        let editing_action = matches!(
            action,
            Action::InsertChar(_)
                | Action::InsertNewline
                | Action::InsertTab
                | Action::Delete(_, _)
                | Action::DeleteTextObject(_, _)
                | Action::ForceIndent
                | Action::ForceDedent
                | Action::Dedent
                | Action::Paste
                | Action::Cut
        );
        if !editing_action {
            self.reset_snapshot_kind();
        }

        match action {
            Action::Quit => {
                if self.modified {
                    if self.quit_warning_shown {
                        self.should_quit = true;
                    } else {
                        self.set_status_message("Unsaved changes! Press C-q again to force quit".to_string());
                        self.quit_warning_shown = true;
                    }
                } else {
                    self.should_quit = true;
                }
            }
            Action::ForceQuit => self.should_quit = true,
            Action::Save => {
                if self.file_path.is_none() {
                    self.enter_prompt(PromptType::SaveAs);
                } else {
                    if let Err(e) = self.save() {
                        self.set_status_message(format!("Error saving: {}", e));
                    } else {
                        self.set_status_message("Saved!".to_string());
                        self.modified = false;
                        self.quit_warning_shown = false;
                    }
                }
            }
            Action::SaveAs => self.enter_prompt(PromptType::SaveAs),
            Action::Open => {
                if self.pending_open_path.is_some() && self.status_message.contains("Unsaved changes") {
                    if let Some(path) = self.pending_open_path.take() {
                        if let Err(e) = self.open(path) {
                            self.set_status_message(format!("Error opening: {}", e));
                        } else {
                            self.set_status_message("Opened!".to_string());
                        }
                    }
                } else {
                    self.enter_prompt(PromptType::Open);
                }
            }
            Action::Help => self.set_status_message("Help: C-q Quit, C-s Save, C-o Open, C-S-s SaveAs".to_string()),
            Action::Redraw => { /* Just triggers redraw in main loop */ },
            Action::PromptCancel | Action::PromptExit => { /* handled inside prompt mode */ },
            Action::CommandPalette => self.enter_prompt(PromptType::Command),
            Action::EnterCountMode => {
                self.count_mode_active = true;
                self.pending_count.clear();
                self.input_status_message = "Count: ".to_string();
            }
            
            Action::Undo => self.undo(),
            Action::Redo => self.redo(),
            Action::Copy => self.copy(),
            Action::Cut => self.cut(),
            Action::Paste => self.paste(),
            Action::SelectAll => {
                self.cursors = vec![Cursor {
                    head: self.buffer.len_bytes(),
                    anchor: Some(0),
                    preferred_column: None,
                }];
                self.main_cursor_idx = 0;
            }
            Action::ClearSelection => {
                if self.cursors.len() > 1 {
                    // Reset to main cursor only
                    let mut main = self.cursors[self.main_cursor_idx].clone();
                    main.anchor = None;
                    self.cursors = vec![main];
                    self.main_cursor_idx = 0;
                } else {
                    for cursor in &mut self.cursors {
                        cursor.anchor = None;
                    }
                }
                self.find_query.clear();
                self.on_find_settings_changed();
                self.set_status_message("Cleared".to_string());
            }
            
            Action::Move(motion, direction) => self.move_cursors(motion, direction, false),
            Action::Select(motion, direction) => self.move_cursors(motion, direction, true),
            Action::BlockSelect(motion, direction) => self.block_select(motion, direction),
            Action::AddCursor(motion, direction) => self.add_cursor(motion, direction),
            Action::SelectNextOccurrence => self.select_next_occurrence(),
            Action::UndoLastCursor => {
                if self.cursors.len() > 1 {
                    self.cursors.pop();
                    if self.main_cursor_idx >= self.cursors.len() {
                        self.main_cursor_idx = self.cursors.len() - 1;
                    }
                }
            }
            
            Action::InsertChar(c) => self.insert_char(c),
            Action::InsertNewline => self.insert_char('\n'),
            Action::InsertTab => {
                let has_selection = self.cursors.iter().any(|c| c.anchor.is_some());
                if has_selection {
                    self.indent(true);
                } else {
                    self.insert_str("    ");
                }
            },
            Action::Delete(motion, direction) => self.delete(motion, direction),
            Action::DeleteTextObject(obj, scope) => self.delete_text_object(obj, scope),
            
            Action::SelectTextObject(obj, scope) => self.select_text_object(obj, scope),
            
            Action::FindChar(dir) => self.mode = EditorMode::WaitingForInput { context: InputContext::FindChar(dir) },
            Action::SelectToChar(dir) => self.mode = EditorMode::WaitingForInput { context: InputContext::SelectToChar(dir) },
            Action::Surround => self.mode = EditorMode::WaitingForInput { context: InputContext::Surround },
            
            Action::ForceIndent => self.indent(true),
            Action::ForceDedent | Action::Dedent => self.indent(false),
            
            Action::Repeat => {
                if let Some(last) = self.last_action.clone() {
                    self.perform_action(last);
                }
            }
            Action::Leap => self.mode = EditorMode::WaitingForInput { context: InputContext::LeapFirst },
            Action::LeapSelect => self.status_message = "Leap Select (Not Implemented)".to_string(),
            
            Action::OpenFind => {
                // Populate find_query from selection
                let cursor = &self.cursors[self.main_cursor_idx];
                if let Some(anchor) = cursor.anchor {
                    let start = anchor.min(cursor.head);
                    let end = anchor.max(cursor.head);
                    if start < end {
                        self.find_query = self.buffer.slice(start..end).to_string();
                        self.on_find_settings_changed();
                    }
                }
                self.on_find_settings_changed();
                self.find_start_cursor = Some(self.cursors[self.main_cursor_idx].clone());
                self.enter_prompt(PromptType::Find);
            }
            Action::OpenReplace => {
                // Populate find_query from selection
                let cursor = &self.cursors[self.main_cursor_idx];
                if let Some(anchor) = cursor.anchor {
                    let start = anchor.min(cursor.head);
                    let end = anchor.max(cursor.head);
                    if start < end {
                        self.find_query = self.buffer.slice(start..end).to_string();
                        self.on_find_settings_changed();
                    }
                }
                self.on_find_settings_changed();
                self.find_start_cursor = Some(self.cursors[self.main_cursor_idx].clone());
                self.enter_prompt(PromptType::FindForReplace);
            }
            Action::RepeatFind => self.find_next(false),
            Action::RepeatFindReverse => self.find_next(true),
            Action::ToggleFileExplorer => self.set_status_message("Toggle File Explorer (Not Implemented)".to_string()),
            Action::ToggleTerminal => self.set_status_message("Toggle Terminal (Not Implemented)".to_string()),

            Action::Debug(msg) => {
                if msg == "OpenReplacePrompt" {
                    // Switch to Replace input focus
                    // Save current input to find_query if we are coming from FindForReplace
                    if let EditorMode::Prompt { ref prompt_type, ref input, .. } = self.mode {
                        if *prompt_type == PromptType::FindForReplace {
                            self.find_query = input.clone();
                        }
                    }
                    
                    if let EditorMode::Prompt { ref mut prompt_type, ref mut input, ref mut cursor_idx, .. } = self.mode {
                        *prompt_type = PromptType::Replace;
                        *input = self.replace_query.clone();
                        *cursor_idx = input.len();
                    }
                } else if msg == "OpenFindInReplacePrompt" {
                    // Switch to Find input focus within Replace UI
                    // Save current input to replace_query if we are coming from Replace
                    if let EditorMode::Prompt { ref prompt_type, ref input, .. } = self.mode {
                        if *prompt_type == PromptType::Replace {
                            self.replace_query = input.clone();
                        }
                    }

                    if let EditorMode::Prompt { ref mut prompt_type, ref mut input, ref mut cursor_idx, .. } = self.mode {
                        *prompt_type = PromptType::FindForReplace;
                        *input = self.find_query.clone();
                        *cursor_idx = input.len();
                    }
                } else if msg == "ReplaceAll" {
                    // Update replace_query if currently in Replace mode
                    if let EditorMode::Prompt { ref prompt_type, ref input, .. } = self.mode {
                        if *prompt_type == PromptType::Replace {
                            self.replace_query = input.clone();
                        }
                    }
                    self.replace_all();
                } else if msg == "ReplaceCurrent" {
                    // Update replace_query if currently in Replace mode
                    if let EditorMode::Prompt { ref prompt_type, ref input, .. } = self.mode {
                        if *prompt_type == PromptType::Replace {
                            self.replace_query = input.clone();
                        }
                    }
                    self.replace_current();
                } else if msg == "Unknown command" {
                    self.set_status_message(msg);
                } else {
                    self.set_status_message(msg);
                }
            }
        }
    }

    // ... (Prompt methods omitted for brevity, will include them) ...
    fn enter_prompt(&mut self, prompt_type: PromptType) {
        let base_dir = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
        let input = match prompt_type {
            PromptType::SaveAs => {
                 if let Some(ref path) = self.file_path {
                     path.to_string_lossy().to_string()
                 } else {
                     String::new()
                 }
            },
            PromptType::Find => self.find_query.clone(),
            PromptType::Replace => self.replace_query.clone(),
            PromptType::FindForReplace => self.find_query.clone(),
            _ => String::new(),
        };
        let cursor_idx = input.len();
        
        let mut completion_options = Vec::new();
        if prompt_type == PromptType::Command {
            completion_options = vec![
                "Quit".to_string(),
                "Force Quit".to_string(),
                "Save".to_string(),
                "Save As".to_string(),
                "Open".to_string(),
                "Find".to_string(),
                "Replace".to_string(),
                "Undo".to_string(),
                "Redo".to_string(),
                "Copy".to_string(),
                "Cut".to_string(),
                "Paste".to_string(),
                "Select All".to_string(),
                "Clear Selection".to_string(),
                "Help".to_string(),
            ];
        }

        self.mode = EditorMode::Prompt {
            prompt_type,
            input,
            cursor_idx,
            completion_options,
            selected_option: 0,
            scroll_offset: 0,
            base_dir,
        };
        
        if let EditorMode::Prompt { prompt_type, .. } = &self.mode {
            if *prompt_type != PromptType::Command {
                self.update_prompt_completions();
            }
        }
    }

    fn update_prompt_completions(&mut self) {
        // Extract needed data first to avoid borrow checker conflicts
        let (input, prompt_type, base_dir) = if let EditorMode::Prompt { ref input, ref prompt_type, ref base_dir, .. } = self.mode {
            (input.clone(), prompt_type.clone(), base_dir.clone())
        } else {
            return;
        };

        if prompt_type == PromptType::Command {
            let all_commands = vec![
                "Quit", "Force Quit", "Save", "Save As", "Open", "Find", "Replace", 
                "Undo", "Redo", "Copy", "Cut", "Paste", "Select All", "Clear Selection", "Help"
            ];
            let options: Vec<String> = all_commands.into_iter()
                .filter(|cmd| cmd.to_lowercase().contains(&input.to_lowercase()))
                .map(|s| s.to_string())
                .collect();
            
            if let EditorMode::Prompt { completion_options, selected_option, scroll_offset, .. } = &mut self.mode {
                *completion_options = options;
                *selected_option = 0;
                *scroll_offset = 0;
            }
            return;
        }

        if prompt_type == PromptType::Find || prompt_type == PromptType::Replace || prompt_type == PromptType::FindForReplace {
            if let EditorMode::Prompt { completion_options, .. } = &mut self.mode {
                completion_options.clear();
            }
            return;
        }

        // File completion for Open/SaveAs
        let expanded_input = if input.starts_with("~") {
            if let Ok(home) = std::env::var("HOME") {
                input.replacen("~", &home, 1)
            } else { input.clone() }
        } else { input.clone() };
        
        let full_path = base_dir.join(&expanded_input);
        let (dir, filter) = if expanded_input.ends_with('/') || expanded_input.is_empty() {
            (full_path, String::new())
        } else {
            (full_path.parent().unwrap_or(&base_dir).to_path_buf(), full_path.file_name().unwrap_or_default().to_string_lossy().to_string())
        };

        let mut options = self.list_files(&dir);
        
        if !filter.is_empty() {
            options.retain(|name| name.to_lowercase().contains(&filter.to_lowercase()));
        }
        
        if let EditorMode::Prompt { completion_options, selected_option, scroll_offset, .. } = &mut self.mode {
            *completion_options = options;
            *selected_option = 0;
            *scroll_offset = 0;
        }
    }

    fn handle_prompt_action(&mut self, action: Action) {
        let mut mode = std::mem::replace(&mut self.mode, EditorMode::Normal);
        let mut pending_action: Option<Action> = None;
        
           if let EditorMode::Prompt { ref mut input, ref mut cursor_idx, ref mut selected_option, ref mut scroll_offset, ref mut completion_options, ref mut prompt_type, ref base_dir } = mode {
               let mut finished = false;
               let mut update_completions = false;

             match action {
                 Action::ClearSelection | Action::Quit | Action::PromptCancel => {
                     if matches!(*prompt_type, PromptType::Find | PromptType::FindForReplace | PromptType::Replace) {
                         self.close_find_prompt(true);
                         self.set_status_message("Find cancelled".to_string());
                     } else {
                         self.set_status_message("Cancelled".to_string());
                     }
                     self.status_timer = 120;
                     finished = true;
                 }
                 Action::PromptExit => {
                     if matches!(*prompt_type, PromptType::Find | PromptType::FindForReplace | PromptType::Replace) {
                         self.close_find_prompt(false);
                         self.set_status_message("Find closed".to_string());
                     } else {
                         self.set_status_message("Closed".to_string());
                     }
                     self.status_timer = 120;
                     finished = true;
                 }
                 Action::InsertChar(c) => {
                     input.insert(*cursor_idx, c);
                     *cursor_idx += c.len_utf8();
                     update_completions = true;
                 }
                 Action::Delete(Motion::Char, Direction::Backward) => {
                     if *cursor_idx > 0 {
                         input.remove(*cursor_idx - 1);
                         *cursor_idx -= 1;
                         update_completions = true;
                     }
                 }
                 Action::Move(Motion::Line, Direction::Down) => {
                     if *selected_option < completion_options.len().saturating_sub(1) {
                         *selected_option += 1;
                         if *selected_option >= *scroll_offset + 10 {
                             *scroll_offset = *selected_option + 1 - 10;
                         }
                     }
                 }
                 Action::Move(Motion::Line, Direction::Up) => {
                     if *selected_option > 0 {
                         *selected_option -= 1;
                         if *selected_option < *scroll_offset {
                             *scroll_offset = *selected_option;
                         }
                     }
                 }
                 Action::InsertTab => {
                     match *prompt_type {
                         PromptType::FindForReplace => {
                             self.find_query = input.clone();
                             self.on_find_settings_changed();
                             *prompt_type = PromptType::Replace;
                             *input = self.replace_query.clone();
                             *cursor_idx = input.len();
                         }
                         PromptType::Replace => {
                             self.replace_query = input.clone();
                             *prompt_type = PromptType::FindForReplace;
                             *input = self.find_query.clone();
                             *cursor_idx = input.len();
                         }
                         _ => {}
                     }
                 }
                 Action::InsertNewline => {
                     if *prompt_type == PromptType::Find {
                         self.find_query = input.clone();
                         self.on_find_settings_changed();
                         self.find_next(false);
                         // finished = true; // Keep open
                     } else if *prompt_type == PromptType::FindForReplace {
                         self.find_query = input.clone();
                         self.on_find_settings_changed();
                         self.find_next(false);
                         // finished = true; // Keep open
                     } else if *prompt_type == PromptType::Replace {
                         self.replace_query = input.clone();
                         self.replace_current();
                     } else if *prompt_type == PromptType::Command {
                         if !completion_options.is_empty() {
                             let command = &completion_options[*selected_option];
                             finished = true;
                             pending_action = Some(match command.as_str() {
                                 "Quit" => Action::Quit,
                                 "Force Quit" => Action::ForceQuit,
                                 "Save" => Action::Save,
                                 "Save As" => Action::SaveAs,
                                 "Open" => Action::Open,
                                 "Find" => Action::OpenFind,
                                 "Replace" => Action::OpenReplace,
                                 "Undo" => Action::Undo,
                                 "Redo" => Action::Redo,
                                 "Copy" => Action::Copy,
                                 "Cut" => Action::Cut,
                                 "Paste" => Action::Paste,
                                 "Select All" => Action::SelectAll,
                                 "Clear Selection" => Action::ClearSelection,
                                 "Help" => Action::Help,
                                 _ => Action::Debug("Unknown command".to_string()),
                             });
                         }
                     } else if !completion_options.is_empty() {
                         let selected_str = &completion_options[*selected_option];
                         let last_slash = input.rfind('/');
                         let prefix = if let Some(idx) = last_slash { &input[..=idx] } else { "" };
                         let new_suffix = selected_str;
                         let new_input = format!("{}{}", prefix, new_suffix);
                         
                         if new_suffix.ends_with('/') || new_suffix == "../" {
                             *input = new_input;
                             *cursor_idx = input.len();
                             update_completions = true;
                         } else {
                             finished = true;
                             // Expand ~ before joining
                             let expanded_input = if new_input.starts_with("~") {
                                 if let Ok(home) = std::env::var("HOME") {
                                     new_input.replacen("~", &home, 1)
                                 } else { new_input }
                             } else { new_input };
                             let path = base_dir.join(&expanded_input);
                             self.finish_prompt(prompt_type, path);
                         }
                     } else {
                         finished = true;
                         if !input.is_empty() {
                             let expanded_input = if input.starts_with("~") {
                                 if let Ok(home) = std::env::var("HOME") {
                                     input.replacen("~", &home, 1)
                                 } else { input.clone() }
                             } else { input.clone() };
                             let path = base_dir.join(&expanded_input);
                             self.finish_prompt(prompt_type, path);
                         }
                     }
                 }
                 Action::RepeatFind => {
                     self.find_next(false);
                 }
                 Action::RepeatFindReverse => {
                     self.find_next(true);
                 }
                 Action::Debug(msg) => match msg.as_str() {
                    "OpenReplacePrompt" => {
                        // Switch to Replace input focus
                        self.find_query = input.clone();
                        self.on_find_settings_changed();
                        *prompt_type = PromptType::Replace;
                        *input = self.replace_query.clone();
                        *cursor_idx = input.len();
                    }
                    "OpenFindInReplacePrompt" => {
                        // Switch to Find input focus within Replace UI
                        self.replace_query = input.clone();
                        *prompt_type = PromptType::FindForReplace;
                        *input = self.find_query.clone();
                        *cursor_idx = input.len();
                    }
                    "ReplaceAll" => {
                        if *prompt_type == PromptType::Replace {
                            self.replace_query = input.clone();
                        } else if *prompt_type == PromptType::FindForReplace {
                            self.find_query = input.clone();
                        }
                        self.replace_all();
                    }
                    "ReplaceCurrent" => {
                        if *prompt_type == PromptType::Replace {
                            self.replace_query = input.clone();
                        }
                        self.replace_current();
                    }
                    "Unknown command" => self.set_status_message(msg),
                    _ => self.set_status_message(msg),
                 }
                 _ => {}
             }
             
             if !finished {
                 if update_completions {
                     match *prompt_type {
                         PromptType::Find | PromptType::FindForReplace => {
                             self.find_query = input.clone();
                             self.on_find_settings_changed();
                             if let Some(start) = &self.find_start_cursor {
                                 self.cursors = vec![start.clone()];
                                 self.main_cursor_idx = 0;
                             }
                             self.find_next(false);
                         }
                         PromptType::Replace => {
                             self.replace_query = input.clone();
                         }
                         _ => {}
                     }
                 }
                 self.mode = mode;
                 if update_completions {
                     self.update_prompt_completions();
                 }
             }
        }
        
        if let Some(action) = pending_action {
            self.handle_action(action);
        }
    }

    fn finish_prompt(&mut self, prompt_type: &PromptType, path: std::path::PathBuf) {
        match prompt_type {
             PromptType::SaveAs => {
                 self.file_path = Some(path);
                     self.configure_language_from_path();
                 if let Err(e) = self.save() {
                     self.status_message = format!("Error saving: {}", e);
                 } else {
                     self.status_message = "Saved!".to_string();
                     self.modified = false;
                         self.update_tree();
                 }
             }
             PromptType::Open => {
                 if self.modified {
                      self.status_message = "Unsaved changes! Press C-q (or C-o) again to override or C-s to save".to_string();
                      self.status_timer = 300; // Show for ~5 seconds
                      self.pending_open_path = Some(path);
                 } else {
                     if let Err(e) = self.open(path) {
                         self.status_message = format!("Error opening: {}", e);
                     } else {
                         self.status_message = "Opened!".to_string();
                     }
                 }
             }
             _ => {}
         }
    }

    fn list_files(&self, dir: &std::path::Path) -> Vec<String> {
        let mut files = Vec::new();
        let mut dirs = Vec::new();
        if dir.parent().is_some() { dirs.push("../".to_string()); }
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                if let Ok(name) = entry.file_name().into_string() {
                    if let Ok(file_type) = entry.file_type() {
                        if file_type.is_dir() { dirs.push(format!("{}/", name)); } else { files.push(name); }
                    }
                }
            }
        }
        let has_parent = !dirs.is_empty() && dirs[0] == "../";
        if has_parent {
            let mut sub_dirs = dirs.split_off(1);
            sub_dirs.sort();
            dirs.extend(sub_dirs);
        } else { dirs.sort(); }
        files.sort();
        dirs.extend(files);
        dirs
    }

    fn open(&mut self, path: std::path::PathBuf) -> anyhow::Result<()> {
        let content = std::fs::read_to_string(&path)?;
        self.buffer = Rope::from_str(&content);
        self.file_path = Some(path);
        self.configure_language_from_path();
        self.cursors = vec![Cursor::new(0)];
        self.main_cursor_idx = 0;
        self.modified = false;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.update_tree();
        Ok(())
    }

    fn save(&mut self) -> anyhow::Result<()> {
        if let Some(ref path) = self.file_path {
            let content = self.buffer.to_string();
            std::fs::write(path, content)?;
            Ok(())
        } else {
            Err(anyhow::anyhow!("No file path specified"))
        }
    }

    fn move_cursors(&mut self, motion: Motion, direction: Direction, select: bool) {
        let buffer = &self.buffer;
        for cursor in &mut self.cursors {
            if select && cursor.anchor.is_none() {
                cursor.anchor = Some(cursor.head);
            } else if !select {
                cursor.anchor = None;
            }
            
            cursor.head = Self::move_position(buffer, cursor.head, motion, direction, &mut cursor.preferred_column);
        }
        self.merge_cursors();
    }

    fn move_position(buffer: &Rope, pos: usize, motion: Motion, direction: Direction, preferred_col: &mut Option<usize>) -> usize {
        match (motion, direction) {
            (Motion::Char, Direction::Left) => {
                *preferred_col = None;
                if pos > 0 { 
                    let char_idx = buffer.byte_to_char(pos);
                    if char_idx > 0 {
                        let prev_char_idx = char_idx - 1;
                        buffer.char_to_byte(prev_char_idx)
                    } else { 0 }
                } else { pos }
            }
            (Motion::Char, Direction::Right) => {
                *preferred_col = None;
                if pos < buffer.len_bytes() { 
                    let char_idx = buffer.byte_to_char(pos);
                    if char_idx < buffer.len_chars() {
                        let next_char_idx = char_idx + 1;
                        buffer.char_to_byte(next_char_idx)
                    } else { pos }
                } else { pos }
            }
            (Motion::Line, Direction::Up) => {
                let line_idx = buffer.byte_to_line(pos);
                if line_idx > 0 {
                    let current_col = pos - buffer.line_to_byte(line_idx);
                    let target_col = preferred_col.get_or_insert(current_col);
                    let prev_line_start = buffer.line_to_byte(line_idx - 1);
                    let prev_line_len = buffer.line(line_idx - 1).len_bytes();
                    let new_col = (*target_col).min(prev_line_len.saturating_sub(1));
                    prev_line_start + new_col
                } else { pos }
            }
            (Motion::Line, Direction::Down) => {
                let line_idx = buffer.byte_to_line(pos);
                if line_idx < buffer.len_lines() - 1 {
                    let current_col = pos - buffer.line_to_byte(line_idx);
                    let target_col = preferred_col.get_or_insert(current_col);
                    let next_line_start = buffer.line_to_byte(line_idx + 1);
                    let next_line_len = buffer.line(line_idx + 1).len_bytes();
                    let new_col = (*target_col).min(next_line_len.saturating_sub(1));
                    next_line_start + new_col
                } else { pos }
            }
            (Motion::Line, Direction::Backward) => { // Home
                *preferred_col = None;
                let line_idx = buffer.byte_to_line(pos);
                let line_start = buffer.line_to_byte(line_idx);
                
                // Smart Home: If not at text start, go to text start. If at text start, go to line start.
                let line = buffer.line(line_idx);
                let mut text_start_offset = 0;
                for (i, c) in line.chars().enumerate() {
                    if !c.is_whitespace() {
                        text_start_offset = i;
                        break;
                    }
                    text_start_offset = i + 1;
                }
                // Adjust for byte offset
                let mut byte_offset = 0;
                for (i, c) in line.chars().enumerate() {
                    if i == text_start_offset { break; }
                    byte_offset += c.len_utf8();
                }
                
                let text_start = line_start + byte_offset;
                
                if pos == text_start {
                    line_start
                } else {
                    text_start
                }
            }
            (Motion::Line, Direction::Forward) => { // End
                *preferred_col = None;
                let line_idx = buffer.byte_to_line(pos);
                let line_end = buffer.line_to_byte(line_idx + 1);
                line_end.saturating_sub(1)
            }
            (Motion::Page, Direction::Backward) => { // PageUp
                let line_idx = buffer.byte_to_line(pos);
                let target_line = line_idx.saturating_sub(20); // Approx page size
                let target_line_start = buffer.line_to_byte(target_line);
                let current_col = pos - buffer.line_to_byte(line_idx);
                let target_line_len = buffer.line(target_line).len_bytes();
                let new_col = current_col.min(target_line_len.saturating_sub(1));
                target_line_start + new_col
            }
            (Motion::Page, Direction::Forward) => { // PageDown
                let line_idx = buffer.byte_to_line(pos);
                let target_line = (line_idx + 20).min(buffer.len_lines().saturating_sub(1));
                let target_line_start = buffer.line_to_byte(target_line);
                let current_col = pos - buffer.line_to_byte(line_idx);
                let target_line_len = buffer.line(target_line).len_bytes();
                let new_col = current_col.min(target_line_len.saturating_sub(1));
                target_line_start + new_col
            }
            (Motion::File, Direction::Backward) => 0,
            (Motion::File, Direction::Forward) => buffer.len_bytes(),
            
            (Motion::Word, Direction::Right) => {
                *preferred_col = None;
                let len = buffer.len_bytes();
                if pos >= len { return pos; }
                
                let get_cat = |p: usize| -> u8 {
                    if p >= len { return 0; }
                    let c = buffer.char(buffer.byte_to_char(p));
                    if c.is_whitespace() { 0 }
                    else if c.is_alphanumeric() || c == '_' { 2 }
                    else { 1 }
                };
                
                let mut curr = pos;
                let start_cat = get_cat(curr);
                
                if start_cat == 0 {
                    while curr < len && get_cat(curr) == 0 {
                        let c = buffer.char(buffer.byte_to_char(curr));
                        curr += c.len_utf8();
                    }
                } else {
                    while curr < len && get_cat(curr) == start_cat {
                        let c = buffer.char(buffer.byte_to_char(curr));
                        curr += c.len_utf8();
                    }
                    while curr < len && get_cat(curr) == 0 {
                        let c = buffer.char(buffer.byte_to_char(curr));
                        curr += c.len_utf8();
                    }
                }
                curr
            }
            (Motion::Word, Direction::Left) => {
                *preferred_col = None;
                if pos == 0 { return 0; }
                
                let get_cat = |p: usize| -> u8 {
                    let c = buffer.char(buffer.byte_to_char(p));
                    if c.is_whitespace() { 0 }
                    else if c.is_alphanumeric() || c == '_' { 2 }
                    else { 1 }
                };
                
                let mut curr = pos;
                while curr > 0 {
                    let prev_char_idx = buffer.byte_to_char(curr) - 1;
                    let prev_byte_idx = buffer.char_to_byte(prev_char_idx);
                    if get_cat(prev_byte_idx) == 0 {
                        curr = prev_byte_idx;
                    } else {
                        break;
                    }
                }
                
                if curr == 0 { return 0; }
                
                let prev_char_idx = buffer.byte_to_char(curr) - 1;
                let prev_byte_idx = buffer.char_to_byte(prev_char_idx);
                let cat = get_cat(prev_byte_idx);
                
                while curr > 0 {
                    let prev_char_idx = buffer.byte_to_char(curr) - 1;
                    let prev_byte_idx = buffer.char_to_byte(prev_char_idx);
                    if get_cat(prev_byte_idx) == cat {
                        curr = prev_byte_idx;
                    } else {
                        break;
                    }
                }
                curr
            }
            
            (Motion::Paragraph, Direction::Down) => {
                let start_line = buffer.byte_to_line(pos);
                let mut curr_line = start_line + 1;
                while curr_line < buffer.len_lines() {
                    let line = buffer.line(curr_line);
                    if line.chars().all(|c| c.is_whitespace()) {
                         return buffer.line_to_byte(curr_line);
                    }
                    curr_line += 1;
                }
                buffer.len_bytes()
            }
            (Motion::Paragraph, Direction::Up) => {
                let start_line = buffer.byte_to_line(pos);
                if start_line == 0 { return 0; }
                let mut curr_line = start_line - 1;
                while curr_line > 0 {
                    let line = buffer.line(curr_line);
                    if line.chars().all(|c| c.is_whitespace()) {
                        return buffer.line_to_byte(curr_line);
                    }
                    curr_line -= 1;
                }
                0
            }
            
            _ => pos, 
        }
    }

    fn insert_char(&mut self, c: char) {
        self.prepare_snapshot(SnapshotKind::InsertChar);
        
        // Sort cursors ascending to handle offsets correctly
        self.cursors.sort_by_key(|c| c.head);
        let mut accumulated_offset: isize = 0;
        
        for cursor in &mut self.cursors {
            // Apply accumulated offset
            cursor.head = (cursor.head as isize + accumulated_offset) as usize;
            if let Some(anchor) = cursor.anchor {
                cursor.anchor = Some((anchor as isize + accumulated_offset) as usize);
            }
            
            // Now perform action
            let mut local_offset: isize = 0;
            
            if let Some(anchor) = cursor.anchor {
                let start = anchor.min(cursor.head);
                let end = anchor.max(cursor.head);
                if start < end {
                    self.buffer.remove(start..end);
                    local_offset -= (end - start) as isize;
                    cursor.head = start;
                }
                cursor.anchor = None;
            }
            
            if c == '\n' {
                // Auto-indent
                let line_idx = self.buffer.byte_to_line(cursor.head);
                let line = self.buffer.line(line_idx);
                let indent: String = line.chars().take_while(|c| c.is_whitespace() && *c != '\n').collect();
                
                self.buffer.insert_char(cursor.head, '\n');
                local_offset += 1;
                cursor.head += 1;
                
                if !indent.is_empty() {
                    self.buffer.insert(cursor.head, &indent);
                    local_offset += indent.len() as isize;
                    cursor.head += indent.len();
                }
            } else {
                self.buffer.insert_char(cursor.head, c);
                local_offset += c.len_utf8() as isize;
                cursor.head += c.len_utf8();
            }
            
            accumulated_offset += local_offset;
        }
        
        self.modified = true;
        self.mark_tree_dirty();
        self.merge_cursors();
    }

    fn insert_str(&mut self, s: &str) {
        self.prepare_snapshot(SnapshotKind::InsertStr);
        self.cursors.sort_by_key(|c| c.head);
        let mut accumulated_offset: isize = 0;
        
        for cursor in &mut self.cursors {
            cursor.head = (cursor.head as isize + accumulated_offset) as usize;
            if let Some(anchor) = cursor.anchor {
                cursor.anchor = Some((anchor as isize + accumulated_offset) as usize);
            }
            
            let mut local_offset: isize = 0;
            
            if let Some(anchor) = cursor.anchor {
                let start = anchor.min(cursor.head);
                let end = anchor.max(cursor.head);
                if start < end {
                    self.buffer.remove(start..end);
                    local_offset -= (end - start) as isize;
                    cursor.head = start;
                }
                cursor.anchor = None;
            }
            self.buffer.insert(cursor.head, s);
            local_offset += s.len() as isize;
            cursor.head += s.len();
            
            accumulated_offset += local_offset;
        }
        self.modified = true;
        self.mark_tree_dirty();
        self.merge_cursors();
    }

    fn delete(&mut self, motion: Motion, direction: Direction) {
        self.prepare_snapshot(SnapshotKind::Delete);
        self.cursors.sort_by_key(|c| c.head);
        let mut accumulated_offset: isize = 0;
        
        for cursor in &mut self.cursors {
            cursor.head = (cursor.head as isize + accumulated_offset) as usize;
            if let Some(anchor) = cursor.anchor {
                cursor.anchor = Some((anchor as isize + accumulated_offset) as usize);
            }
            
            let mut local_offset: isize = 0;
            
            if let Some(anchor) = cursor.anchor {
                let start = anchor.min(cursor.head);
                let end = anchor.max(cursor.head);
                if start < end {
                    self.buffer.remove(start..end);
                    local_offset -= (end - start) as isize;
                    cursor.head = start;
                    cursor.anchor = None;
                    accumulated_offset += local_offset;
                    continue;
                }
                cursor.anchor = None;
            }
            
            // No selection, delete based on motion
            match (motion, direction) {
                (Motion::Char, Direction::Backward) => {
                    if cursor.head > 0 {
                        self.buffer.remove(cursor.head - 1..cursor.head);
                        cursor.head -= 1;
                        local_offset -= 1;
                    }
                }
                (Motion::Char, Direction::Forward) => {
                    if cursor.head < self.buffer.len_bytes() {
                        self.buffer.remove(cursor.head..cursor.head + 1);
                        local_offset -= 1;
                    }
                }
                (Motion::Word, Direction::Backward) => {
                    let mut curr = cursor.head;
                    if curr == 0 { continue; }
                    
                    let prev_char_idx = self.buffer.byte_to_char(curr) - 1;
                    let prev_char = self.buffer.char(prev_char_idx);
                    
                    let new_head = if prev_char.is_whitespace() {
                        // Delete whitespace only
                        while curr > 0 {
                            let p_idx = self.buffer.byte_to_char(curr) - 1;
                            let p = self.buffer.char(p_idx);
                            if !p.is_whitespace() { break; }
                            curr = self.buffer.char_to_byte(p_idx);
                        }
                        curr
                    } else {
                        // Delete word (alphanumeric or other)
                        let cat = if prev_char.is_alphanumeric() || prev_char == '_' { 2 } else { 1 };
                        while curr > 0 {
                            let p_idx = self.buffer.byte_to_char(curr) - 1;
                            let p = self.buffer.char(p_idx);
                            let p_cat = if p.is_whitespace() { 0 } else if p.is_alphanumeric() || p == '_' { 2 } else { 1 };
                            if p_cat != cat { break; }
                            curr = self.buffer.char_to_byte(p_idx);
                        }
                        curr
                    };
                    
                    if new_head < cursor.head {
                        self.buffer.remove(new_head..cursor.head);
                        local_offset -= (cursor.head - new_head) as isize;
                        cursor.head = new_head;
                    }
                }
                (Motion::Word, Direction::Forward) => {
                     let mut curr = cursor.head;
                     let len = self.buffer.len_bytes();
                     if curr >= len { continue; }
                     
                     let char_idx = self.buffer.byte_to_char(curr);
                     let c = self.buffer.char(char_idx);
                     
                     let new_head = if c.is_whitespace() {
                         // Delete whitespace
                         while curr < len {
                             let c_idx = self.buffer.byte_to_char(curr);
                             let ch = self.buffer.char(c_idx);
                             if !ch.is_whitespace() { break; }
                             curr += ch.len_utf8();
                         }
                         curr
                     } else {
                         // Delete word
                         let cat = if c.is_alphanumeric() || c == '_' { 2 } else { 1 };
                         while curr < len {
                             let c_idx = self.buffer.byte_to_char(curr);
                             let ch = self.buffer.char(c_idx);
                             let ch_cat = if ch.is_whitespace() { 0 } else if ch.is_alphanumeric() || ch == '_' { 2 } else { 1 };
                             if ch_cat != cat { break; }
                             curr += ch.len_utf8();
                         }
                         curr
                     };
                     
                     if new_head > cursor.head {
                         self.buffer.remove(cursor.head..new_head);
                         local_offset -= (new_head - cursor.head) as isize;
                     }
                }
                _ => {} 
            }
            accumulated_offset += local_offset;
        }
        self.modified = true;
        self.mark_tree_dirty();
        self.merge_cursors();
    }

    fn merge_cursors(&mut self) {
        // Simple merge: if cursors overlap or are identical, merge them.
        // For now, just remove duplicates.
        self.cursors.sort_by_key(|c| c.head);
        self.cursors.dedup_by(|a, b| a.head == b.head && a.anchor == b.anchor);
        if self.main_cursor_idx >= self.cursors.len() {
            self.main_cursor_idx = 0;
        }
    }

    fn snapshot(&mut self) {
        self.undo_stack.push((self.buffer.clone(), self.cursors.clone()));
        self.redo_stack.clear();
    }

    fn undo(&mut self) {
        if let Some((prev_buffer, prev_cursors)) = self.undo_stack.pop() {
            self.redo_stack.push((self.buffer.clone(), self.cursors.clone()));
            self.buffer = prev_buffer;
            self.cursors = prev_cursors;
            self.modified = true;
            self.update_tree();
        }
    }

    fn redo(&mut self) {
        if let Some((next_buffer, next_cursors)) = self.redo_stack.pop() {
            self.undo_stack.push((self.buffer.clone(), self.cursors.clone()));
            self.buffer = next_buffer;
            self.cursors = next_cursors;
            self.modified = true;
            self.update_tree();
        }
    }

    fn copy(&mut self) {
        // Copy from main cursor
        let cursor = &self.cursors[self.main_cursor_idx];
        if let Some(anchor) = cursor.anchor {
            let start = anchor.min(cursor.head);
            let end = anchor.max(cursor.head);
            if start < end {
                let text = self.buffer.slice(start..end).to_string();
                self.internal_clipboard = text.clone();
                if let Some(cb) = &mut self.clipboard {
                    let _ = cb.set_text(text);
                }
                self.status_message = "Copied!".to_string();
            }
        }
    }

    fn cut(&mut self) {
        self.copy();
        self.delete(Motion::Char, Direction::Backward); // Delete selection
    }

    fn paste(&mut self) {
        let text = if let Some(cb) = &mut self.clipboard {
            cb.get_text().unwrap_or(self.internal_clipboard.clone())
        } else {
            self.internal_clipboard.clone()
        };

        if !text.is_empty() {
            self.prepare_snapshot(SnapshotKind::Replace);
            self.cursors.sort_by_key(|c| std::cmp::Reverse(c.head));
            for cursor in &mut self.cursors {
                if let Some(anchor) = cursor.anchor {
                    let start = anchor.min(cursor.head);
                    let end = anchor.max(cursor.head);
                    self.buffer.remove(start..end);
                    cursor.head = start;
                    cursor.anchor = None;
                }
                self.buffer.insert(cursor.head, &text);
                cursor.head += text.len();
            }
            self.modified = true;
            self.mark_tree_dirty();
            self.merge_cursors();
        }
    }

    fn update_tree(&mut self) {
        if !self.parser_ready {
            self.tree_dirty = false;
            return;
        }
        let tree = parse_rope(&mut self.parser, &self.buffer, self.tree.as_ref());
        self.tree = tree;
        self.find_matches_dirty = true;
        self.tree_dirty = false;
        self.last_tree_update = Instant::now();
    }

    // Stubs for new actions
    fn block_select(&mut self, motion: Motion, direction: Direction) {
        match (motion, direction) {
            (Motion::Char, Direction::Right) | (Motion::Char, Direction::Left) | 
            (Motion::Word, Direction::Right) | (Motion::Word, Direction::Left) => {
                 // Expand block horizontally
                 for cursor in &mut self.cursors {
                     if cursor.anchor.is_none() {
                         cursor.anchor = Some(cursor.head);
                     }
                     cursor.head = Self::move_position(&self.buffer, cursor.head, motion, direction, &mut cursor.preferred_column);
                 }
                 self.merge_cursors();
            }
            (Motion::Line, Direction::Up) | (Motion::Line, Direction::Down) => {
                // Vertical block select -> Add cursor
                self.add_cursor(motion, direction);
            }
            (Motion::Paragraph, Direction::Down) => {
                // Add cursors to all lines in paragraph
                let main_cursor = self.cursors[self.main_cursor_idx].clone();
                let start_line = self.buffer.byte_to_line(main_cursor.head);
                let mut curr_line = start_line + 1;
                
                while curr_line < self.buffer.len_lines() {
                    let line = self.buffer.line(curr_line);
                    if line.chars().all(|c| c.is_whitespace()) { break; }
                    
                    // Add cursor at same column
                    let mut new_cursor = main_cursor.clone();
                    // Calculate target pos
                    let current_col = main_cursor.head - self.buffer.line_to_byte(start_line);
                    let target_line_start = self.buffer.line_to_byte(curr_line);
                    let target_line_len = line.len_bytes();
                    let new_col = current_col.min(target_line_len.saturating_sub(1));
                    new_cursor.head = target_line_start + new_col;
                    new_cursor.preferred_column = Some(current_col);
                    
                    self.cursors.push(new_cursor);
                    curr_line += 1;
                }
                self.main_cursor_idx = self.cursors.len() - 1;
            }
            (Motion::Paragraph, Direction::Up) => {
                 // Add cursors up
                let main_cursor = self.cursors[self.main_cursor_idx].clone();
                let start_line = self.buffer.byte_to_line(main_cursor.head);
                if start_line == 0 { return; }
                let mut curr_line = start_line - 1;
                
                while curr_line > 0 {
                    let line = self.buffer.line(curr_line);
                    if line.chars().all(|c| c.is_whitespace()) { break; }
                    
                    let mut new_cursor = main_cursor.clone();
                    let current_col = main_cursor.head - self.buffer.line_to_byte(start_line);
                    let target_line_start = self.buffer.line_to_byte(curr_line);
                    let target_line_len = line.len_bytes();
                    let new_col = current_col.min(target_line_len.saturating_sub(1));
                    new_cursor.head = target_line_start + new_col;
                    new_cursor.preferred_column = Some(current_col);
                    
                    self.cursors.push(new_cursor);
                    curr_line -= 1;
                }
                self.main_cursor_idx = self.cursors.len() - 1;
            }
            _ => {
                self.status_message = "Block Select (Not Implemented)".to_string();
            }
        }
    }

    fn add_cursor(&mut self, motion: Motion, direction: Direction) {
        // Add cursor above/below main cursor
        let main_cursor = self.cursors[self.main_cursor_idx].clone();
        let mut new_cursor = main_cursor.clone();
        
        match motion {
            Motion::Line => {
                // Same column
                new_cursor.head = Self::move_position(&self.buffer, new_cursor.head, Motion::Line, direction, &mut new_cursor.preferred_column);
            }
            Motion::Word => {
                // Snap to word start
                // First move line up/down
                let line_idx = self.buffer.byte_to_line(new_cursor.head);
                let target_line_idx = match direction {
                    Direction::Up => if line_idx > 0 { line_idx - 1 } else { line_idx },
                    Direction::Down => if line_idx < self.buffer.len_lines() - 1 { line_idx + 1 } else { line_idx },
                    _ => line_idx,
                };
                
                if target_line_idx != line_idx {
                    // Find word start on target line closest to current column?
                    // Or just first word?
                    // "Snaps to Word Start on prev line"
                    // Usually means finding the word start that is vertically aligned or closest.
                    // Let's just use move_position logic but reset preferred column?
                    // Actually, let's try to find a word start near the current column.
                    let target_line_start = self.buffer.line_to_byte(target_line_idx);
                    
                    // Now find word start backward from there?
                    // Or just use the position?
                    // Let's use move_position(Line) then move to Word Start?
                    let pos = Self::move_position(&self.buffer, new_cursor.head, Motion::Line, direction, &mut new_cursor.preferred_column);
                    
                    // Now snap to word start
                    // Check if we are at word start. If not, move backward to word start.
                    let mut curr = pos;
                    while curr > target_line_start {
                        let prev_char_idx = self.buffer.byte_to_char(curr) - 1;
                        let prev = self.buffer.char(prev_char_idx);
                        if !prev.is_alphanumeric() && prev != '_' { break; }
                        curr = self.buffer.char_to_byte(prev_char_idx);
                    }
                    new_cursor.head = curr;
                    new_cursor.preferred_column = None;
                }
            }
            _ => {}
        }

        if new_cursor.head != main_cursor.head {
            self.cursors.push(new_cursor);
            self.main_cursor_idx = self.cursors.len() - 1;
        }
    }

    fn select_next_occurrence(&mut self) {
        // If no selection, select word under main cursor
        let main_cursor = self.cursors[self.main_cursor_idx].clone();
        let (start, end) = if let Some(anchor) = main_cursor.anchor {
            (anchor.min(main_cursor.head), anchor.max(main_cursor.head))
        } else {
            // Select word under cursor
            let mut start = main_cursor.head;
            let mut end = main_cursor.head;
            // Expand start
            while start > 0 {
                let prev = self.buffer.char(self.buffer.byte_to_char(start) - 1);
                if !prev.is_alphanumeric() && prev != '_' { break; }
                start -= prev.len_utf8();
            }
            // Expand end
            while end < self.buffer.len_bytes() {
                let next = self.buffer.char(self.buffer.byte_to_char(end));
                if !next.is_alphanumeric() && next != '_' { break; }
                end += next.len_utf8();
            }
            
            if start < end {
                self.cursors[self.main_cursor_idx].anchor = Some(start);
                self.cursors[self.main_cursor_idx].head = end;
                return; // Just selected the word, don't find next yet
            } else {
                return; // Nothing to select
            }
        };
        
        let search_str = self.buffer.slice(start..end).to_string();
        if search_str.is_empty() { return; }
        
        // Find next occurrence after the last cursor
        let last_cursor = self.cursors.last().unwrap();
        let search_start = last_cursor.head.max(last_cursor.anchor.unwrap_or(last_cursor.head));
        
        let remaining = self.buffer.slice(search_start..);
        // Simple string search (ropey doesn't have find, convert to string or iterator)
        // For efficiency, maybe just search chunk by chunk or convert reasonable amount
        // For now, convert to string (might be slow for huge files)
        // TODO: Optimize search
        let remaining_str = remaining.to_string();
        
        if let Some(idx) = remaining_str.find(&search_str) {
            let match_start = search_start + idx;
            let match_end = match_start + search_str.len();
            
            let new_cursor = Cursor {
                head: match_end,
                anchor: Some(match_start),
                preferred_column: None,
            };
            self.cursors.push(new_cursor);
            self.main_cursor_idx = self.cursors.len() - 1;
        }
    }

    fn get_text_object_range(&self, pos: usize, obj: TextObject, scope: SelectionScope) -> (usize, usize) {
        match obj {
            TextObject::Word => {
                // Simple word selection
                let mut start = pos;
                let mut end = pos;
                // Expand start
                while start > 0 {
                    let prev_char_idx = self.buffer.byte_to_char(start) - 1;
                    let prev = self.buffer.char(prev_char_idx);
                    if !prev.is_alphanumeric() && prev != '_' { break; }
                    start = self.buffer.char_to_byte(prev_char_idx);
                }
                // Expand end
                while end < self.buffer.len_bytes() {
                    let next = self.buffer.char(self.buffer.byte_to_char(end));
                    if !next.is_alphanumeric() && next != '_' { break; }
                    end += next.len_utf8();
                }
                
                if scope == SelectionScope::Around {
                    // Include trailing whitespace
                    while end < self.buffer.len_bytes() {
                        let next = self.buffer.char(self.buffer.byte_to_char(end));
                        if !next.is_whitespace() || next == '\n' { break; }
                        end += next.len_utf8();
                    }
                }
                (start, end)
            }
            TextObject::Line => {
                let line_idx = self.buffer.byte_to_line(pos);
                let start = self.buffer.line_to_byte(line_idx);
                let mut end = self.buffer.line_to_byte(line_idx + 1);
                if scope == SelectionScope::Inner {
                    // Exclude newline
                    if end > start {
                        let last_char = self.buffer.char(self.buffer.byte_to_char(end - 1));
                        if last_char == '\n' {
                            end -= 1;
                        }
                    }
                    // Trim leading whitespace
                    let line = self.buffer.slice(start..end);
                    let line_str = line.to_string();
                    let leading_ws = line_str.chars().take_while(|c| c.is_whitespace()).count();
                    let new_start = start + line_str.chars().take(leading_ws).map(|c| c.len_utf8()).sum::<usize>();

                    let trailing_ws = line_str.chars().rev().take_while(|c| c.is_whitespace()).count();
                    let new_end = end - line_str.chars().rev().take(trailing_ws).map(|c| c.len_utf8()).sum::<usize>();
                    
                    if new_start < new_end {
                        (new_start, new_end)
                    } else {
                        (start, end) // Fallback
                    }
                } else {
                    (start, end)
                }
            }
            TextObject::IndentBlock => {
                // Find block with same or higher indent
                let line_idx = self.buffer.byte_to_line(pos);
                let get_indent = |idx: usize| -> usize {
                    let line = self.buffer.line(idx);
                    line.chars().take_while(|c| c.is_whitespace() && *c != '\n').count()
                };
                
                let base_indent = get_indent(line_idx);
                let mut start_line = line_idx;
                let mut end_line = line_idx;
                
                // Search up
                while start_line > 0 {
                    let prev_line = start_line - 1;
                    let line = self.buffer.line(prev_line);
                    if line.len_chars() == 1 && line.char(0) == '\n' { break; } // Empty line break
                    if get_indent(prev_line) < base_indent { 
                        if scope == SelectionScope::Around { start_line = prev_line; }
                        break; 
                    }
                    start_line = prev_line;
                }
                
                // Search down
                while end_line < self.buffer.len_lines() - 1 {
                    let next_line = end_line + 1;
                    let line = self.buffer.line(next_line);
                    if line.len_chars() == 1 && line.char(0) == '\n' { break; }
                    if get_indent(next_line) < base_indent { break; }
                    end_line = next_line;
                }
                
                let start = self.buffer.line_to_byte(start_line);
                let end = self.buffer.line_to_byte(end_line + 1);
                (start, end)
            }
            TextObject::Tag => {
                // Simple tag matching <tag>...</tag>
                // Search backward for <
                let mut start = pos;
                let mut found_start = false;
                while start > 0 {
                    let c = self.buffer.char(self.buffer.byte_to_char(start));
                    if c == '<' { found_start = true; break; }
                    start -= c.len_utf8();
                }
                
                if found_start {
                    // Search forward for >
                    let mut end = pos;
                    let mut found_end = false;
                    while end < self.buffer.len_bytes() {
                        let c = self.buffer.char(self.buffer.byte_to_char(end));
                        if c == '>' { found_end = true; end += c.len_utf8(); break; }
                        end += c.len_utf8();
                    }
                    
                    if found_end {
                        if scope == SelectionScope::Inner {
                            // Exclude tags
                            // Find first > after start
                            let mut inner_start = start;
                            while inner_start < end {
                                let c = self.buffer.char(self.buffer.byte_to_char(inner_start));
                                inner_start += c.len_utf8();
                                if c == '>' { break; }
                            }
                            
                            // Find last < before end
                            let mut inner_end = end;
                            while inner_end > start {
                                let prev_char_idx = self.buffer.byte_to_char(inner_end) - 1;
                                let c = self.buffer.char(prev_char_idx);
                                if c == '<' { inner_end = self.buffer.char_to_byte(prev_char_idx); break; }
                                inner_end = self.buffer.char_to_byte(prev_char_idx);
                            }
                            
                            if inner_start < inner_end {
                                (inner_start, inner_end)
                            } else {
                                (start + 1, end - 1) // Fallback
                            }
                        } else {
                            (start, end)
                        }
                    } else {
                        (pos, pos)
                    }
                } else {
                    (pos, pos)
                }
            }
        }
    }

    fn delete_text_object(&mut self, obj: TextObject, scope: SelectionScope) {
        self.prepare_snapshot(SnapshotKind::Delete);
        
        let mut ranges = Vec::new();
        for cursor in &self.cursors {
            ranges.push(self.get_text_object_range(cursor.head, obj, scope));
        }
        
        ranges.sort_by_key(|r| std::cmp::Reverse(r.0));
        ranges.retain(|(s, e)| s < e);
        
        for (start, end) in ranges {
            self.buffer.remove(start..end);
            let len = end - start;
            for cursor in &mut self.cursors {
                if cursor.head >= end {
                    cursor.head -= len;
                } else if cursor.head > start {
                    cursor.head = start;
                }
                
                if let Some(anchor) = cursor.anchor {
                    if anchor >= end {
                        cursor.anchor = Some(anchor - len);
                    } else if anchor > start {
                        cursor.anchor = Some(start);
                    }
                }
            }
        }
        
        for cursor in &mut self.cursors {
            cursor.anchor = None;
        }
        
        self.modified = true;
        self.mark_tree_dirty();
        self.merge_cursors();
    }

    fn select_text_object(&mut self, obj: TextObject, scope: SelectionScope) {
        let updates: Vec<(usize, usize, usize)> = self.cursors.iter().enumerate().map(|(i, c)| {
            let (start, end) = self.get_text_object_range(c.head, obj, scope);
            (i, start, end)
        }).collect();
        
        for (i, start, end) in updates {
            if start < end {
                self.cursors[i].anchor = Some(start);
                self.cursors[i].head = end;
            }
        }
    }
    fn surround_tag(&mut self, s: &str) {
        self.prepare_snapshot(SnapshotKind::Other);
        let (open_s, close_s) = if s.chars().count() == 1 {
            let c = s.chars().next().unwrap();
            match c {
                '(' | ')' => ("(".to_string(), ")".to_string()),
                '[' | ']' => ("[".to_string(), "]".to_string()),
                '{' | '}' => ("{".to_string(), "}".to_string()),
                '<' | '>' => ("<".to_string(), ">".to_string()),
                '"' => ("\"".to_string(), "\"".to_string()),
                '\'' => ("'".to_string(), "'".to_string()),
                '`' => ("`".to_string(), "`".to_string()),
                _ => (s.to_string(), s.to_string()),
            }
        } else {
             (format!("<{}>", s), format!("</{}>", s.split_whitespace().next().unwrap_or(s)))
        };

        self.cursors.sort_by_key(|c| std::cmp::Reverse(c.head));
        for cursor in &mut self.cursors {
            if let Some(anchor) = cursor.anchor {
                let start = anchor.min(cursor.head);
                let end = anchor.max(cursor.head);
                self.buffer.insert(end, &close_s);
                self.buffer.insert(start, &open_s);
                
                // Adjust cursor
                cursor.anchor = Some(start);
                cursor.head = end + open_s.len() + close_s.len();
            }
        }
        self.modified = true;
        self.mark_tree_dirty();
        self.merge_cursors();
    }

    fn find_next(&mut self, reverse: bool) {
        if self.find_query.is_empty() { return; }
        if !self.ensure_find_matches() { return; }
        if self.find_matches.is_empty() {
            self.set_status_message("No matches found".to_string());
            return;
        }

        let (selection_start, selection_end) = self.current_selection_range();
        let target_idx = if reverse {
            let reference = selection_start;
            self.find_matches
                .iter()
                .enumerate()
                .rev()
                .find(|(_, (start, _))| *start < reference)
                .map(|(idx, _)| idx)
                .or_else(|| Some(self.find_matches.len() - 1))
        } else {
            let reference = selection_end;
            self.find_matches
                .iter()
                .enumerate()
                .find(|(_, (start, _))| *start >= reference)
                .map(|(idx, _)| idx)
                .or(Some(0))
        };

        if let Some(idx) = target_idx {
            self.jump_to_match(idx);
        }
    }

    pub fn replace_all(&mut self) {
        if self.find_query.is_empty() { return; }
        if !self.ensure_find_matches() { return; }
        if self.find_matches.is_empty() {
            self.set_status_message("No matches to replace".to_string());
            return;
        }

        self.prepare_snapshot(SnapshotKind::Replace);
        let matches = self.find_matches.clone();
        let replace_len = self.replace_query.len();

        for &(start, end) in matches.iter().rev() {
            let old_len = end - start;
            self.buffer.remove(start..end);
            self.buffer.insert(start, &self.replace_query);
            let diff = replace_len as isize - old_len as isize;
            self.adjust_positions_after_edit(start, old_len, diff);
        }

        self.modified = true;
        self.mark_tree_dirty();
        self.find_matches_dirty = true;
        self.set_status_message(format!("Replaced {} matches", matches.len()));
    }

    fn replace_current(&mut self) {
        if self.find_query.is_empty() { return; }
        if !self.ensure_find_matches() { return; }
        if self.find_matches.is_empty() {
            self.set_status_message("No match found to replace".to_string());
            return;
        }

        let (sel_start, sel_end) = self.current_selection_range();
        let target_idx = self
            .current_match_index
            .or_else(|| self.match_index_for_range(sel_start, sel_end))
            .unwrap_or(0);

        if target_idx >= self.find_matches.len() {
            self.set_status_message("No match found to replace".to_string());
            return;
        }

        let (start, end) = self.find_matches[target_idx];
        self.prepare_snapshot(SnapshotKind::Replace);
        self.buffer.remove(start..end);
        self.buffer.insert(start, &self.replace_query);
        let old_len = end - start;
        let diff = self.replace_query.len() as isize - old_len as isize;
        self.adjust_positions_after_edit(start, old_len, diff);

        let mut cursor = Cursor::new(start + self.replace_query.len());
        cursor.anchor = Some(start);
        self.cursors = vec![cursor];
        self.main_cursor_idx = 0;
        self.modified = true;
        self.mark_tree_dirty();
        self.find_matches_dirty = true;
        self.set_status_message("Replaced".to_string());
        self.find_next(false);
    }

    pub fn tick(&mut self) {
        if !self.status_message.is_empty() {
            if self.status_time.elapsed().as_secs() >= 5 {
                self.status_message.clear();
            }
        }
        self.refresh_tree_if_needed();
    }

    fn indent(&mut self, increase: bool) {
        self.prepare_snapshot(SnapshotKind::Other);
        let mut lines_processed = std::collections::HashSet::new();

        for cursor in &self.cursors {
            let start = cursor.head.min(cursor.anchor.unwrap_or(cursor.head));
            let end = cursor.head.max(cursor.anchor.unwrap_or(cursor.head));
            let start_line = self.buffer.byte_to_line(start);
            let end_line = self.buffer.byte_to_line(end);
            
            let effective_end_line = if end_line > start_line && self.buffer.line_to_byte(end_line) == end {
                end_line - 1
            } else {
                end_line
            };

            for line in start_line..=effective_end_line {
                lines_processed.insert(line);
            }
        }
        
        let mut sorted_lines: Vec<_> = lines_processed.into_iter().collect();
        sorted_lines.sort_unstable_by(|a, b| b.cmp(a)); // Descending
        
        for line_idx in sorted_lines {
            let line_start = self.buffer.line_to_byte(line_idx);
            if increase {
                self.buffer.insert(line_start, "    ");
                for cursor in &mut self.cursors {
                    if cursor.head >= line_start { cursor.head += 4; }
                    if let Some(anchor) = cursor.anchor {
                        if anchor >= line_start { cursor.anchor = Some(anchor + 4); }
                    }
                }
            } else {
                let line = self.buffer.line(line_idx);
                let line_str = line.to_string();
                let remove_len = if line_str.starts_with("    ") { 4 } else if line_str.starts_with("\t") { 1 } else { 0 };
                if remove_len > 0 {
                    self.buffer.remove(line_start..line_start+remove_len);
                    for cursor in &mut self.cursors {
                        if cursor.head >= line_start + remove_len { 
                            cursor.head -= remove_len; 
                        } else if cursor.head > line_start {
                            cursor.head = line_start;
                        }
                        
                        if let Some(anchor) = cursor.anchor {
                            if anchor >= line_start + remove_len { 
                                cursor.anchor = Some(anchor - remove_len); 
                            } else if anchor > line_start {
                                cursor.anchor = Some(line_start);
                            }
                        }
                    }
                }
            }
        }
        self.modified = true;
        self.mark_tree_dirty();
    }

    fn find_char(&mut self, c: char, direction: Direction, extend_selection: bool) {
        for cursor in &mut self.cursors {
            if extend_selection && cursor.anchor.is_none() {
                cursor.anchor = Some(cursor.head);
            }
            
            let start_pos = cursor.head;
            let text = self.buffer.to_string();
            
            let found = match direction {
                Direction::Forward | Direction::Right | Direction::Down => {
                    text[start_pos+1..].find(c).map(|i| start_pos + 1 + i)
                }
                Direction::Backward | Direction::Left | Direction::Up => {
                    text[..start_pos].rfind(c)
                }
            };
            
            if let Some(pos) = found {
                cursor.head = pos;
                if !extend_selection {
                    cursor.anchor = None;
                }
            }
        }
        self.merge_cursors();
    }

    fn leap(&mut self, first_char: char, second_char: char) {
        let query = format!("{}{}", first_char, second_char);
        self.find_query = query.clone();
        self.find_next(false);
        self.status_message = format!("Leaped to {}", query);
        self.mode = EditorMode::Normal;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn count_mode_matches_manual_repeat() {
        let mut counted = EditorState::new(None).expect("state");
        counted.handle_action(Action::EnterCountMode);
        counted.handle_action(Action::InsertChar('1'));
        counted.handle_action(Action::InsertChar('2'));
        counted.handle_action(Action::Move(Motion::Line, Direction::Down));

        let mut manual = EditorState::new(None).expect("state");
        for _ in 0..12 {
            manual.handle_action(Action::Move(Motion::Line, Direction::Down));
        }

        assert_eq!(counted.cursors[0].head, manual.cursors[0].head);
        assert!(!counted.count_mode_active);
        assert!(counted.pending_count.is_empty());
    }
}
