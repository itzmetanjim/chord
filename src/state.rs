use ropey::Rope;
use tree_sitter::{Parser, Tree};
use regex::RegexBuilder;
use crate::actions::{Action, Direction, Motion, TextObject, SelectionScope};
use crate::highlight::HighlightManager;
use arboard::Clipboard;
use std::time::{Duration, Instant};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use portable_pty::{native_pty_system, CommandBuilder, PtySize, PtyPair};
use ratatui::style::Color;
use vte::Parser as VteParser;
use std::fs;
use unicode_width::UnicodeWidthStr;

pub struct DocumentState {
    pub buffer: Rope,
    pub cursors: Vec<Cursor>,
    pub main_cursor_idx: usize,
    pub scroll_line: usize,
    pub scroll_wrap: usize,
    pub file_path: Option<std::path::PathBuf>,
    pub modified: bool,
    pub undo_stack: Vec<(Rope, Vec<Cursor>)>,
    pub redo_stack: Vec<(Rope, Vec<Cursor>)>,
    pub parser: Parser,
    pub parser_ready: bool,
    pub highlight: HighlightManager,
    pub tree: Option<Tree>,
    pub tree_dirty: bool,
    pub last_tree_update: Instant,
    pub find_query: String,
    pub replace_query: String,
    pub find_start_cursor: Option<Cursor>,
    pub find_regex: bool,
    pub find_case_sensitive: bool,
    pub find_matches: Vec<(usize, usize)>,
    pub find_matches_dirty: bool,
    pub current_match_index: Option<usize>,
    pub visible_ranges: Vec<std::ops::Range<usize>>, //last rendered visible ranges for overlays
    pub leap_pattern: String,
    pub leap_targets: Vec<usize>,
    pub leap_select: bool,
    pub leap_active: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct TabLayout {
    pub index: usize,
    pub start_x: u16,
    pub end_x: u16,
    pub close_start: Option<u16>,
    pub hidden_left: u16,
    pub visible_width: u16,
}

#[derive(Debug, Clone)]
pub struct TabLayoutResult {
    pub tabs: Vec<TabLayout>,
    pub left_overflow: bool,
    pub right_overflow: bool,
    pub buttons_width: u16,
    pub scrollable_width: u16,
    pub total_width: u16,
}

impl Default for DocumentState {
    fn default() -> Self {
        Self {
            buffer: Rope::from_str(""),
            cursors: vec![Cursor::new(0)],
            main_cursor_idx: 0,
            scroll_line: 0,
            scroll_wrap: 0,
            file_path: None,
            modified: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            parser: Parser::new(),
            parser_ready: false,
            highlight: HighlightManager::new(),
            tree: None,
            tree_dirty: false,
            last_tree_update: Instant::now(),
            find_query: String::new(),
            replace_query: String::new(),
            find_start_cursor: None,
            find_regex: false,
            find_case_sensitive: false,
            find_matches: Vec::new(),
            find_matches_dirty: true,
            current_match_index: None,
            visible_ranges: Vec::new(),
            leap_pattern: String::new(),
            leap_targets: Vec::new(),
            leap_select: false,
            leap_active: false,
        }
    }
}

pub(crate) const TAB_WIDTH: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LanguageKind {
    Python,
    CLike,
    Other,
}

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
    NewFile,
    NewFolder,
    ContextMenu,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputContext {
    FindChar(Direction),
    SelectToChar(Direction),
    Surround,
    SurroundSelect { include_bounds: bool },
    LeapFirst,
    LeapSecond(char),
    SurroundTag,
    LeapIncremental { select: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextLocation {
    Explorer,
    ExplorerEmpty,
    OpenDialog,
}

#[derive(Debug, Clone)]
pub struct ContextSelection {
    pub path: std::path::PathBuf,
    pub is_dir: bool,
    pub location: ContextLocation,
}

#[derive(Debug, Clone)]
pub struct ContextMenuItem {
    pub label: &'static str,
    pub icon: &'static str,
    pub action: Action,
}

#[derive(Debug, Clone)]
pub struct FsClipboard {
    pub paths: Vec<std::path::PathBuf>,
    pub cut: bool,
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
pub struct ExplorerEntry {
    pub name: String,
    pub path: std::path::PathBuf,
    pub is_dir: bool,
    pub depth: usize,
    pub expanded: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelDrag {
    Explorer,
    Terminal,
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
    InlineInput {
        input_type: InlineInputType,
        input: String,
        cursor_idx: usize,
        base_path: std::path::PathBuf,
    },
    ConfirmUnsaved {
        tab_index: usize,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InlineInputType {
    NewFile,
    NewFolder,
}

pub struct EditorState {
    pub buffer: Rope,
    pub cursors: Vec<Cursor>,
    pub main_cursor_idx: usize,
    pub status_message: String,
    pub status_time: Instant,
    pub input_status_message: String, //For "Count: ...", "Surround: ..."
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
    pub visible_ranges: Vec<std::ops::Range<usize>>, //last rendered visible ranges for overlays
    pub leap_pattern: String,
    pub leap_targets: Vec<usize>,
    pub leap_select: bool,
    pub leap_active: bool,
    pub pending_shift_latch: bool,
    pub pending_meta_latch: bool,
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
    //Panel state
    pub show_file_explorer: bool,
    pub show_terminal: bool,
    pub terminal_focused: bool,
    pub explorer_hovered: bool,
    pub explorer_width: u16,
    pub terminal_height: u16,
    pub dragging_panel: Option<PanelDrag>,
    pub explorer_entries: Vec<ExplorerEntry>,
    pub explorer_selected: usize,
    pub explorer_scroll: usize,
    pub explorer_root: std::path::PathBuf,
    pub fs_clipboard: Option<FsClipboard>,
    pub context_selection: Option<ContextSelection>,
    pub context_menu_pos: Option<(u16, u16)>,
    pub context_menu_selected: Option<usize>,
    pub inline_input_at_index: Option<usize>,
    //Terminal tabs support
    pub terminal_tabs: Vec<TerminalTab>,
    pub terminal_ptys: Vec<Option<TerminalPty>>,
    pub terminal_active_tab: usize,
    //Editor tabs
    pub tabs: Vec<DocumentState>,
    pub active_tab_index: usize,
    pub tab_scroll_offset: u16,
    pub tab_close_armed: Option<usize>,
    pub tab_press_armed: Option<usize>,
    // LSP
    pub lsp: crate::lsp::LspManager,
    pub lsp_session: Option<crate::lsp::LspSession>,
    pub lsp_uri: Option<String>,
    pub lsp_version: i32,
    pub lsp_diagnostics: Vec<crate::lsp::Diagnostic>,
}

pub struct TerminalTab {
    pub title: String,
    pub buffer: Arc<Mutex<Vec<u8>>>,
    pub parsed_offset: usize,
    pub screen: TerminalScreen,
    pub cwd: std::path::PathBuf,
    pub parser: VteParser,
}

//Separate struct to hold PTY resources (not Clone)
pub struct TerminalPty {
    pub pair: PtyPair,
    pub writer: Box<dyn Write + Send>,
    pub reader_thread: Option<std::thread::JoinHandle<()>>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TermCell {
    pub ch: char,
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
}

#[derive(Clone, Debug)]
pub struct TerminalScreen {
    pub width: u16,
    pub height: u16,
    pub cells: Vec<TermCell>,
    pub cursor_x: u16,
    pub cursor_y: u16,
    saved_x: u16,
    saved_y: u16,
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
}

impl TerminalScreen {
    pub fn new(width: u16, height: u16) -> Self {
        let mut s = Self {
            width: width.max(1),
            height: height.max(1),
            cells: Vec::new(),
            cursor_x: 0,
            cursor_y: 0,
            saved_x: 0,
            saved_y: 0,
            fg: Color::White,
            bg: Color::Rgb(30, 30, 30),
            bold: false,
        };
        s.resize(width, height);
        s
    }

    pub fn resize(&mut self, width: u16, height: u16) {
        self.width = width.max(1);
        self.height = height.max(1);
        let fg = self.fg;
        let bg = self.bg;
        self.cells = vec![TermCell { ch: ' ', fg, bg, bold: false }; (self.width as usize) * (self.height as usize)];
        self.cursor_x = self.cursor_x.min(self.width.saturating_sub(1));
        self.cursor_y = self.cursor_y.min(self.height.saturating_sub(1));
    }

    fn clear_all(&mut self) {
        let fg = self.fg;
        let bg = self.bg;
        for cell in &mut self.cells {
            *cell = TermCell { ch: ' ', fg, bg, bold: false };
        }
        self.cursor_x = 0;
        self.cursor_y = 0;
    }

    fn clear_line_from(&mut self, start_col: u16) {
        let y = self.cursor_y.min(self.height.saturating_sub(1));
        let fg = self.fg;
        let bg = self.bg;
        for x in start_col..self.width {
            if let Some(cell) = self.cell_mut(x, y) {
                *cell = TermCell { ch: ' ', fg, bg, bold: false };
            }
        }
    }

    fn scroll_up(&mut self, lines: u16) {
        let lines = lines.min(self.height);
        if lines == 0 { return; }
        let w = self.width as usize;
        let h = self.height as usize;
        self.cells.rotate_left(lines as usize * w);
        //Clear the newly freed lines at bottom
        let fg = self.fg;
        let bg = self.bg;
        let start = (h - lines as usize) * w;
        for cell in &mut self.cells[start..] {
            *cell = TermCell { ch: ' ', fg, bg, bold: false };
        }
    }

    fn put_char(&mut self, c: char) {
        let x = self.cursor_x.min(self.width.saturating_sub(1));
        let y = self.cursor_y.min(self.height.saturating_sub(1));
        let fg = self.fg;
        let bg = self.bg;
        let bold = self.bold;
        if let Some(cell) = self.cell_mut(x, y) {
            *cell = TermCell { ch: c, fg, bg, bold };
        }
        self.cursor_x = self.cursor_x.saturating_add(1);
        if self.cursor_x >= self.width {
            self.cursor_x = 0;
            self.cursor_y = self.cursor_y.saturating_add(1);
        }
        if self.cursor_y >= self.height {
            self.scroll_up(1);
            self.cursor_y = self.height.saturating_sub(1);
        }
    }

    fn newline(&mut self) {
        self.cursor_x = 0;
        self.cursor_y = self.cursor_y.saturating_add(1);
        if self.cursor_y >= self.height {
            self.scroll_up(1);
            self.cursor_y = self.height.saturating_sub(1);
        }
    }

    fn carriage_return(&mut self) {
        self.cursor_x = 0;
    }

    fn backspace(&mut self) {
        if self.cursor_x > 0 {
            self.cursor_x -= 1;
        }
    }

    fn cell_mut(&mut self, x: u16, y: u16) -> Option<&mut TermCell> {
        let idx = y as usize * self.width as usize + x as usize;
        self.cells.get_mut(idx)
    }

    pub fn as_lines(&self) -> Vec<Vec<TermCell>> {
        self.cells
            .chunks(self.width as usize)
            .map(|chunk| chunk.to_vec())
            .collect()
    }
}

struct TerminalPerform<'a> {
    screen: &'a mut TerminalScreen,
}

fn param_val(params: &vte::Params, idx: usize, default: u16) -> u16 {
    params
        .iter()
        .nth(idx)
    .and_then(|p| p.iter().next())
    .map(|v| *v as u16)
        .unwrap_or(default)
}

impl<'a> vte::Perform for TerminalPerform<'a> {
    fn print(&mut self, c: char) {
        self.screen.put_char(c);
    }

    fn execute(&mut self, byte: u8) {
        match byte {
            b'\n' | b'\x0b' | b'\x0c' => self.screen.newline(),
            b'\r' => self.screen.carriage_return(),
            b'\x08' => self.screen.backspace(),
            b'\t' => {
                let next_tab = ((self.screen.cursor_x / 8) + 1) * 8;
                self.screen.cursor_x = next_tab.min(self.screen.width.saturating_sub(1));
            }
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, params: &vte::Params, _intermediates: &[u8], _ignore: bool, action: char) {
        let p = |idx: usize, default: u16| -> u16 { param_val(params, idx, default) };
        match action {
            'A' => { //CUU
                let n = p(0, 1);
                self.screen.cursor_y = self.screen.cursor_y.saturating_sub(n);
            }
            'B' => { //CUD
                let n = p(0, 1);
                self.screen.cursor_y = (self.screen.cursor_y + n).min(self.screen.height.saturating_sub(1));
            }
            'C' => { //CUF
                let n = p(0, 1);
                self.screen.cursor_x = (self.screen.cursor_x + n).min(self.screen.width.saturating_sub(1));
            }
            'D' => { //CUB
                let n = p(0, 1);
                self.screen.cursor_x = self.screen.cursor_x.saturating_sub(n);
            }
            'H' | 'f' => { //CUP
                let row = p(0, 1).saturating_sub(1);
                let col = p(1, 1).saturating_sub(1);
                self.screen.cursor_y = row.min(self.screen.height.saturating_sub(1));
                self.screen.cursor_x = col.min(self.screen.width.saturating_sub(1));
            }
            'J' => { //ED
                match p(0, 0) {
                    0 => { //clear from cursor to end
                        let fg = self.screen.fg;
                        let bg = self.screen.bg;
                        //clear current line from cursor
                        let y = self.screen.cursor_y;
                        let x = self.screen.cursor_x;
                        for yy in y..self.screen.height {
                            let start = if yy == y { x } else { 0 };
                            for xx in start..self.screen.width {
                                if let Some(cell) = self.screen.cell_mut(xx, yy) {
                                    *cell = TermCell { ch: ' ', fg, bg, bold: false };
                                }
                            }
                        }
                    }
                    1 => { //clear from start to cursor
                        let fg = self.screen.fg;
                        let bg = self.screen.bg;
                        for yy in 0..=self.screen.cursor_y {
                            let end = if yy == self.screen.cursor_y { self.screen.cursor_x } else { self.screen.width };
                            for xx in 0..end {
                                if let Some(cell) = self.screen.cell_mut(xx, yy) {
                                    *cell = TermCell { ch: ' ', fg, bg, bold: false };
                                }
                            }
                        }
                    }
                    2 => self.screen.clear_all(),
                    _ => {}
                }
            }
            'K' => { //EL
                match p(0, 0) {
                    0 => self.screen.clear_line_from(self.screen.cursor_x),
                    1 => {
                        let y = self.screen.cursor_y;
                        let fg = self.screen.fg;
                        let bg = self.screen.bg;
                        for xx in 0..=self.screen.cursor_x {
                            if let Some(cell) = self.screen.cell_mut(xx, y) {
                                *cell = TermCell { ch: ' ', fg, bg, bold: false };
                            }
                        }
                    }
                    2 => {
                        let y = self.screen.cursor_y;
                        let fg = self.screen.fg;
                        let bg = self.screen.bg;
                        for xx in 0..self.screen.width {
                            if let Some(cell) = self.screen.cell_mut(xx, y) {
                                *cell = TermCell { ch: ' ', fg, bg, bold: false };
                            }
                        }
                    }
                    _ => {}
                }
            }
            'm' => {
                apply_sgr_screen(&mut self.screen, params);
            }
            'S' => { //SU scroll up
                let n = p(0, 1);
                self.screen.scroll_up(n);
            }
            'T' => { //SD scroll down (not fully supported, treat as no-op)
                //For simplicity, ignore
                let _ = p(0, 1);
            }
            's' => { //save cursor
                self.screen.saved_x = self.screen.cursor_x;
                self.screen.saved_y = self.screen.cursor_y;
            }
            'u' => { //restore cursor
                self.screen.cursor_x = self.screen.saved_x.min(self.screen.width.saturating_sub(1));
                self.screen.cursor_y = self.screen.saved_y.min(self.screen.height.saturating_sub(1));
            }
            _ => {}
        }
    }

    fn esc_dispatch(&mut self, _intermediates: &[u8], _ignore: bool, byte: u8) {
        match byte {
            b'7' => { //save cursor
                self.screen.saved_x = self.screen.cursor_x;
                self.screen.saved_y = self.screen.cursor_y;
            }
            b'8' => { //restore cursor
                self.screen.cursor_x = self.screen.saved_x.min(self.screen.width.saturating_sub(1));
                self.screen.cursor_y = self.screen.saved_y.min(self.screen.height.saturating_sub(1));
            }
            b'D' => { //IND index (move down)
                self.screen.cursor_y = self.screen.cursor_y.saturating_add(1);
                if self.screen.cursor_y >= self.screen.height {
                    self.screen.scroll_up(1);
                    self.screen.cursor_y = self.screen.height.saturating_sub(1);
                }
            }
            b'E' => { //NEL next line
                self.screen.cursor_x = 0;
                self.screen.cursor_y = self.screen.cursor_y.saturating_add(1);
                if self.screen.cursor_y >= self.screen.height {
                    self.screen.scroll_up(1);
                    self.screen.cursor_y = self.screen.height.saturating_sub(1);
                }
            }
            b'M' => { //RI reverse index
                if self.screen.cursor_y > 0 {
                    self.screen.cursor_y -= 1;
                }
            }
            _ => {}
        }
    }

    fn osc_dispatch(&mut self, _params: &[&[u8]], _bell_terminated: bool) {
        //Ignore OSC (e.g., title setting). Already filtered in UI, but safe to ignore here.
    }
}

fn apply_sgr_screen(screen: &mut TerminalScreen, params: &vte::Params) {
    if params.is_empty() {
        screen.fg = Color::White;
        screen.bg = Color::Rgb(30, 30, 30);
        screen.bold = false;
        return;
    }

    let mut iter = params.iter().flat_map(|p| p.iter()).copied();
    while let Some(raw) = iter.next() {
        let code = raw as i32;
        match code {
            0 => {
                screen.fg = Color::White;
                screen.bg = Color::Rgb(30, 30, 30);
                screen.bold = false;
            }
            1 => screen.bold = true,
            22 => screen.bold = false,
            30..=37 => screen.fg = basic_color(code - 30),
            90..=97 => screen.fg = bright_color(code - 90),
            39 => screen.fg = Color::White,
            40..=47 => screen.bg = basic_color(code - 40),
            100..=107 => screen.bg = bright_color(code - 100),
            49 => screen.bg = Color::Rgb(30, 30, 30),
            38 => {
                //extended fg
                if let Some(mode_raw) = iter.next() {
                    let mode = mode_raw as i32;
                    if mode == 5 {
                        if let Some(idx) = iter.next() {
                            screen.fg = Color::Indexed(idx as u8);
                        }
                    } else if mode == 2 {
                        if let (Some(r), Some(g), Some(b)) = (iter.next(), iter.next(), iter.next()) {
                            screen.fg = Color::Rgb(r as u8, g as u8, b as u8);
                        }
                    }
                }
            }
            48 => {
                if let Some(mode_raw) = iter.next() {
                    let mode = mode_raw as i32;
                    if mode == 5 {
                        if let Some(idx) = iter.next() {
                            screen.bg = Color::Indexed(idx as u8);
                        }
                    } else if mode == 2 {
                        if let (Some(r), Some(g), Some(b)) = (iter.next(), iter.next(), iter.next()) {
                            screen.bg = Color::Rgb(r as u8, g as u8, b as u8);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn basic_color(idx: i32) -> Color {
    match idx {
        0 => Color::Black,
        1 => Color::Red,
        2 => Color::Green,
        3 => Color::Yellow,
        4 => Color::Blue,
        5 => Color::Magenta,
        6 => Color::Cyan,
        _ => Color::White,
    }
}

fn bright_color(idx: i32) -> Color {
    match idx {
        0 => Color::DarkGray,
        1 => Color::Red,
        2 => Color::Green,
        3 => Color::Yellow,
        4 => Color::Blue,
        5 => Color::Magenta,
        6 => Color::Cyan,
        _ => Color::White,
    }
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
    fn capture_document(&mut self) -> DocumentState {
        DocumentState {
            buffer: std::mem::take(&mut self.buffer),
            cursors: std::mem::take(&mut self.cursors),
            main_cursor_idx: std::mem::take(&mut self.main_cursor_idx),
            scroll_line: std::mem::take(&mut self.scroll_line),
            scroll_wrap: std::mem::take(&mut self.scroll_wrap),
            file_path: std::mem::take(&mut self.file_path),
            modified: std::mem::take(&mut self.modified),
            undo_stack: std::mem::take(&mut self.undo_stack),
            redo_stack: std::mem::take(&mut self.redo_stack),
            parser: std::mem::replace(&mut self.parser, Parser::new()),
            parser_ready: std::mem::take(&mut self.parser_ready),
            highlight: std::mem::replace(&mut self.highlight, HighlightManager::new()),
            tree: std::mem::take(&mut self.tree),
            tree_dirty: std::mem::take(&mut self.tree_dirty),
            last_tree_update: std::mem::replace(&mut self.last_tree_update, Instant::now()),
            find_query: std::mem::take(&mut self.find_query),
            replace_query: std::mem::take(&mut self.replace_query),
            find_start_cursor: std::mem::take(&mut self.find_start_cursor),
            find_regex: std::mem::take(&mut self.find_regex),
            find_case_sensitive: std::mem::take(&mut self.find_case_sensitive),
            find_matches: std::mem::take(&mut self.find_matches),
            find_matches_dirty: std::mem::take(&mut self.find_matches_dirty),
            current_match_index: std::mem::take(&mut self.current_match_index),
            visible_ranges: std::mem::take(&mut self.visible_ranges),
            leap_pattern: std::mem::take(&mut self.leap_pattern),
            leap_targets: std::mem::take(&mut self.leap_targets),
            leap_select: std::mem::take(&mut self.leap_select),
            leap_active: std::mem::take(&mut self.leap_active),
        }
    }

    fn restore_document(&mut self, doc: DocumentState) {
        let DocumentState {
            buffer,
            cursors,
            main_cursor_idx,
            scroll_line,
            scroll_wrap,
            file_path,
            modified,
            undo_stack,
            redo_stack,
            parser,
            parser_ready,
            highlight,
            tree,
            tree_dirty,
            last_tree_update,
            find_query,
            replace_query,
            find_start_cursor,
            find_regex,
            find_case_sensitive,
            find_matches,
            find_matches_dirty,
            current_match_index,
            visible_ranges,
            leap_pattern,
            leap_targets,
            leap_select,
            leap_active,
        } = doc;

        self.buffer = buffer;
        self.cursors = cursors;
        self.main_cursor_idx = main_cursor_idx;
        self.scroll_line = scroll_line;
        self.scroll_wrap = scroll_wrap;
        self.file_path = file_path;
        self.modified = modified;
        self.undo_stack = undo_stack;
        self.redo_stack = redo_stack;
        self.parser = parser;
        self.parser_ready = parser_ready;
        self.highlight = highlight;
        self.tree = tree;
        self.tree_dirty = tree_dirty;
        self.last_tree_update = last_tree_update;
        self.find_query = find_query;
        self.replace_query = replace_query;
        self.find_start_cursor = find_start_cursor;
        self.find_regex = find_regex;
        self.find_case_sensitive = find_case_sensitive;
        self.find_matches = find_matches;
        self.find_matches_dirty = find_matches_dirty;
        self.current_match_index = current_match_index;
        self.visible_ranges = visible_ranges;
        self.leap_pattern = leap_pattern;
        self.leap_targets = leap_targets;
        self.leap_select = leap_select;
        self.leap_active = leap_active;
    }

    fn total_tabs(&self) -> usize {
        self.tabs.len() + 1
    }

    fn tab_title_for(doc: &DocumentState) -> String {
        let name = doc
            .file_path
            .as_ref()
            .and_then(|p| p.file_name().and_then(|n| n.to_str()))
            .map(|s| s.to_string())
            .unwrap_or_else(|| "Untitled".to_string());
        if doc.modified {
            format!("{} •", name)
        } else {
            name
        }
    }

    pub fn tab_titles(&self) -> Vec<String> {
        let total = self.total_tabs();
        if total == 0 {
            return Vec::new();
        }
        let active = self.active_tab_index.min(total - 1);
        let mut titles = Vec::with_capacity(total);
        for idx in 0..total {
            if idx == active {
                titles.push(Self::tab_title_from_active(self));
            } else {
                let stored_idx = if idx < active { idx } else { idx - 1 };
                if let Some(doc) = self.tabs.get(stored_idx) {
                    titles.push(Self::tab_title_for(doc));
                }
            }
        }
        titles
    }

    pub fn tab_layout(&self, max_width: u16) -> TabLayoutResult {
        let titles = self.tab_titles();
        let mut entries = Vec::with_capacity(titles.len());
        let mut total_width: u16 = 0;
        for (i, title) in titles.iter().enumerate() {
            let label = format!(" {} × ", title);
            let width = label.width() as u16;
            entries.push((i, width));
            total_width = total_width.saturating_add(width);
        }

        let buttons_width: u16 = 4; //"< " + " >"
        let mut scrollable_width = max_width;
        let mut show_buttons = false;
        if total_width > max_width && max_width > buttons_width {
            scrollable_width = max_width - buttons_width;
            show_buttons = true;
        }

        let max_offset = total_width.saturating_sub(scrollable_width);
        let offset = self.tab_scroll_offset.min(max_offset);

        let mut layouts = Vec::new();
        let mut pos: u16 = 0;
        let window_start = offset;
        let window_end = offset.saturating_add(scrollable_width);
        let pad: u16 = if show_buttons { 2 } else { 0 };
        for (idx, width) in entries {
            let start = pos;
            let end = pos.saturating_add(width);
            pos = end;
            if end <= window_start || start >= window_end {
                continue;
            }
            let hidden_left = window_start.saturating_sub(start).min(width);
            let visible_start = start.saturating_sub(window_start);
            let visible_end = end.min(window_end).saturating_sub(window_start);
            let start_x = pad.saturating_add(visible_start);
            let end_x = pad.saturating_add(visible_end);
            let close_width = " × ".width() as u16;
            let close_start = end_x.saturating_sub(close_width).min(end_x);
            let visible_width = end_x.saturating_sub(start_x);
            layouts.push(TabLayout { index: idx, start_x, end_x, close_start: Some(close_start), hidden_left, visible_width });
        }

        TabLayoutResult {
            tabs: layouts,
            left_overflow: show_buttons && offset > 0,
            right_overflow: show_buttons && window_end < total_width,
            buttons_width: if show_buttons { buttons_width } else { 0 },
            scrollable_width,
            total_width,
        }
    }

    pub fn adjust_tab_scroll(&mut self, max_width: u16, delta: i16) {
        let layout = self.tab_layout(max_width);
        let max_offset = layout.total_width.saturating_sub(layout.scrollable_width);
        let current = self.tab_scroll_offset.min(max_offset);
        let new_offset = if delta.is_negative() {
            current.saturating_sub(delta.unsigned_abs())
        } else {
            (current as u32 + delta as u32).min(max_offset as u32) as u16
        };
        self.tab_scroll_offset = new_offset;
    }

    pub fn ensure_active_tab_visible(&mut self, max_width: u16) {
        let titles = self.tab_titles();
        if titles.is_empty() { return; }
        let mut positions = Vec::new();
        let mut pos: u16 = 0;
        for (i, title) in titles.iter().enumerate() {
            let width = format!(" {} × ", title).width() as u16;
            positions.push((i, pos, pos.saturating_add(width)));
            pos = pos.saturating_add(width);
        }
        let total_width = pos;
        let buttons_width: u16 = 4;
        let mut scrollable_width = max_width;
        if total_width > max_width && max_width > buttons_width {
            scrollable_width = max_width - buttons_width;
        }
        let max_offset = total_width.saturating_sub(scrollable_width);
        if self.tab_scroll_offset > max_offset { self.tab_scroll_offset = max_offset; }

        let active = self.active_tab_index.min(titles.len().saturating_sub(1));
        if let Some((_, start, end)) = positions.into_iter().find(|(i, _, _)| *i == active) {
            let offset = self.tab_scroll_offset;
            let window_start = offset;
            let window_end = offset.saturating_add(scrollable_width);
            if start < window_start {
                self.tab_scroll_offset = start;
            } else if end > window_end {
                let needed = end.saturating_sub(scrollable_width);
                self.tab_scroll_offset = needed.min(max_offset);
            }
        }
    }

    fn tab_index_for_stored(&self, stored_idx: usize) -> usize {
        if stored_idx < self.active_tab_index { stored_idx } else { stored_idx + 1 }
    }

    fn find_tab_by_path(&self, path: &std::path::Path) -> Option<usize> {
        if let Some(p) = &self.file_path {
            if p == path {
                return Some(self.active_tab_index);
            }
        }
        for (i, doc) in self.tabs.iter().enumerate() {
            if let Some(p) = &doc.file_path {
                if p == path {
                    return Some(self.tab_index_for_stored(i));
                }
            }
        }
        None
    }

    fn tab_title_from_active(state: &EditorState) -> String {
        let name = state
            .file_path
            .as_ref()
            .and_then(|p| p.file_name().and_then(|n| n.to_str()))
            .map(|s| s.to_string())
            .unwrap_or_else(|| "Untitled".to_string());
        if state.modified {
            format!("{} •", name)
        } else {
            name
        }
    }

    pub fn tab_display_name(&self, idx: usize) -> String {
        if idx == self.active_tab_index {
            return self
                .file_path
                .as_ref()
                .and_then(|p| p.file_name().and_then(|n| n.to_str()))
                .map(|s| s.to_string())
                .unwrap_or_else(|| "Untitled".to_string());
        }
        let active = self.active_tab_index.min(self.total_tabs().saturating_sub(1));
        let stored_idx = if idx < active { idx } else { idx.saturating_sub(1) };
        if let Some(doc) = self.tabs.get(stored_idx) {
            return doc
                .file_path
                .as_ref()
                .and_then(|p| p.file_name().and_then(|n| n.to_str()))
                .map(|s| s.to_string())
                .unwrap_or_else(|| "Untitled".to_string());
        }
        "Untitled".to_string()
    }

    pub fn switch_to_tab(&mut self, target_idx: usize) {
        let total = self.total_tabs();
        if total == 0 {
            return;
        }
        let target_idx = target_idx.min(total - 1);
        if self.active_tab_index >= total {
            self.active_tab_index = 0;
        }
        if target_idx == self.active_tab_index {
            return;
        }
        let active_doc = self.capture_document();
        // Determine removal index in tabs vector (tabs lack active doc)
        let removed = if target_idx < self.active_tab_index {
            self.tabs.remove(target_idx)
        } else {
            self.tabs.remove(target_idx - 1)
        };
        // Insert active doc back where it was
        let insert_pos = self.active_tab_index.min(self.tabs.len());
        self.tabs.insert(insert_pos, active_doc);
        self.active_tab_index = target_idx;
        self.restore_document(removed);
        self.find_matches_dirty = true;
        self.leap_targets.clear();
    }

    fn add_new_tab_from_doc(&mut self, doc: DocumentState) {
        let active_doc = self.capture_document();
        if self.active_tab_index > self.tabs.len() { self.active_tab_index = self.tabs.len(); }
        let insert_pos = self.active_tab_index.min(self.tabs.len());
        self.tabs.insert(insert_pos, active_doc);
        self.active_tab_index = insert_pos + 1;
        self.restore_document(doc);
        self.find_matches_dirty = true;
        self.leap_targets.clear();
    }

    pub fn request_close_tab(&mut self, idx: usize) {
        let total = self.total_tabs();
        if total == 0 {
            return;
        }
        let active = self.active_tab_index.min(total - 1);

        //If target is not active and unsaved, switch to it for prompting
        if idx != active {
            let stored_idx = if idx < active { idx } else { idx - 1 };
            if let Some(doc) = self.tabs.get(stored_idx) {
                if doc.modified {
                    self.switch_to_tab(idx);
                    self.mode = EditorMode::ConfirmUnsaved { tab_index: idx.min(self.total_tabs().saturating_sub(1)) };
                    return;
                }
            }
        }

        //Target is active (or clean non-active)
        let target_is_modified = if idx == self.active_tab_index {
            self.modified
        } else {
            false
        };

        if target_is_modified {
            self.mode = EditorMode::ConfirmUnsaved { tab_index: idx };
            return;
        }

        self.close_tab_immediate(idx);
    }

    fn close_tab_immediate(&mut self, idx: usize) {
        let total = self.total_tabs();
        if total == 0 {
            return;
        }
        let active = self.active_tab_index.min(total - 1);
        if idx == active {
            // Closing the active document
            if !self.tabs.is_empty() {
                let take_idx = if active < self.tabs.len() { active } else { self.tabs.len() - 1 };
                let doc = self.tabs.remove(take_idx);
                self.restore_document(doc);
                self.active_tab_index = take_idx.min(self.total_tabs().saturating_sub(1));
            } else {
                self.restore_document(DocumentState::default());
                self.active_tab_index = 0;
            }
        } else {
            let stored_idx = if idx < active { idx } else { idx - 1 };
            if stored_idx < self.tabs.len() {
                self.tabs.remove(stored_idx);
                if idx < active {
                    self.active_tab_index = self.active_tab_index.saturating_sub(1);
                }
            }
        }
        self.find_matches_dirty = true;
        self.leap_targets.clear();
    }
    pub fn new(file_path: Option<std::path::PathBuf>) -> anyhow::Result<Self> {
        let (buffer, actual_path) = if let Some(ref path) = file_path {
            if path.exists() {
                let content = std::fs::read_to_string(path)?;
                (Rope::from_str(&content), Some(path.clone()))
            } else {
                (Rope::new(), Some(path.clone()))
            }
        } else {
            (Rope::from_str("fn main() {\n    println!(\"Hello, Shelledit!\");\n}"), None)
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
        
        let explorer_root = if let Some(ref path) = actual_path {
            path.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from(".")))
        } else {
            std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))
        };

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
            visible_ranges: Vec::new(),
            leap_pattern: String::new(),
            leap_targets: Vec::new(),
            leap_select: false,
            leap_active: false,
            pending_shift_latch: false,
            pending_meta_latch: false,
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
            //Panel state
            show_file_explorer: false,
            show_terminal: false,
            terminal_focused: false,
            explorer_hovered: false,
            explorer_width: 30,
            terminal_height: 12,
            dragging_panel: None,
            explorer_entries: Vec::new(),
            explorer_selected: 0,
            explorer_scroll: 0,
            explorer_root: explorer_root.clone(),
            fs_clipboard: None,
            context_selection: None,
            context_menu_pos: None,
            context_menu_selected: None,
            inline_input_at_index: None,
            terminal_tabs: vec![TerminalTab {
                title: "bash".to_string(),
                buffer: Arc::new(Mutex::new(Vec::new())),
                parsed_offset: 0,
                screen: TerminalScreen::new(80, 24),
                cwd: explorer_root,
                parser: VteParser::new(),
            }],
            terminal_ptys: vec![None],
            terminal_active_tab: 0,
            tabs: Vec::new(),
            active_tab_index: 0,
            tab_scroll_offset: 0,
            tab_close_armed: None,
            tab_press_armed: None,
            lsp: crate::lsp::LspManager::new(),
            lsp_session: None,
            lsp_uri: None,
            lsp_version: 1,
            lsp_diagnostics: Vec::new(),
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

    pub fn ensure_cursor_visible(&mut self) {
        let content_width = 80usize; 
        let visible_rows = 24usize;
        let main_cursor_head = self.cursors[self.main_cursor_idx].head;
        let cursor_line = self.buffer.byte_to_line(main_cursor_head);
        let cursor_wrap = self.wrap_index_for_byte(cursor_line, main_cursor_head, content_width);
        let (top_line, top_wrap) = (self.scroll_line, self.scroll_wrap);
        let (bottom_line, bottom_wrap) = self.advance_visual_position(
            top_line,
            top_wrap,
            visible_rows.saturating_sub(1),
            content_width,
        );
        let cursor_above = cursor_line < top_line || (cursor_line == top_line && cursor_wrap < top_wrap);
        let cursor_below = cursor_line > bottom_line || (cursor_line == bottom_line && cursor_wrap > bottom_wrap);

        if cursor_above {
            // Cursor went above viewport - scroll up to show it
            self.scroll_line = cursor_line;
            self.scroll_wrap = cursor_wrap;
        } else if cursor_below {
            // Cursor went below viewport - scroll down to show cursor at bottom
            let (new_line, new_wrap) = self.retreat_visual_position(
                cursor_line,
                cursor_wrap,
                visible_rows.saturating_sub(1),
                content_width,
            );
            self.scroll_line = new_line;
            self.scroll_wrap = new_wrap;
        }
        self.clamp_scroll_position(content_width);
    }

    /// Scroll the viewport by a number of rows (positive = down, negative = up).
    /// This does NOT move the cursor.
    pub fn scroll_viewport(&mut self, rows: isize) {
        let content_width = 80usize; // Approximate

        if rows > 0 {
            let (new_line, new_wrap) = self.advance_visual_position(
                self.scroll_line,
                self.scroll_wrap,
                rows as usize,
                content_width,
            );
            self.scroll_line = new_line;
            self.scroll_wrap = new_wrap;
        } else if rows < 0 {
            let (new_line, new_wrap) = self.retreat_visual_position(
                self.scroll_line,
                self.scroll_wrap,
                (-rows) as usize,
                content_width,
            );
            self.scroll_line = new_line;
            self.scroll_wrap = new_wrap;
        }
        self.clamp_scroll_position(content_width);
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
        if matches!(self.mode, EditorMode::InlineInput { .. }) {
            self.handle_inline_input_action(action);
            return;
        }
        
        if matches!(self.mode, EditorMode::Prompt { .. }) {
            self.handle_prompt_action(action);
            return;
        }
        
        if let EditorMode::WaitingForInput { context } = &self.mode {
            //Handle input for waiting mode
            if let Action::InsertChar(c) = action {
                let context = context.clone();
                //Don't reset mode yet if we need more input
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
                            self.perform_surround_command(&c.to_string(), false);
                        }
                    },
                    InputContext::SurroundSelect { include_bounds } => {
                        self.mode = EditorMode::Normal;
                        self.input_status_message.clear();
                        self.select_surrounding(&c.to_string(), include_bounds);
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
                    InputContext::LeapIncremental { select } => {
                        self.leap_pattern.push(c);
                        self.update_leap_targets();
                        self.update_leap_status(select);
                        if self.leap_targets.len() == 1 {
                            self.jump_to_leap_target(0, select);
                        }
                    },
                    InputContext::SurroundTag => {
                        if c == '>' {
                            self.mode = EditorMode::Normal;
                            self.input_status_message.clear();
                            self.perform_surround_command(&self.surround_tag_buffer.clone(), false);
                        } else {
                            self.surround_tag_buffer.push(c);
                            self.input_status_message = format!("Surround Tag: <{}", self.surround_tag_buffer);
                        }
                    }
                }
                return;
            } else if let Action::Delete(Motion::Char, Direction::Backward) = action {
                if let InputContext::LeapIncremental { select } = context.clone() {
                    if !self.leap_pattern.is_empty() {
                        self.leap_pattern.pop();
                        self.update_leap_targets();
                        self.update_leap_status(select);
                    }
                    return;
                }
            } else if let Action::ClearSelection | Action::Quit = action {
                self.mode = EditorMode::Normal;
                self.status_message = "Cancelled".to_string();
                self.input_status_message.clear();
                self.leap_active = false;
                return;
            } else if let Action::InsertNewline = action {
                 match context.clone() {
                     InputContext::SurroundTag => {
                         self.mode = EditorMode::Normal;
                         self.input_status_message.clear();
                         self.perform_surround_command(&self.surround_tag_buffer.clone(), false);
                         return;
                     }
                     InputContext::LeapIncremental { select } => {
                         if !self.leap_targets.is_empty() {
                             self.jump_to_leap_target(0, select);
                         } else {
                             self.leap_active = false;
                             self.mode = EditorMode::Normal;
                             self.input_status_message.clear();
                         }
                         return;
                     }
                     _ => {}
                 }
            }
            //Ignore other actions while waiting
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

        //Handle Count Mode Input via quick shortcuts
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
        let ext_owned = self
            .file_path
            .as_ref()
            .and_then(|p| p.extension())
            .and_then(|e| e.to_str())
            .map(|s| s.to_string());
        let ext = ext_owned.as_deref();
        
        //Always clear the old tree when switching languages to prevent
        //tree-sitter from using incompatible tree data
        self.tree = None;
        
        if let Some(language) = self.highlight.set_language_for_extension(ext) {
            self.parser_ready = self.parser.set_language(&language).is_ok();
        } else {
            self.parser_ready = false;
        }

        if self.parser_ready {
            self.mark_tree_dirty();
        }

        // Start LSP for this file type
        self.start_lsp_for_extension(ext);
    }

    fn start_lsp_for_extension(&mut self, ext: Option<&str>) {
        // Find LSP config for this extension
        let cfg_idx = match self.lsp.find_config_for_ext(ext) {
            Some(idx) => idx,
            None => {
                // No LSP for this file type - shut down any existing session
                if let Some(session) = self.lsp_session.take() {
                    session.shutdown();
                }
                self.lsp_uri = None;
                self.lsp_diagnostics.clear();
                return;
            }
        };

        // Check if installed
        if !self.lsp.is_installed(cfg_idx) {
            self.set_status_message(format!(
                "LSP {} not installed. Run install command manually.",
                self.lsp.configs[cfg_idx].name
            ));
            // Shut down any existing session since we can't use the right one
            if let Some(session) = self.lsp_session.take() {
                session.shutdown();
            }
            self.lsp_uri = None;
            self.lsp_diagnostics.clear();
            return;
        }

        let cfg = &self.lsp.configs[cfg_idx];
        
        // Get root URI from file path
        let root_uri = self
            .file_path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| format!("file://{}", p.display()))
            .unwrap_or_else(|| "file:///".to_string());

        // Check if we need to restart (different server type)
        let need_restart = match &self.lsp_session {
            Some(sess) => sess.server_name != cfg.name,
            None => true,
        };

        if need_restart {
            // Shut down the old session first
            if let Some(old_session) = self.lsp_session.take() {
                old_session.shutdown();
            }
            self.lsp_diagnostics.clear();
            
            self.lsp_session = match crate::lsp::LspSession::start(cfg, root_uri) {
                Ok(sess) => {
                    self.set_status_message(format!("LSP: {} started", cfg.name));
                    Some(sess)
                }
                Err(e) => {
                    self.set_status_message(format!("LSP start failed: {}", e));
                    None
                }
            };
        }

        // Send didOpen
        if let (Some(sess), Some(path)) = (self.lsp_session.as_mut(), &self.file_path) {
            let uri = format!("file://{}", path.display());
            let lang_id = ext.unwrap_or("plaintext");
            let text = self.buffer.to_string();
            self.lsp_uri = Some(uri.clone());
            self.lsp_version = 1;
            sess.did_open(&uri, lang_id, self.lsp_version, &text);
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

    pub fn apply_modifier_latch(&mut self, mut key: crossterm::event::KeyEvent) -> Option<crossterm::event::KeyEvent> {
        use crossterm::event::{KeyCode, KeyModifiers};
        // Capture latches
        if key.code == KeyCode::Char(' ') && key.modifiers == KeyModifiers::CONTROL {
            self.pending_shift_latch = true;
            return None;
        }
        if key.code == KeyCode::Char('[') && key.modifiers == KeyModifiers::CONTROL {
            self.pending_meta_latch = true;
            return None;
        }

        if self.pending_shift_latch {
            key.modifiers |= KeyModifiers::SHIFT;
            self.pending_shift_latch = false;
        }
        if self.pending_meta_latch {
            key.modifiers |= KeyModifiers::ALT;
            self.pending_meta_latch = false;
        }
        Some(key)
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
                        self.cleanup_before_quit();
                        self.should_quit = true;
                    } else {
                        self.set_status_message("Unsaved changes! Press C-q again to force quit".to_string());
                        self.quit_warning_shown = true;
                    }
                } else {
                    self.cleanup_before_quit();
                    self.should_quit = true;
                }
            }
            Action::ForceQuit => {
                self.cleanup_before_quit();
                self.should_quit = true;
            }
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
                        self.lsp_send_did_save();
                    }
                }
            }
            Action::SaveAs => self.enter_prompt(PromptType::SaveAs),
            Action::Open => {
                if self.pending_open_path.is_some() && self.status_message.contains("Unsaved changes") {
                    if let Some(path) = self.pending_open_path.take() {
                        let result = if path.is_dir() {
                            self.open_directory(path.clone())
                        } else {
                            self.open_with_root(path, true, true)
                        };
                        if let Err(e) = result {
                            self.set_status_message(format!("Error opening: {}", e));
                        } else {
                            self.set_status_message("Opened!".to_string());
                        }
                    }
                } else {
                    self.enter_prompt(PromptType::Open);
                }
            }
            Action::OpenNative => {
                match self.open_native_dialog() {
                    Ok(Some(())) => { /* status set inside */ }
                    Ok(None) => {
                        // cancelled; do nothing
                    }
                    Err(err) => {
                        self.set_status_message(format!("Native dialog failed: {}. Falling back to in-app Open.", err));
                        self.enter_prompt(PromptType::Open);
                    }
                }
            }
            Action::NewFile => self.start_inline_new_file(None),
            Action::NewFolder => self.start_inline_new_folder(None),
            Action::DeleteSelection => self.delete_selection(),
            Action::CopyPath => self.copy_path_selection(),
            Action::CopySelection => self.copy_selection(false),
            Action::CutSelection => self.copy_selection(true),
            Action::PasteSelection => self.paste_selection(),
            Action::OpenInExternal => self.open_in_external(),
            Action::ExplorerReload => self.explorer_reload(),
            Action::ExplorerCollapse => self.explorer_collapse_all(),
            Action::Help => self.set_status_message("C-e/F5:Explorer, F3:Terminal, F4:Errors, ESC fixes some menus".to_string()),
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
                    //Reset to main cursor only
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
            
            Action::Move(motion, direction) => {
                self.move_cursors(motion, direction, false);
                self.ensure_cursor_visible();
            }
            Action::Select(motion, direction) => {
                self.move_cursors(motion, direction, true);
                self.ensure_cursor_visible();
            }
            Action::ScrollUp => {
                if self.show_file_explorer && self.explorer_hovered {
                    // Scroll explorer
                    self.explorer_scroll = self.explorer_scroll.saturating_sub(3);
                } else {
                    self.scroll_viewport(-3);
                }
            }
            Action::ScrollDown => {
                if self.show_file_explorer && self.explorer_hovered {
                    // Scroll explorer
                    let max_scroll = self.explorer_entries.len().saturating_sub(10);
                    self.explorer_scroll = (self.explorer_scroll + 3).min(max_scroll);
                } else {
                    self.scroll_viewport(3);
                }
            }
            Action::CloseTab => {
                self.request_close_tab(self.active_tab_index);
            }
            Action::BlockSelect(motion, direction) => self.block_select(motion, direction),
            Action::AddCursor(motion, direction) => self.add_cursor(motion, direction),
            Action::SelectNextOccurrence => self.select_next_occurrence(),
            Action::SkipNextOccurrence => self.skip_next_occurrence(),
            Action::ExpandSelection => self.expand_selection(),
            Action::ShrinkSelection => self.shrink_selection(),
            Action::MoveLineUp => self.move_line_up(),
            Action::MoveLineDown => self.move_line_down(),
            Action::UndoLastCursor => {
                if self.cursors.len() > 1 {
                    self.cursors.pop();
                    if self.main_cursor_idx >= self.cursors.len() {
                        self.main_cursor_idx = self.cursors.len() - 1;
                    }
                }
            }
            
            Action::InsertChar(c) => {
                self.insert_char(c);
                self.ensure_cursor_visible();
            }
            Action::InsertNewline => {
                self.insert_char('\n');
                self.ensure_cursor_visible();
            }
            Action::InsertTab => {
                let has_selection = self.cursors.iter().any(|c| c.anchor.is_some());
                if has_selection {
                    self.indent(true);
                } else {
                    self.insert_str("    ");
                }
                self.ensure_cursor_visible();
            },
            Action::Delete(motion, direction) => {
                self.delete(motion, direction);
                self.ensure_cursor_visible();
            }
            Action::DeleteTextObject(obj, scope) => {
                self.delete_text_object(obj, scope);
                self.ensure_cursor_visible();
            }
            
            Action::SelectTextObject(obj, scope) => self.select_text_object(obj, scope),
            
            Action::FindChar(dir) => self.mode = EditorMode::WaitingForInput { context: InputContext::FindChar(dir) },
            Action::SelectToChar(dir) => self.mode = EditorMode::WaitingForInput { context: InputContext::SelectToChar(dir) },
            Action::Surround => self.mode = EditorMode::WaitingForInput { context: InputContext::Surround },
            Action::SurroundSelectOuter => self.mode = EditorMode::WaitingForInput { context: InputContext::SurroundSelect { include_bounds: true } },
            
            Action::ForceIndent => self.indent(true),
            Action::ForceDedent | Action::Dedent => self.indent(false),
            
            Action::Repeat => {
                if let Some(last) = self.last_action.clone() {
                    self.perform_action(last);
                }
            }
            Action::NextTab => {
                let total = self.total_tabs();
                if total > 1 {
                    if self.active_tab_index >= total { self.active_tab_index = 0; }
                    let next = (self.active_tab_index + 1) % total;
                    self.switch_to_tab(next);
                }
            }
            Action::PrevTab => {
                let total = self.total_tabs();
                if total > 1 {
                    if self.active_tab_index >= total { self.active_tab_index = 0; }
                    let prev = if self.active_tab_index == 0 { total - 1 } else { self.active_tab_index - 1 };
                    self.switch_to_tab(prev);
                }
            }
            Action::ConfirmSave => {
                if let EditorMode::ConfirmUnsaved { tab_index } = self.mode {
                    let target = tab_index.min(self.total_tabs().saturating_sub(1));
                    if target != self.active_tab_index {
                        self.switch_to_tab(target);
                    }
                    if self.file_path.is_none() {
                        self.mode = EditorMode::Normal;
                        self.handle_action(Action::SaveAs);
                        return;
                    }
                    match self.save() {
                        Ok(_) => {
                            self.modified = false;
                            self.mode = EditorMode::Normal;
                            self.close_tab_immediate(target);
                        }
                        Err(e) => {
                            self.mode = EditorMode::Normal;
                            self.set_status_message(format!("Error saving: {}", e));
                        }
                    }
                }
            }
            Action::ConfirmDontSave => {
                if let EditorMode::ConfirmUnsaved { tab_index } = self.mode {
                    let target = tab_index.min(self.total_tabs().saturating_sub(1));
                    self.mode = EditorMode::Normal;
                    self.close_tab_immediate(target);
                }
            }
            Action::ConfirmCancel => {
                if matches!(self.mode, EditorMode::ConfirmUnsaved { .. }) {
                    self.mode = EditorMode::Normal;
                }
            }
            Action::Leap => self.start_leap(false),
            Action::LeapSelect => self.start_leap(true),
            
            Action::OpenFind => {
                //Populate find_query from selection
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
                //Populate find_query from selection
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
            Action::ToggleFileExplorer => self.toggle_file_explorer(),
            Action::ToggleTerminal => self.toggle_terminal(),
            Action::OpenProblems => self.open_problems_tab(),

            Action::Debug(msg) => {
                if msg == "OpenReplacePrompt" {
                    //Switch to Replace input focus
                    //Save current input to find_query if we are coming from FindForReplace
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
                    //Switch to Find input focus within Replace UI
                    //Save current input to replace_query if we are coming from Replace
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
                    //Update replace_query if currently in Replace mode
                    if let EditorMode::Prompt { ref prompt_type, ref input, .. } = self.mode {
                        if *prompt_type == PromptType::Replace {
                            self.replace_query = input.clone();
                        }
                    }
                    self.replace_all();
                } else if msg == "ReplaceCurrent" {
                    //Update replace_query if currently in Replace mode
                    if let EditorMode::Prompt { ref prompt_type, ref input, .. } = self.mode {
                        if *prompt_type == PromptType::Replace {
                            self.replace_query = input.clone();
                        }
                    }
                    self.replace_current();
                } else if msg == "ShowLspInfo" {
                    let info = if let Some(sess) = &self.lsp_session {
                        format!("LSP: {} | Root: {} | Diagnostics: {}",
                            sess.server_name, sess.root_uri, self.lsp_diagnostics.len())
                    } else {
                        "No LSP server running".to_string()
                    };
                    self.set_status_message(info);
                } else if msg == "Unknown command" {
                    self.set_status_message(msg);
                } else {
                    self.set_status_message(msg);
                }
            }
        }
    }

    //... (Prompt methods omitted for brevity, will include them) ...
    pub fn enter_prompt(&mut self, prompt_type: PromptType) {
        self.enter_prompt_with_base(prompt_type, None);
    }

    pub fn enter_prompt_with_base(&mut self, prompt_type: PromptType, base_override: Option<std::path::PathBuf>) {
        let base_dir = base_override.unwrap_or_else(|| match prompt_type {
            PromptType::SaveAs => self.file_path.as_ref().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_else(|| self.explorer_root.clone()),
            PromptType::Open => self.explorer_root.clone(),
            PromptType::NewFile | PromptType::NewFolder => self.explorer_root.clone(),
            _ => std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from(".")),
        });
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
                "Show LSP Info".to_string(),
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
        //Extract needed data first to avoid borrow checker conflicts
        let (input, prompt_type, base_dir) = if let EditorMode::Prompt { ref input, ref prompt_type, ref base_dir, .. } = self.mode {
            (input.clone(), prompt_type.clone(), base_dir.clone())
        } else {
            return;
        };

        if prompt_type == PromptType::Command {
            let all_commands = vec![
                "Quit", "Force Quit", "Save", "Save As", "Open", "Find", "Replace", 
                "Undo", "Redo", "Copy", "Cut", "Paste", "Select All", "Clear Selection", "Help",
                "Show LSP Info"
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

        if prompt_type == PromptType::Find || prompt_type == PromptType::Replace || prompt_type == PromptType::FindForReplace || prompt_type == PromptType::NewFile || prompt_type == PromptType::NewFolder || prompt_type == PromptType::ContextMenu {
            if let EditorMode::Prompt { completion_options, .. } = &mut self.mode {
                completion_options.clear();
            }
            return;
        }

        //File completion for Open/SaveAs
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
                         //finished = true; //Keep open
                     } else if *prompt_type == PromptType::FindForReplace {
                         self.find_query = input.clone();
                         self.on_find_settings_changed();
                         self.find_next(false);
                         //finished = true; //Keep open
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
                                 "Show LSP Info" => Action::Debug("ShowLspInfo".to_string()),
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
                             //Expand ~ before joining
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
                        //Switch to Replace input focus
                        self.find_query = input.clone();
                        self.on_find_settings_changed();
                        *prompt_type = PromptType::Replace;
                        *input = self.replace_query.clone();
                        *cursor_idx = input.len();
                    }
                    "OpenFindInReplacePrompt" => {
                        //Switch to Find input focus within Replace UI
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

    fn handle_inline_input_action(&mut self, action: Action) {
        let mut finished = false;
        
        if let EditorMode::InlineInput { ref mut input, ref mut cursor_idx, ref input_type, ref base_path } = self.mode {
            match action {
                Action::InsertChar(c) => {
                    input.insert(*cursor_idx, c);
                    *cursor_idx += c.len_utf8();
                }
                Action::Delete(Motion::Char, Direction::Backward) => {
                    if *cursor_idx > 0 {
                        let idx = *cursor_idx;
                        let prev_idx = input[..idx].chars().next_back().map(|c| idx - c.len_utf8()).unwrap_or(0);
                        input.remove(prev_idx);
                        *cursor_idx = prev_idx;
                    }
                }
                Action::Delete(Motion::Char, Direction::Forward) => {
                    if *cursor_idx < input.len() {
                        input.remove(*cursor_idx);
                    }
                }
                Action::Move(Motion::Char, Direction::Left) => {
                    if *cursor_idx > 0 {
                        let idx = *cursor_idx;
                        *cursor_idx = input[..idx].chars().next_back().map(|c| idx - c.len_utf8()).unwrap_or(0);
                    }
                }
                Action::Move(Motion::Char, Direction::Right) => {
                    if *cursor_idx < input.len() {
                        let idx = *cursor_idx;
                        *cursor_idx = input[idx..].chars().next().map(|c| idx + c.len_utf8()).unwrap_or(input.len());
                    }
                }
                Action::Move(Motion::Line, Direction::Backward) => {
                    *cursor_idx = 0;
                }
                Action::Move(Motion::Line, Direction::Forward) => {
                    *cursor_idx = input.len();
                }
                Action::InsertNewline | Action::Quit => {
                    if !input.is_empty() && action == Action::InsertNewline {
                        //Clone data needed after mode exit
                        let full_path = base_path.join(&input);
                        let is_file = *input_type == InlineInputType::NewFile;
                        let result = match input_type {
                            InlineInputType::NewFile => self.create_file_at(full_path.clone()),
                            InlineInputType::NewFolder => self.create_folder_at(full_path.clone()),
                        };
                        
                        //Exit mode before doing other operations
                        self.mode = EditorMode::Normal;
                        self.inline_input_at_index = None;
                        
                        match result {
                            Ok(_) => {
                                self.status_message = format!("{} created", if is_file { "File" } else { "Folder" });
                                self.refresh_explorer();
                                //Open the file if it was a file
                                if is_file {
                                    let _ = self.open_with_root(full_path, false, true);
                                }
                            }
                            Err(e) => {
                                self.status_message = format!("Error: {}", e);
                            }
                        }
                        return;
                    }
                    finished = true;
                }
                Action::ClearSelection => {
                    finished = true;
                }
                _ => {}
            }
        }
        
        if finished {
            self.mode = EditorMode::Normal;
            self.inline_input_at_index = None;
        }
    }

    fn finish_prompt(&mut self, prompt_type: &PromptType, path: std::path::PathBuf) {
        match prompt_type {
             PromptType::SaveAs => {
                 self.file_path = Some(path);
                 self.configure_language_from_path();
                 if let Err(e) = self.save() {
                     self.set_status_message(format!("Error saving: {}", e));
                 } else {
                     self.set_status_message("Saved!".to_string());
                     self.modified = false;
                     self.update_tree();
                 }
             }
             PromptType::Open => {
                 if self.modified {
                     self.set_status_message("Unsaved changes! Press C-q (or C-o) again to override or C-s to save".to_string());
                     self.pending_open_path = Some(path);
                 } else {
                     if path.is_dir() {
                         if let Err(e) = self.open_directory(path.clone()) {
                             self.set_status_message(format!("Error opening folder: {}", e));
                         } else {
                             self.set_status_message("Opened folder".to_string());
                         }
                     } else if let Err(e) = self.open_with_root(path, true, true) {
                         self.set_status_message(format!("Error opening: {}", e));
                     } else {
                         self.set_status_message("Opened!".to_string());
                     }
                 }
             }
             PromptType::NewFile => {
                 if let Err(e) = self.create_file_at(path) {
                     self.set_status_message(format!("Error creating file: {}", e));
                 } else {
                     self.set_status_message("File created".to_string());
                     self.refresh_explorer();
                 }
             }
             PromptType::NewFolder => {
                 if let Err(e) = self.create_folder_at(path) {
                     self.set_status_message(format!("Error creating folder: {}", e));
                 } else {
                     self.set_status_message("Folder created".to_string());
                     self.refresh_explorer();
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

    fn create_folder_at(&self, path: std::path::PathBuf) -> anyhow::Result<()> {
        std::fs::create_dir_all(&path)?;
        Ok(())
    }

    fn create_file_at(&self, path: std::path::PathBuf) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::OpenOptions::new().create(true).write(true).append(true).open(&path)?;
        Ok(())
    }

    pub fn start_inline_new_file(&mut self, at_index: Option<usize>) {
        let base_path = if let Some(idx) = at_index {
            if let Some(entry) = self.explorer_entries.get(idx) {
                if entry.is_dir {
                    entry.path.clone()
                } else {
                    entry.path.parent().unwrap_or(&self.explorer_root).to_path_buf()
                }
            } else {
                self.explorer_root.clone()
            }
        } else {
            self.explorer_root.clone()
        };
        
        self.mode = EditorMode::InlineInput {
            input_type: InlineInputType::NewFile,
            input: String::new(),
            cursor_idx: 0,
            base_path,
        };
        self.inline_input_at_index = at_index;
    }

    pub fn start_inline_new_folder(&mut self, at_index: Option<usize>) {
        let base_path = if let Some(idx) = at_index {
            if let Some(entry) = self.explorer_entries.get(idx) {
                if entry.is_dir {
                    entry.path.clone()
                } else {
                    entry.path.parent().unwrap_or(&self.explorer_root).to_path_buf()
                }
            } else {
                self.explorer_root.clone()
            }
        } else {
            self.explorer_root.clone()
        };
        
        self.mode = EditorMode::InlineInput {
            input_type: InlineInputType::NewFolder,
            input: String::new(),
            cursor_idx: 0,
            base_path,
        };
        self.inline_input_at_index = at_index;
    }

    pub fn context_menu_items(&self) -> Vec<ContextMenuItem> {
        match &self.context_selection {
            Some(sel) if sel.location == ContextLocation::ExplorerEmpty => vec![
                ContextMenuItem { label: "New File", icon: "\u{ea7f}", action: Action::NewFile },
                ContextMenuItem { label: "New Folder", icon: "\u{ea80}", action: Action::NewFolder },
                ContextMenuItem { label: "Reload", icon: "\u{f0453}", action: Action::ExplorerReload },
                ContextMenuItem { label: "Collapse All", icon: "\u{f0aa7}", action: Action::ExplorerCollapse },
                ContextMenuItem { label: "Paste", icon: "", action: Action::PasteSelection },
            ],
            _ => vec![
                ContextMenuItem { label: "New File", icon: "\u{ea7f}", action: Action::NewFile },
                ContextMenuItem { label: "New Folder", icon: "\u{ea80}", action: Action::NewFolder },
                ContextMenuItem { label: "Reload", icon: "\u{f0453}", action: Action::ExplorerReload },
                ContextMenuItem { label: "Collapse All", icon: "\u{f0aa7}", action: Action::ExplorerCollapse },
                ContextMenuItem { label: "Delete", icon: "", action: Action::DeleteSelection },
                ContextMenuItem { label: "Copy", icon: "", action: Action::CopySelection },
                ContextMenuItem { label: "Cut", icon: "", action: Action::CutSelection },
                ContextMenuItem { label: "Paste", icon: "", action: Action::PasteSelection },
                ContextMenuItem { label: "Copy Path", icon: "", action: Action::CopyPath },
                ContextMenuItem { label: "Open Externally", icon: "", action: Action::OpenInExternal },
            ],
        }
    }

    pub fn set_context_menu(&mut self, pos: (u16, u16), selection: ContextSelection) {
        self.context_selection = Some(selection);
        self.context_menu_pos = Some(pos);
        self.context_menu_selected = Some(0);
    }

    pub fn clear_context_menu(&mut self) {
        self.context_menu_pos = None;
        self.context_menu_selected = None;
    }

    pub fn invoke_context_menu_action(&mut self, index: usize) {
        let items = self.context_menu_items();
        if let Some(item) = items.get(index) {
            let at_index = if let Some(sel) = &self.context_selection {
                //Find the index in explorer_entries that matches the selection
                self.explorer_entries.iter().position(|e| e.path == sel.path)
            } else {
                None
            };

            // If invoked from Open dialog, stay in prompt and ask for name in that directory
            if let Some(sel) = &self.context_selection {
                if sel.location == ContextLocation::OpenDialog {
                    self.clear_context_menu();
                    let target_dir = self.context_target_dir();
                    match item.action {
                        Action::NewFile => {
                            self.enter_prompt_with_base(PromptType::NewFile, Some(target_dir));
                        }
                        Action::NewFolder => {
                            self.enter_prompt_with_base(PromptType::NewFolder, Some(target_dir));
                        }
                        Action::ExplorerReload => self.explorer_reload(),
                        Action::ExplorerCollapse => self.explorer_collapse_all(),
                        _ => {}
                    }
                    return;
                }
            }

            self.clear_context_menu();
            match item.action {
                Action::NewFile => {
                    self.start_inline_new_file(at_index);
                }
                Action::NewFolder => {
                    self.start_inline_new_folder(at_index);
                }
                Action::DeleteSelection => self.delete_selection(),
                Action::CopySelection => self.copy_selection(false),
                Action::CutSelection => self.copy_selection(true),
                Action::PasteSelection => self.paste_selection(),
                Action::CopyPath => self.copy_path_selection(),
                Action::OpenInExternal => self.open_in_external(),
                Action::ExplorerReload => self.explorer_reload(),
                Action::ExplorerCollapse => self.explorer_collapse_all(),
                _ => {}
            }
        }
    }

    fn context_target_dir(&self) -> std::path::PathBuf {
        if let Some(sel) = &self.context_selection {
            if sel.is_dir {
                sel.path.clone()
            } else {
                sel.path.parent().unwrap_or(&self.explorer_root).to_path_buf()
            }
        } else {
            self.explorer_root.clone()
        }
    }

    fn delete_selection(&mut self) {
        if let Some(sel) = self.context_selection.clone().or_else(|| self.current_explorer_selection()) {
            let path = sel.path;
            if let Err(e) = if sel.is_dir { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) } {
                self.set_status_message(format!("Delete failed: {}", e));
            } else {
                self.set_status_message("Deleted".to_string());
                self.refresh_explorer();
            }
        } else {
            self.set_status_message("Nothing selected".to_string());
        }
    }

    fn copy_selection(&mut self, cut: bool) {
        if let Some(sel) = self.context_selection.clone().or_else(|| self.current_explorer_selection()) {
            self.fs_clipboard = Some(FsClipboard { paths: vec![sel.path], cut });
            self.set_status_message(if cut { "Cut" } else { "Copied" }.to_string());
        } else {
            self.set_status_message("Nothing selected".to_string());
        }
    }

    fn paste_selection(&mut self) {
        let clipboard = match self.fs_clipboard.clone() {
            Some(c) => c,
            None => {
                self.set_status_message("Clipboard empty".to_string());
                return;
            }
        };

        let target_dir = if let Some(sel) = self.context_selection.clone().or_else(|| self.current_explorer_selection()) {
            if sel.is_dir { sel.path } else { sel.path.parent().unwrap_or(&self.explorer_root).to_path_buf() }
        } else {
            self.explorer_root.clone()
        };

        for path in clipboard.paths.iter() {
            let file_name = match path.file_name() {
                Some(n) => n,
                None => continue,
            };
            let dest = target_dir.join(file_name);
            if let Err(e) = if clipboard.cut {
                std::fs::rename(path, &dest)
            } else if path.is_dir() {
                Self::copy_dir_recursive(path, &dest)
            } else {
                std::fs::copy(path, &dest).map(|_| ())
            } {
                self.set_status_message(format!("Paste failed: {}", e));
                return;
            }
        }

        if clipboard.cut {
            self.fs_clipboard = None;
        }
        self.set_status_message("Pasted".to_string());
        self.refresh_explorer();
    }

    fn copy_path_selection(&mut self) {
        if let Some(sel) = self.context_selection.clone().or_else(|| self.current_explorer_selection()) {
            let path_str = sel.path.to_string_lossy().to_string();
            if let Some(clip) = &mut self.clipboard {
                let _ = clip.set_text(path_str.clone());
            }
            self.internal_clipboard = path_str;
            self.set_status_message("Path copied".to_string());
        } else {
            self.set_status_message("Nothing selected".to_string());
        }
    }

    fn open_in_external(&mut self) {
        if let Some(sel) = self.context_selection.clone().or_else(|| self.current_explorer_selection()) {
            let path = sel.path;
            let is_dir = sel.is_dir || path.is_dir();
            let result = if cfg!(target_os = "windows") {
                if is_dir {
                    std::process::Command::new("explorer").arg(&path).status()
                } else {
                    std::process::Command::new("cmd").args(["/C", "start", "", path.to_string_lossy().as_ref()]).status()
                }
            } else {
                std::process::Command::new("xdg-open").arg(&path).status()
            };

            match result {
                Ok(status) if status.success() => self.set_status_message("Opened externally".to_string()),
                Ok(status) => self.set_status_message(format!("External open failed: status {}", status)),
                Err(e) => self.set_status_message(format!("External open error: {}", e)),
            }
        } else {
            self.set_status_message("Nothing selected".to_string());
        }
    }

    fn current_explorer_selection(&self) -> Option<ContextSelection> {
        self.explorer_entries.get(self.explorer_selected).map(|e| ContextSelection {
            path: e.path.clone(),
            is_dir: e.is_dir,
            location: ContextLocation::Explorer,
        })
    }

    fn open_with_root(&mut self, path: std::path::PathBuf, change_root: bool, new_tab: bool) -> anyhow::Result<()> {
        if change_root {
            if let Some(parent) = path.parent() {
                self.explorer_root = parent.to_path_buf();
                if self.show_file_explorer {
                    self.refresh_explorer();
                }
            }
            self.reset_terminals();
        }

        if let Some(tab_idx) = self.find_tab_by_path(&path) {
            self.switch_to_tab(tab_idx);
            return Ok(());
        }

        let content = std::fs::read_to_string(&path)?;
        let mut doc = DocumentState::default();
        doc.buffer = Rope::from_str(&content);
        doc.file_path = Some(path.clone());
        doc.modified = false;
        doc.cursors = vec![Cursor::new(0)];
        doc.main_cursor_idx = 0;
        doc.undo_stack.clear();
        doc.redo_stack.clear();
        doc.find_matches_dirty = true;
        doc.tree_dirty = true;
        doc.last_tree_update = Instant::now();

        if new_tab {
            self.add_new_tab_from_doc(doc);
        } else {
            self.restore_document(doc);
        }
        self.configure_language_from_path();
        self.modified = false;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.find_matches_dirty = true;
        self.update_tree();
        Ok(())
    }

    fn open_directory(&mut self, dir: std::path::PathBuf) -> anyhow::Result<()> {
        if !dir.is_dir() {
            return Err(anyhow::anyhow!("Not a directory"));
        }
        self.explorer_root = dir;
        if self.show_file_explorer {
            self.refresh_explorer();
        }
        self.file_path = None;
        self.buffer = Rope::from_str("");
        self.cursors = vec![Cursor::new(0)];
        self.main_cursor_idx = 0;
        self.modified = false;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.tabs.clear();
        self.active_tab_index = 0;
        self.reset_terminals();
        self.highlight.clear_language();
        self.parser_ready = false;
        self.tree = None;
        self.find_matches_dirty = true;
        self.update_tree();
        Ok(())
    }

    fn open_native_dialog(&mut self) -> anyhow::Result<Option<()>> {
        let path = Self::run_native_file_dialog()?;
        if let Some(path) = path {
            if path.is_dir() {
                self.open_directory(path.clone())?;
                self.set_status_message("Opened folder".to_string());
            } else {
                self.open_with_root(path, true, true)?;
                self.set_status_message("Opened!".to_string());
            }
            return Ok(Some(()));
        }
        Ok(None)
    }

    fn run_native_file_dialog() -> anyhow::Result<Option<std::path::PathBuf>> {
        #[cfg(target_os = "macos")]
        {
            let script = r#"POSIX path of (choose file with prompt \"Open file or folder\" default location (path to desktop))"#;
            let out = std::process::Command::new("osascript").arg("-e").arg(script).output();
            if let Ok(output) = out {
                if output.status.success() {
                    let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
                    if !s.is_empty() {
                        let p = std::path::PathBuf::from(&s);
                        if p.is_dir() || p.is_file() {
                            return Ok(Some(p));
                        }
                    }
                }
            }
        }

        #[cfg(target_os = "windows")]
        {
            let ps = r#"
Add-Type -AssemblyName System.windows.forms | Out-Null;
$d = New-Object System.Windows.Forms.OpenFileDialog;
$d.CheckFileExists = $false;
$d.ValidateNames = $false;
$d.FileName = "Select a file or folder";
if ($d.ShowDialog() -eq 'OK') { Write-Output $d.FileName }
"#;
            let out = std::process::Command::new("powershell").args(["-NoProfile", "-Command", ps]).output();
            if let Ok(output) = out {
                if output.status.success() {
                    let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
                    if !s.is_empty() {
                        let p = std::path::PathBuf::from(&s);
                        if p.is_dir() || p.is_file() {
                            return Ok(Some(p));
                        }
                    }
                }
            }
        }

        #[cfg(target_os = "linux")]
        {
            let try_cmd = |cmd: &str, args: &[&str]| -> Option<std::path::PathBuf> {
                let output = std::process::Command::new(cmd).args(args).output().ok()?;
                if !output.status.success() {
                    return None;
                }
                let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if s.is_empty() {
                    return None;
                }
                let p = std::path::PathBuf::from(&s);
                if p.is_dir() || p.is_file() {
                    Some(p)
                } else {
                    None
                }
            };

            if let Some(p) = try_cmd("zenity", &["--file-selection", "--filename", "~/"]) {
                return Ok(Some(p));
            }
            if let Some(p) = try_cmd("kdialog", &["--getopenfilename"]) {
                return Ok(Some(p));
            }
        }

        Err(anyhow::anyhow!("No native dialog available"))
    }

    fn copy_dir_recursive(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
        if !dst.exists() {
            fs::create_dir_all(dst)?;
        }
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            let file_type = entry.file_type()?;
            let dest_path = dst.join(entry.file_name());
            if file_type.is_dir() {
                Self::copy_dir_recursive(&entry.path(), &dest_path)?;
            } else {
                fs::copy(entry.path(), dest_path)?;
            }
        }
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
                    let new_col = (*target_col).min(prev_line_len);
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
                    let new_col = (*target_col).min(next_line_len);
                    next_line_start + new_col
                } else { pos }
            }
            (Motion::Line, Direction::Backward) => { //Home
                *preferred_col = None;
                let line_idx = buffer.byte_to_line(pos);
                let line_start = buffer.line_to_byte(line_idx);
                
                //Smart Home: If not at text start, go to text start. If at text start, go to line start.
                let line = buffer.line(line_idx);
                let mut text_start_offset = 0;
                for (i, c) in line.chars().enumerate() {
                    if !c.is_whitespace() {
                        text_start_offset = i;
                        break;
                    }
                    text_start_offset = i + 1;
                }
                //Adjust for byte offset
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
            (Motion::Line, Direction::Forward) => { //End
                *preferred_col = None;
                let line_idx = buffer.byte_to_line(pos);
                let line_end = buffer.line_to_byte(line_idx + 1);
                line_end.saturating_sub(1)
            }
            (Motion::Page, Direction::Backward) => { //PageUp
                let line_idx = buffer.byte_to_line(pos);
                let target_line = line_idx.saturating_sub(20); //Approx page size
                let target_line_start = buffer.line_to_byte(target_line);
                let current_col = pos - buffer.line_to_byte(line_idx);
                let target_line_len = buffer.line(target_line).len_bytes();
                let new_col = current_col.min(target_line_len.saturating_sub(1));
                target_line_start + new_col
            }
            (Motion::Page, Direction::Forward) => { //PageDown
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
        
        //Sort cursors ascending to handle offsets correctly
        self.cursors.sort_by_key(|c| c.head);
        let mut accumulated_offset: isize = 0;
        
        for cursor in &mut self.cursors {
            //Apply accumulated offset
            cursor.head = (cursor.head as isize + accumulated_offset) as usize;
            if let Some(anchor) = cursor.anchor {
                cursor.anchor = Some((anchor as isize + accumulated_offset) as usize);
            }
            
            //Now perform action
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
                //Auto-indent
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
        self.lsp_send_did_change();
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
            
            //No selection, delete based on motion
            match (motion, direction) {
                (Motion::Char, Direction::Backward) => {
                    if cursor.head > 0 {
                        let cur_char_idx = self.buffer.byte_to_char(cursor.head);
                        let prev_char_idx = cur_char_idx.saturating_sub(1);
                        let prev_byte = self.buffer.char_to_byte(prev_char_idx);
                        let removed = cursor.head.saturating_sub(prev_byte);
                        self.buffer.remove(prev_byte..cursor.head);
                        cursor.head = prev_byte;
                        local_offset -= removed as isize;
                    }
                }
                (Motion::Char, Direction::Forward) => {
                    if cursor.head < self.buffer.len_bytes() {
                        let cur_char_idx = self.buffer.byte_to_char(cursor.head);
                        let next_char_idx = cur_char_idx + 1;
                        if next_char_idx <= self.buffer.len_chars() {
                            let next_byte = self.buffer.char_to_byte(next_char_idx);
                            let removed = next_byte.saturating_sub(cursor.head);
                            self.buffer.remove(cursor.head..next_byte);
                            local_offset -= removed as isize;
                        }
                    }
                }
                (Motion::Word, Direction::Backward) => {
                    let mut curr = cursor.head;
                    if curr == 0 { continue; }
                    
                    let prev_char_idx = self.buffer.byte_to_char(curr) - 1;
                    let prev_char = self.buffer.char(prev_char_idx);
                    
                    let new_head = if prev_char.is_whitespace() {
                        //Delete whitespace only
                        while curr > 0 {
                            let p_idx = self.buffer.byte_to_char(curr) - 1;
                            let p = self.buffer.char(p_idx);
                            if !p.is_whitespace() { break; }
                            curr = self.buffer.char_to_byte(p_idx);
                        }
                        curr
                    } else {
                        //Delete word (alphanumeric or other)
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
                         //Delete whitespace
                         while curr < len {
                             let c_idx = self.buffer.byte_to_char(curr);
                             let ch = self.buffer.char(c_idx);
                             if !ch.is_whitespace() { break; }
                             curr += ch.len_utf8();
                         }
                         curr
                     } else {
                         //Delete word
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
        //Simple merge: if cursors overlap or are identical, merge them.
        //For now, just remove duplicates.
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
        //Copy from main cursor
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
        self.delete(Motion::Char, Direction::Backward); //Delete selection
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

    //Stubs for new actions
    fn block_select(&mut self, motion: Motion, direction: Direction) {
        match (motion, direction) {
            (Motion::Char, Direction::Right) | (Motion::Char, Direction::Left) | 
            (Motion::Word, Direction::Right) | (Motion::Word, Direction::Left) => {
                 //Expand block horizontally
                 for cursor in &mut self.cursors {
                     if cursor.anchor.is_none() {
                         cursor.anchor = Some(cursor.head);
                     }
                     cursor.head = Self::move_position(&self.buffer, cursor.head, motion, direction, &mut cursor.preferred_column);
                 }
                 self.merge_cursors();
            }
            (Motion::Line, Direction::Up) | (Motion::Line, Direction::Down) => {
                //Vertical block select -> Add cursor
                self.add_cursor(motion, direction);
            }
            (Motion::Paragraph, Direction::Down) => {
                //Add cursors to all lines in paragraph
                let main_cursor = self.cursors[self.main_cursor_idx].clone();
                let start_line = self.buffer.byte_to_line(main_cursor.head);
                let mut curr_line = start_line + 1;
                
                while curr_line < self.buffer.len_lines() {
                    let line = self.buffer.line(curr_line);
                    if line.chars().all(|c| c.is_whitespace()) { break; }
                    
                    //Add cursor at same column
                    let mut new_cursor = main_cursor.clone();
                    //Calculate target pos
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
                 //Add cursors up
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
        //Add cursor above/below main cursor
        let main_cursor = self.cursors[self.main_cursor_idx].clone();
        let mut new_cursor = main_cursor.clone();
        
        match motion {
            Motion::Line => {
                //Same column
                new_cursor.head = Self::move_position(&self.buffer, new_cursor.head, Motion::Line, direction, &mut new_cursor.preferred_column);
            }
            Motion::Word => {
                //Snap to word start
                //First move line up/down
                let line_idx = self.buffer.byte_to_line(new_cursor.head);
                let target_line_idx = match direction {
                    Direction::Up => if line_idx > 0 { line_idx - 1 } else { line_idx },
                    Direction::Down => if line_idx < self.buffer.len_lines() - 1 { line_idx + 1 } else { line_idx },
                    _ => line_idx,
                };
                
                if target_line_idx != line_idx {
                    //Find word start on target line closest to current column?
                    //Or just first word?
                    //"Snaps to Word Start on prev line"
                    //Usually means finding the word start that is vertically aligned or closest.
                    //Let's just use move_position logic but reset preferred column?
                    //Actually, let's try to find a word start near the current column.
                    let target_line_start = self.buffer.line_to_byte(target_line_idx);
                    
                    //Now find word start backward from there?
                    //Or just use the position?
                    //Let's use move_position(Line) then move to Word Start?
                    let pos = Self::move_position(&self.buffer, new_cursor.head, Motion::Line, direction, &mut new_cursor.preferred_column);
                    
                    //Now snap to word start
                    //Check if we are at word start. If not, move backward to word start.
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
        //If no selection, select word under main cursor
        let main_cursor = self.cursors[self.main_cursor_idx].clone();
        let (start, end) = if let Some(anchor) = main_cursor.anchor {
            (anchor.min(main_cursor.head), anchor.max(main_cursor.head))
        } else {
            //Select word under cursor
            let mut start = main_cursor.head;
            let mut end = main_cursor.head;
            //Expand start
            while start > 0 {
                let prev = self.buffer.char(self.buffer.byte_to_char(start) - 1);
                if !prev.is_alphanumeric() && prev != '_' { break; }
                start -= prev.len_utf8();
            }
            //Expand end
            while end < self.buffer.len_bytes() {
                let next = self.buffer.char(self.buffer.byte_to_char(end));
                if !next.is_alphanumeric() && next != '_' { break; }
                end += next.len_utf8();
            }
            
            if start < end {
                self.cursors[self.main_cursor_idx].anchor = Some(start);
                self.cursors[self.main_cursor_idx].head = end;
                return; //Just selected the word, don't find next yet
            } else {
                return; //Nothing to select
            }
        };
        
        let search_str = self.buffer.slice(start..end).to_string();
        if search_str.is_empty() { return; }
        
        //Find next occurrence after the last cursor
        let last_cursor = self.cursors.last().unwrap();
        let search_start = last_cursor.head.max(last_cursor.anchor.unwrap_or(last_cursor.head));
        
        let remaining = self.buffer.slice(search_start..);
        //Simple string search (ropey doesn't have find, convert to string or iterator)
        //For efficiency, maybe just search chunk by chunk or convert reasonable amount
        //For now, convert to string (might be slow for huge files)
        //TODO: Optimize search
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

    fn skip_next_occurrence(&mut self) {
        if self.cursors.is_empty() {
            return;
        }
        // Remove current selection if any (prefer dropping main cursor)
        if self.cursors.len() > 1 {
            self.cursors.remove(self.main_cursor_idx);
            if self.main_cursor_idx >= self.cursors.len() {
                self.main_cursor_idx = self.cursors.len().saturating_sub(1);
            }
            // Move to next based on last cursor after removal
            self.select_next_occurrence();
            return;
        }

        // Single selection: move it to the next occurrence instead of clearing it
        let (start, end) = {
            let cur = &self.cursors[self.main_cursor_idx];
            if let Some(anchor) = cur.anchor {
                (anchor.min(cur.head), anchor.max(cur.head))
            } else {
                // If no selection yet, first select the word under cursor
                self.select_next_occurrence();
                return;
            }
        };

        if let Some((next_start, next_end)) = self.find_next_occurrence_range(start, end) {
            let cur = &mut self.cursors[self.main_cursor_idx];
            cur.anchor = Some(next_start);
            cur.head = next_end;
            cur.preferred_column = None;
        }
    }

    fn find_next_occurrence_range(&self, start: usize, end: usize) -> Option<(usize, usize)> {
        if start >= end || end > self.buffer.len_bytes() {
            return None;
        }
        let needle = self.buffer.slice(start..end).to_string();
        if needle.is_empty() {
            return None;
        }
        let search_start = end;
        let remaining = self.buffer.slice(search_start..);
        let remaining_str = remaining.to_string();
        remaining_str.find(&needle).map(|idx| {
            let s = search_start + idx;
            (s, s + needle.len())
        })
    }

    fn expand_selection(&mut self) {
        if self.cursors.is_empty() {
            return;
        }
        let text = self.buffer.to_string();
        let (head, anchor_opt) = {
            let cur = &self.cursors[self.main_cursor_idx];
            (cur.head, cur.anchor)
        };

        let (start, end) = anchor_opt.map(|a| (a.min(head), a.max(head))).unwrap_or((head, head));

        let new_range = if start == end {
            self.word_bounds(head)
        } else {
            let (line_start, line_end) = self.line_bounds(head, &text);
            if start > line_start || end < line_end {
                (line_start, line_end)
            } else {
                let (para_start, para_end) = self.paragraph_bounds(head, &text);
                if start > para_start || end < para_end {
                    (para_start, para_end)
                } else {
                    (0, text.len())
                }
            }
        };

        let cur = &mut self.cursors[self.main_cursor_idx];
        cur.anchor = Some(new_range.0);
        cur.head = new_range.1;
        cur.preferred_column = None;
    }

    fn shrink_selection(&mut self) {
        if self.cursors.is_empty() {
            return;
        }
        let (head, has_anchor) = {
            let cur = &self.cursors[self.main_cursor_idx];
            (cur.head, cur.anchor.is_some())
        };
        if !has_anchor {
            return;
        }
        let (word_start, word_end) = self.word_bounds(head);
        let cur = &mut self.cursors[self.main_cursor_idx];
        if word_start == word_end {
            cur.anchor = None;
        } else {
            cur.anchor = Some(word_start);
            cur.head = word_end;
        }
        cur.preferred_column = None;
    }

    fn word_bounds(&self, byte_idx: usize) -> (usize, usize) {
        let mut start = byte_idx;
        let mut end = byte_idx;
        while start > 0 {
            let prev_char_idx = self.buffer.byte_to_char(start).saturating_sub(1);
            let prev = self.buffer.char(prev_char_idx);
            if !prev.is_alphanumeric() && prev != '_' { break; }
            start -= prev.len_utf8();
        }
        while end < self.buffer.len_bytes() {
            let next = self.buffer.char(self.buffer.byte_to_char(end));
            if !next.is_alphanumeric() && next != '_' { break; }
            end += next.len_utf8();
        }
        (start, end)
    }

    fn line_bounds(&self, byte_idx: usize, text: &str) -> (usize, usize) {
        let start = text[..byte_idx].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let end = text[byte_idx..].find('\n').map(|i| byte_idx + i).unwrap_or(text.len());
        (start, end)
    }

    fn paragraph_bounds(&self, byte_idx: usize, text: &str) -> (usize, usize) {
        let before = &text[..byte_idx];
        let after = &text[byte_idx..];
        let para_start = before.rfind("\n\n").map(|i| i + 2).unwrap_or(0);
        let para_end = after.find("\n\n").map(|i| byte_idx + i).unwrap_or(text.len());
        (para_start, para_end)
    }

    fn move_line_up(&mut self) {
        self.move_line_internal(true);
    }

    fn move_line_down(&mut self) {
        self.move_line_internal(false);
    }

    fn move_line_internal(&mut self, up: bool) {
        if self.cursors.is_empty() {
            return;
        }
        let text = self.buffer.to_string();
        let head = self.cursors[self.main_cursor_idx].head;
        let (cur_start, _cur_end, cur_end_with_nl) = {
            let start = text[..head].rfind('\n').map(|i| i + 1).unwrap_or(0);
            let end = text[head..].find('\n').map(|i| head + i).unwrap_or(text.len());
            let end_with_nl = if end < text.len() { end + 1 } else { end };
            (start, end, end_with_nl)
        };

        if up {
            if cur_start == 0 { return; }
            let prev_start = text[..cur_start - 1].rfind('\n').map(|i| i + 1).unwrap_or(0);
            let prev_end_with_nl = cur_start;
            let prev_line = &text[prev_start..prev_end_with_nl];
            let cur_line = &text[cur_start..cur_end_with_nl];
            let new_text = format!("{}{}{}{}", &text[..prev_start], cur_line, prev_line, &text[cur_end_with_nl..]);
            let offset_in_line = head.saturating_sub(cur_start);
            let new_head = prev_start + offset_in_line;
            self.buffer = Rope::from_str(&new_text);
            self.cursors = vec![Cursor::new(new_head)];
            self.main_cursor_idx = 0;
        } else {
            if cur_end_with_nl >= text.len() { return; }
            let next_end = text[cur_end_with_nl..].find('\n').map(|i| cur_end_with_nl + i).unwrap_or(text.len());
            let next_end_with_nl = if next_end < text.len() { next_end + 1 } else { next_end };
            let next_line = &text[cur_end_with_nl..next_end_with_nl];
            let cur_line = &text[cur_start..cur_end_with_nl];
            let new_text = format!("{}{}{}{}", &text[..cur_start], next_line, cur_line, &text[next_end_with_nl..]);
            let offset_in_line = head.saturating_sub(cur_start);
            let new_head = cur_start + next_line.len() + offset_in_line;
            self.buffer = Rope::from_str(&new_text);
            self.cursors = vec![Cursor::new(new_head)];
            self.main_cursor_idx = 0;
        }
        self.modified = true;
        self.mark_tree_dirty();
    }

    fn get_text_object_range(&self, pos: usize, obj: TextObject, scope: SelectionScope) -> (usize, usize) {
        match obj {
            TextObject::Word => {
                //Simple word selection
                let mut start = pos;
                let mut end = pos;
                //Expand start
                while start > 0 {
                    let prev_char_idx = self.buffer.byte_to_char(start) - 1;
                    let prev = self.buffer.char(prev_char_idx);
                    if !prev.is_alphanumeric() && prev != '_' { break; }
                    start = self.buffer.char_to_byte(prev_char_idx);
                }
                //Expand end
                while end < self.buffer.len_bytes() {
                    let next = self.buffer.char(self.buffer.byte_to_char(end));
                    if !next.is_alphanumeric() && next != '_' { break; }
                    end += next.len_utf8();
                }
                
                if scope == SelectionScope::Around {
                    //Include trailing whitespace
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
                    //Exclude newline
                    if end > start {
                        let last_char = self.buffer.char(self.buffer.byte_to_char(end - 1));
                        if last_char == '\n' {
                            end -= 1;
                        }
                    }
                    //Trim leading whitespace
                    let line = self.buffer.slice(start..end);
                    let line_str = line.to_string();
                    let leading_ws = line_str.chars().take_while(|c| c.is_whitespace()).count();
                    let new_start = start + line_str.chars().take(leading_ws).map(|c| c.len_utf8()).sum::<usize>();

                    let trailing_ws = line_str.chars().rev().take_while(|c| c.is_whitespace()).count();
                    let new_end = end - line_str.chars().rev().take(trailing_ws).map(|c| c.len_utf8()).sum::<usize>();
                    
                    if new_start < new_end {
                        (new_start, new_end)
                    } else {
                        (start, end) //Fallback
                    }
                } else {
                    (start, end)
                }
            }
            TextObject::IndentBlock => {
                //Find block with same or higher indent
                let line_idx = self.buffer.byte_to_line(pos);
                let get_indent = |idx: usize| -> usize {
                    let line = self.buffer.line(idx);
                    line.chars().take_while(|c| c.is_whitespace() && *c != '\n').count()
                };
                
                let base_indent = get_indent(line_idx);
                let mut start_line = line_idx;
                let mut end_line = line_idx;
                
                //Search up
                while start_line > 0 {
                    let prev_line = start_line - 1;
                    let line = self.buffer.line(prev_line);
                    if line.len_chars() == 1 && line.char(0) == '\n' { break; } //Empty line break
                    if get_indent(prev_line) < base_indent { 
                        if scope == SelectionScope::Around { start_line = prev_line; }
                        break; 
                    }
                    start_line = prev_line;
                }
                
                //Search down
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
                //Simple tag matching <tag>...</tag>
                //Search backward for <
                let mut start = pos;
                let mut found_start = false;
                while start > 0 {
                    let c = self.buffer.char(self.buffer.byte_to_char(start));
                    if c == '<' { found_start = true; break; }
                    start -= c.len_utf8();
                }
                
                if found_start {
                    //Search forward for >
                    let mut end = pos;
                    let mut found_end = false;
                    while end < self.buffer.len_bytes() {
                        let c = self.buffer.char(self.buffer.byte_to_char(end));
                        if c == '>' { found_end = true; end += c.len_utf8(); break; }
                        end += c.len_utf8();
                    }
                    
                    if found_end {
                        if scope == SelectionScope::Inner {
                            //Exclude tags
                            //Find first > after start
                            let mut inner_start = start;
                            while inner_start < end {
                                let c = self.buffer.char(self.buffer.byte_to_char(inner_start));
                                inner_start += c.len_utf8();
                                if c == '>' { break; }
                            }
                            
                            //Find last < before end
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
                                (start + 1, end - 1) //Fallback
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
                
                //Adjust cursor
                cursor.anchor = Some(start);
                cursor.head = end + open_s.len() + close_s.len();
            }
        }
        self.modified = true;
        self.mark_tree_dirty();
        self.merge_cursors();
    }

    fn perform_surround_command(&mut self, key: &str, include_bounds: bool) {
        let has_selection = self.cursors.iter().any(|c| c.anchor.is_some());

        match key {
            "t" | "T" => {
                if has_selection {
                    self.apply_try_catch(key == "T");
                }
            }
            "i" | "I" => {
                if has_selection {
                    self.apply_if_else(key == "I");
                }
            }
            _ => {
                if has_selection {
                    self.surround_tag(key);
                } else {
                    self.select_surrounding(key, include_bounds);
                }
            }
        }
    }

    fn select_surrounding(&mut self, key: &str, include_bounds: bool) {
        let (open, close) = self.surround_pair(key);
        let text = self.buffer.to_string();
        let cur = &self.cursors[self.main_cursor_idx];
        let pos = cur.head.min(text.len());
        if let Some((start, end)) = Self::find_surrounding_bounds(&text, pos, open, close) {
            let (sel_start, sel_end) = if include_bounds {
                (start, end)
            } else {
                (start + open.len_utf8(), end.saturating_sub(close.len_utf8()))
            };
            if sel_start <= sel_end {
                let c = &mut self.cursors[self.main_cursor_idx];
                c.anchor = Some(sel_start);
                c.head = sel_end;
            }
            return;
        }
        // If not found with cursor inside, try forward search for the next pair
        if let Some((start, end)) = Self::find_next_surrounding_bounds(&text, pos, open, close) {
            let (sel_start, sel_end) = if include_bounds {
                (start, end)
            } else {
                (start + open.len_utf8(), end.saturating_sub(close.len_utf8()))
            };
            if sel_start <= sel_end {
                let c = &mut self.cursors[self.main_cursor_idx];
                c.anchor = Some(sel_start);
                c.head = sel_end;
            }
        }
    }

    fn surround_pair(&self, key: &str) -> (char, char) {
        if key.chars().count() == 1 {
            let c = key.chars().next().unwrap();
            match c {
                '(' | ')' => ('(', ')'),
                '[' | ']' => ('[', ']'),
                '{' | '}' => ('{', '}'),
                '<' | '>' => ('<', '>'),
                '"' => ('"', '"'),
                '\'' => ('\'', '\''),
                '`' => ('`', '`'),
                _ => (c, c),
            }
        } else {
            ('<', '>')
        }
    }

    fn find_surrounding_bounds(text: &str, pos: usize, open: char, close: char) -> Option<(usize, usize)> {
        let symmetric = open == close;
        if symmetric {
            // Find nearest same-quote pair around cursor
            let left = text[..pos].rfind(open)?;
            let right_rel = text[pos..].find(close)?;
            let right = pos + right_rel + close.len_utf8();
            if right > left { return Some((left, right)); }
            return None;
        }

        //Find matching open to the left with nesting
        let mut depth = 0;
        let mut open_idx = None;
        for (i, ch) in text[..pos].char_indices().rev() {
            if ch == close {
                depth += 1;
            } else if ch == open {
                if depth == 0 {
                    open_idx = Some(i);
                    break;
                } else {
                    depth -= 1;
                }
            }
        }
        let open_idx = open_idx?;

        //Find matching close to the right starting at open_idx
        let mut depth = 0;
        let mut close_idx = None;
        let mut iter = text.char_indices();
        while let Some((i, ch)) = iter.next() {
            if i < open_idx {
                continue;
            }
            if ch == open {
                depth += 1;
            } else if ch == close {
                depth -= 1;
                if depth == 0 {
                    close_idx = Some(i + ch.len_utf8());
                    break;
                }
            }
        }
        close_idx.map(|c| (open_idx, c))
    }

    fn find_next_surrounding_bounds(text: &str, pos: usize, open: char, close: char) -> Option<(usize, usize)> {
        let symmetric = open == close;
        if symmetric {
            let start = text[pos..].find(open)? + pos;
            let end_rel = text[start + open.len_utf8()..].find(close)?;
            let end = start + open.len_utf8() + end_rel + close.len_utf8();
            return Some((start, end));
        }
        let mut depth = 0usize;
        let mut open_idx = None;
        let mut iter = text.char_indices().skip_while(|(i, _)| *i < pos);
        while let Some((i, ch)) = iter.next() {
            if ch == open {
                if depth == 0 { open_idx = Some(i); }
                depth += 1;
            } else if ch == close && depth > 0 {
                depth -= 1;
                if depth == 0 {
                    let start = open_idx?;
                    return Some((start, i + ch.len_utf8()));
                }
            }
        }
        None
    }

    fn apply_try_catch(&mut self, store_var: bool) {
        let lang = self.current_language_kind();
        let mut new_cursors = Vec::new();
        self.prepare_snapshot(SnapshotKind::Other);
        let mut selections: Vec<(usize, usize)> = self
            .cursors
            .iter()
            .filter_map(|c| c.anchor.map(|a| (a.min(c.head), a.max(c.head))))
            .collect();
        selections.sort_by(|a, b| b.0.cmp(&a.0)); //process from end

        for (start, end) in selections {
            let sel = self.buffer.slice(start..end).to_string();
            let indent = self.line_indent_at(start);

            let (wrapped, cursor_offset) = match lang {
                LanguageKind::Python => self.try_template_python(&sel, &indent, store_var),
                LanguageKind::CLike => self.try_template_clike(&sel, &indent, store_var),
                LanguageKind::Other => self.try_template_clike(&sel, &indent, store_var),
            };

            self.buffer.remove(start..end);
            self.buffer.insert(start, &wrapped);
            new_cursors.push(start + cursor_offset);
        }

        if let Some(&head) = new_cursors.first() {
            self.cursors = vec![Cursor::new(head)];
            self.main_cursor_idx = 0;
        }
        self.modified = true;
        self.mark_tree_dirty();
    }

    fn apply_if_else(&mut self, with_else: bool) {
        let lang = self.current_language_kind();
        let mut new_cursors = Vec::new();
        self.prepare_snapshot(SnapshotKind::Other);
        let mut selections: Vec<(usize, usize)> = self
            .cursors
            .iter()
            .filter_map(|c| c.anchor.map(|a| (a.min(c.head), a.max(c.head))))
            .collect();
        selections.sort_by(|a, b| b.0.cmp(&a.0));

        for (start, end) in selections {
            let sel = self.buffer.slice(start..end).to_string();
            let indent = self.line_indent_at(start);
            let (wrapped, cursor_offset) = match lang {
                LanguageKind::Python => self.if_template_python(&sel, &indent, with_else),
                LanguageKind::CLike => self.if_template_clike(&sel, &indent, with_else),
                LanguageKind::Other => self.if_template_clike(&sel, &indent, with_else),
            };
            self.buffer.remove(start..end);
            self.buffer.insert(start, &wrapped);
            new_cursors.push(start + cursor_offset);
        }

        if let Some(&head) = new_cursors.first() {
            self.cursors = vec![Cursor::new(head)];
            self.main_cursor_idx = 0;
        }
        self.modified = true;
        self.mark_tree_dirty();
    }

    fn line_indent_at(&self, byte_idx: usize) -> String {
        let line_start = self.buffer.line_to_byte(self.buffer.byte_to_line(byte_idx));
        let line = self.buffer.line(self.buffer.byte_to_line(byte_idx)).to_string();
        let upto = byte_idx - line_start;
        line.chars()
            .take_while(|c| c.is_whitespace())
            .take(upto)
            .collect()
    }

    fn indent_block(&self, text: &str, base: &str, extra: &str) -> String {
        text.lines()
            .map(|l| format!("{}{}{}\n", base, extra, l))
            .collect::<String>()
    }

    fn try_template_python(&self, body: &str, indent: &str, store_var: bool) -> (String, usize) {
        let mut out = String::new();
        out.push_str(indent);
        out.push_str("try:\n");
        let body_block = self.indent_block(body, indent, "    ");
        out.push_str(&body_block);
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(indent);
        if store_var {
            out.push_str("except Exception as e:\n");
        } else {
            out.push_str("except:\n");
        }
        let cursor_offset = out.len();
        out.push_str(indent);
        out.push_str("    ");
        (out, cursor_offset)
    }

    fn try_template_clike(&self, body: &str, indent: &str, store_var: bool) -> (String, usize) {
        let mut out = String::new();
        out.push_str(indent);
        out.push_str("try {\n");
        let body_block = self.indent_block(body, indent, "    ");
        out.push_str(&body_block);
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(indent);
        out.push_str("}\n");
        out.push_str(indent);
        if store_var {
            out.push_str("catch (auto e) {\n");
        } else {
            out.push_str("catch () {\n");
        }
        let cursor_offset = out.len();
        out.push_str(indent);
        out.push_str("    \n");
        out.push_str(indent);
        out.push_str("}\n");
        (out, cursor_offset)
    }

    fn if_template_python(&self, body: &str, indent: &str, with_else: bool) -> (String, usize) {
        let mut out = String::new();
        out.push_str(indent);
        out.push_str("if :\n");
        let cursor_offset = out.len() - 2; // position after "if "
        let body_block = self.indent_block(body, indent, "    ");
        out.push_str(&body_block);
        if !out.ends_with('\n') {
            out.push('\n');
        }
        if with_else {
            out.push_str(indent);
            out.push_str("else:\n");
            out.push_str(indent);
            out.push_str("    \n");
        }
        (out, cursor_offset)
    }

    fn if_template_clike(&self, body: &str, indent: &str, with_else: bool) -> (String, usize) {
        let mut out = String::new();
        out.push_str(indent);
        out.push_str("if () {\n");
        let cursor_offset = out.len() - 2; // inside parentheses
        let body_block = self.indent_block(body, indent, "    ");
        out.push_str(&body_block);
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(indent);
        out.push_str("}\n");
        if with_else {
            out.push_str(indent);
            out.push_str("else {\n");
            out.push_str(indent);
            out.push_str("    \n");
            out.push_str(indent);
            out.push_str("}\n");
        }
        (out, cursor_offset)
    }

    fn current_language_kind(&self) -> LanguageKind {
        if let Some(path) = &self.file_path {
            if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                let ext = ext.to_ascii_lowercase();
                if matches!(ext.as_str(), "py" | "pyw") {
                    return LanguageKind::Python;
                }
                if matches!(ext.as_str(), "c" | "cpp" | "cxx" | "cc" | "h" | "hpp" | "rs" | "java" | "js" | "ts" | "tsx" | "cs" | "go" | "kt" | "swift" | "m" | "mm") {
                    return LanguageKind::CLike;
                }
            }
        }
        LanguageKind::Other
    }

    fn start_leap(&mut self, select: bool) {
        self.leap_pattern.clear();
        self.leap_targets.clear();
        self.leap_select = select;
        self.leap_active = true;
        self.update_leap_targets();
        self.mode = EditorMode::WaitingForInput { context: InputContext::LeapIncremental { select } };
        self.update_leap_status(select);
    }

    fn update_leap_targets(&mut self) {
        self.leap_targets.clear();
        if self.leap_pattern.is_empty() {
            return;
        }
        for range in &self.visible_ranges {
            let slice = self.buffer.slice(range.clone()).to_string();
            let mut offset = 0;
            while let Some(idx) = slice[offset..].find(&self.leap_pattern) {
                let abs = range.start + offset + idx;
                self.leap_targets.push(abs);
                offset += idx + self.leap_pattern.len().max(1);
            }
        }
    }

    fn update_leap_status(&mut self, select: bool) {
        if !self.leap_active {
            return;
        }
        self.input_status_message = format!("Leap{}: {} ({})", if select { " Select" } else { "" }, self.leap_pattern, self.leap_targets.len());
        if self.leap_targets.is_empty() && !self.leap_pattern.is_empty() {
            self.leap_active = false;
            self.mode = EditorMode::Normal;
            self.input_status_message.clear();
        }
    }

    fn jump_to_leap_target(&mut self, idx: usize, select: bool) {
        if let Some(&pos) = self.leap_targets.get(idx) {
            let cur = &mut self.cursors[self.main_cursor_idx];
            if select {
                cur.anchor.get_or_insert(cur.head);
            } else {
                cur.anchor = None;
            }
            cur.head = pos;
        }
        self.leap_active = false;
        self.mode = EditorMode::Normal;
        self.input_status_message.clear();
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
        self.lsp_poll();
    }

    fn lsp_poll(&mut self) {
        let mut diagnostics_changed = false;
        if let Some(sess) = &self.lsp_session {
            for ev in sess.poll_events() {
                match ev {
                    crate::lsp::LspEvent::Diagnostics { uri, diagnostics } => {
                        if Some(&uri) == self.lsp_uri.as_ref() {
                            self.lsp_diagnostics = diagnostics;
                            diagnostics_changed = true;
                        }
                    }
                    crate::lsp::LspEvent::Log(msg) => {
                        self.set_status_message(msg);
                    }
                }
            }
        }
        if diagnostics_changed {
            self.update_problems_display();
        }
    }

    fn lsp_send_did_change(&mut self) {
        if let Some(sess) = self.lsp_session.as_mut() {
            if let Some(uri) = self.lsp_uri.clone() {
                self.lsp_version = self.lsp_version.saturating_add(1);
                let text = self.buffer.to_string();
                sess.did_change(&uri, self.lsp_version, &text);
            }
        }
    }

    fn lsp_send_did_save(&mut self) {
        if let Some(sess) = self.lsp_session.as_mut() {
            if let Some(uri) = self.lsp_uri.clone() {
                let text = self.buffer.to_string();
                sess.did_save(&uri, &text);
            }
        }
    }

    fn cleanup_before_quit(&mut self) {
        // Shutdown LSP session cleanly
        if let Some(session) = self.lsp_session.take() {
            session.shutdown();
        }
        // PTY processes will be cleaned up when EditorState is dropped
        self.terminal_ptys.clear();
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
        sorted_lines.sort_unstable_by(|a, b| b.cmp(a)); //Descending
        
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

    //File Explorer methods
    pub fn toggle_file_explorer(&mut self) {
        self.show_file_explorer = !self.show_file_explorer;
        if self.show_file_explorer {
            self.refresh_explorer();
        }
    }

    pub fn refresh_explorer(&mut self) {
        self.explorer_entries = self.build_explorer_entries(&self.explorer_root.clone(), 0);
    }

    fn build_explorer_entries(&self, dir: &std::path::Path, depth: usize) -> Vec<ExplorerEntry> {
        let mut entries = Vec::new();
        
        if let Ok(read_dir) = std::fs::read_dir(dir) {
            let mut dirs: Vec<_> = Vec::new();
            let mut files: Vec<_> = Vec::new();
            
            for entry in read_dir.flatten() {
                if let Ok(name) = entry.file_name().into_string() {
                    //Skip hidden files
                    if name.starts_with('.') {
                        continue;
                    }
                    let path = entry.path();
                    let is_dir = path.is_dir();
                    
                    let explorer_entry = ExplorerEntry {
                        name,
                        path,
                        is_dir,
                        depth,
                        expanded: false,
                    };
                    
                    if is_dir {
                        dirs.push(explorer_entry);
                    } else {
                        files.push(explorer_entry);
                    }
                }
            }
            
            //Sort directories and files separately
            dirs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
            
            //Directories first, then files
            entries.extend(dirs);
            entries.extend(files);
        }
        
        entries
    }

    pub fn explorer_select_next(&mut self) {
        if !self.explorer_entries.is_empty() {
            self.explorer_selected = (self.explorer_selected + 1).min(self.explorer_entries.len() - 1);
        }
    }

    pub fn explorer_select_prev(&mut self) {
        if self.explorer_selected > 0 {
            self.explorer_selected -= 1;
        }
    }

    pub fn explorer_toggle_or_open(&mut self) {
        if self.explorer_selected < self.explorer_entries.len() {
            let entry = self.explorer_entries[self.explorer_selected].clone();
            if entry.is_dir {
                //Toggle directory expansion
                self.explorer_entries[self.explorer_selected].expanded = !entry.expanded;
                
                if self.explorer_entries[self.explorer_selected].expanded {
                    //Insert children after current entry
                    let children = self.build_explorer_entries(&entry.path, entry.depth + 1);
                    let insert_pos = self.explorer_selected + 1;
                    for (i, child) in children.into_iter().enumerate() {
                        self.explorer_entries.insert(insert_pos + i, child);
                    }
                } else {
                    //Remove all children (entries with greater depth)
                    let current_depth = entry.depth;
                    let mut remove_count = 0;
                    for i in (self.explorer_selected + 1)..self.explorer_entries.len() {
                        if self.explorer_entries[i].depth > current_depth {
                            remove_count += 1;
                        } else {
                            break;
                        }
                    }
                    for _ in 0..remove_count {
                        self.explorer_entries.remove(self.explorer_selected + 1);
                    }
                }
            } else {
                //Open file
                if let Err(e) = self.open_with_root(entry.path, false, true) {
                    self.status_message = format!("Error opening: {}", e);
                } else {
                    self.status_message = "Opened!".to_string();
                }
            }
        }
    }

    pub fn explorer_collapse_all(&mut self) {
        //Collapse all directories, keeping only depth 0 entries
        self.explorer_entries.retain(|e| e.depth == 0);
        for entry in &mut self.explorer_entries {
            entry.expanded = false;
        }
        self.explorer_selected = 0;
    }

    pub fn explorer_reload(&mut self) {
        self.refresh_explorer();
    }

    //Terminal methods
    pub fn toggle_terminal(&mut self) {
        self.show_terminal = !self.show_terminal;
        self.terminal_focused = self.show_terminal;
        
        //Start PTY for active tab if not started
        if self.show_terminal {
            self.ensure_terminal_pty(self.terminal_active_tab);
        }
    }

    pub fn open_problems_tab(&mut self) {
        // Look for existing Problems tab
        let problems_idx = self.terminal_tabs.iter().position(|t| t.title == "Problems");
        
        if let Some(idx) = problems_idx {
            // Switch to existing Problems tab
            self.terminal_active_tab = idx;
        } else {
            // Create new Problems tab (no PTY, just display)
            self.terminal_tabs.push(TerminalTab {
                title: "Problems".to_string(),
                buffer: Arc::new(Mutex::new(Vec::new())),
                parsed_offset: 0,
                screen: TerminalScreen::new(80, 24),
                cwd: self.explorer_root.clone(),
                parser: VteParser::new(),
            });
            self.terminal_ptys.push(None); // No PTY for Problems
            self.terminal_active_tab = self.terminal_tabs.len() - 1;
        }
        
        // Update the Problems tab content
        self.update_problems_display();
        
        // Show and focus terminal panel
        self.show_terminal = true;
        self.terminal_focused = true;
    }

    fn update_problems_display(&mut self) {
        let problems_idx = match self.terminal_tabs.iter().position(|t| t.title == "Problems") {
            Some(idx) => idx,
            None => return,
        };

        let tab = &mut self.terminal_tabs[problems_idx];
        let mut screen = &mut tab.screen;
        
        // Clear screen
        for cell in screen.cells.iter_mut() {
            cell.ch = ' ';
            cell.fg = ratatui::style::Color::White;
            cell.bg = ratatui::style::Color::Rgb(30, 30, 30);
            cell.bold = false;
        }
        screen.cursor_x = 0;
        screen.cursor_y = 0;

        let width = screen.width as usize;
        let height = screen.height as usize;
        
        // Get file name
        let file_name = self.file_path
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or("unknown");

        if self.lsp_diagnostics.is_empty() {
            let msg = "No problems detected";
            for (i, c) in msg.chars().enumerate() {
                if i < width {
                    let idx = i;
                    screen.cells[idx].ch = c;
                    screen.cells[idx].fg = ratatui::style::Color::Green;
                }
            }
            return;
        }

        let error_count = self.lsp_diagnostics.iter().filter(|d| d.severity == Some(1)).count();
        let warning_count = self.lsp_diagnostics.iter().filter(|d| d.severity == Some(2)).count();
        
        // Header line
        let header = format!(" {} errors, {} warnings", error_count, warning_count);
        for (i, c) in header.chars().enumerate() {
            if i < width {
                screen.cells[i].ch = c;
                screen.cells[i].fg = ratatui::style::Color::White;
                screen.cells[i].bold = true;
            }
        }

        // List diagnostics
        for (row, diag) in self.lsp_diagnostics.iter().enumerate().take(height - 1) {
            let y = row + 1;
            if y >= height {
                break;
            }
            
            let (icon, color) = match diag.severity {
                Some(1) => ("", ratatui::style::Color::Red),
                Some(2) => ("", ratatui::style::Color::Yellow),
                Some(3) => ("", ratatui::style::Color::Cyan),
                _ => ("", ratatui::style::Color::Gray),
            };
            
            let line_num = diag.range.start.line + 1;
            let col_num = diag.range.start.character + 1;
            
            // Truncate message
            let max_msg = width.saturating_sub(20);
            let msg = if diag.message.len() > max_msg {
                format!("{}...", &diag.message[..max_msg.saturating_sub(3)])
            } else {
                diag.message.clone()
            };
            
            let line_text = format!(" {} {}:{}:{} {}", icon, file_name, line_num, col_num, msg);
            
            for (col, c) in line_text.chars().enumerate() {
                if col < width {
                    let idx = y * width + col;
                    if idx < screen.cells.len() {
                        screen.cells[idx].ch = c;
                        screen.cells[idx].fg = if col < 3 { color } else { ratatui::style::Color::White };
                    }
                }
            }
        }
    }

    fn reset_terminals(&mut self) {
        self.terminal_tabs = vec![TerminalTab {
            title: "bash".to_string(),
            buffer: Arc::new(Mutex::new(Vec::new())),
            parsed_offset: 0,
            screen: TerminalScreen::new(80, 24),
            cwd: self.explorer_root.clone(),
            parser: VteParser::new(),
        }];
        self.terminal_ptys = vec![None];
        self.terminal_active_tab = 0;
    }

    pub fn focus_terminal(&mut self) {
        self.terminal_focused = true;
    }

    pub fn unfocus_terminal(&mut self) {
        self.terminal_focused = false;
    }
    
    fn ensure_terminal_pty(&mut self, index: usize) {
        //Make sure we have enough PTY slots
        while self.terminal_ptys.len() <= index {
            self.terminal_ptys.push(None);
        }
        
        if self.terminal_ptys[index].is_some() {
            return; //Already started
        }
        
        let pty_system = native_pty_system();
        
        let cwd = self.terminal_tabs.get(index)
            .map(|t| t.cwd.clone())
            .unwrap_or_else(|| self.explorer_root.clone());
        
        let pair = match pty_system.openpty(PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        }) {
            Ok(p) => p,
            Err(e) => {
                self.status_message = format!("Failed to open PTY: {}", e);
                return;
            }
        };
        
        let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".to_string());
        let mut cmd = CommandBuilder::new(&shell);
        cmd.cwd(&cwd);
        
        if let Err(e) = pair.slave.spawn_command(cmd) {
            self.status_message = format!("Failed to spawn shell: {}", e);
            return;
        }
        
        //Get writer for sending input
        let writer = match pair.master.take_writer() {
            Ok(w) => w,
            Err(e) => {
                self.status_message = format!("Failed to get PTY writer: {}", e);
                return;
            }
        };
        
        //Get reader and start background thread to read output
        let output_buffer = self.terminal_tabs[index].buffer.clone();
        let mut reader = match pair.master.try_clone_reader() {
            Ok(r) => r,
            Err(e) => {
                self.status_message = format!("Failed to get PTY reader: {}", e);
                return;
            }
        };
        
        let reader_thread = std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break, //EOF
                    Ok(n) => {
                        if let Ok(mut output) = output_buffer.lock() {
                            output.extend_from_slice(&buf[..n]);
                            //Limit buffer size
                            if output.len() > 100_000 {
                                output.drain(0..50_000);
                            }
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        
        self.terminal_ptys[index] = Some(TerminalPty {
            pair,
            writer,
            reader_thread: Some(reader_thread),
        });
    }

    pub fn terminal_add_tab(&mut self) {
        let cwd = self.explorer_root.clone();
        self.terminal_tabs.push(TerminalTab {
            title: format!("bash {}", self.terminal_tabs.len() + 1),
            buffer: Arc::new(Mutex::new(Vec::new())),
            parsed_offset: 0,
            screen: TerminalScreen::new(80, 24),
            cwd,
            parser: VteParser::new(),
        });
        self.terminal_ptys.push(None);
        self.terminal_active_tab = self.terminal_tabs.len() - 1;
        self.ensure_terminal_pty(self.terminal_active_tab);
    }

    pub fn terminal_close_tab(&mut self, index: usize) {
        if self.terminal_tabs.len() > 1 && index < self.terminal_tabs.len() {
            self.terminal_tabs.remove(index);
            if index < self.terminal_ptys.len() {
                self.terminal_ptys.remove(index);
            }
            if self.terminal_active_tab >= self.terminal_tabs.len() {
                self.terminal_active_tab = self.terminal_tabs.len() - 1;
            }
        }
    }

    pub fn terminal_switch_tab(&mut self, index: usize) {
        if index < self.terminal_tabs.len() {
            self.terminal_active_tab = index;
            self.ensure_terminal_pty(index);
        }
    }

    pub fn terminal_process_output(&mut self, cols: u16, rows: u16) {
        if let Some(tab) = self.terminal_tabs.get_mut(self.terminal_active_tab) {
            //resize screen
            if tab.screen.width != cols || tab.screen.height != rows {
                tab.screen.resize(cols.max(1), rows.max(1));
            }

            let parser = &mut tab.parser;
            if let Ok(buf) = tab.buffer.lock() {
                if tab.parsed_offset < buf.len() {
                    let data = &buf[tab.parsed_offset..];
                    let mut performer = TerminalPerform { screen: &mut tab.screen };
                    for byte in data {
                        parser.advance(&mut performer, *byte);
                    }
                    tab.parsed_offset = buf.len();
                }
            }
        }
    }

    pub fn terminal_send_key(&mut self, key: crossterm::event::KeyEvent) {
        use crossterm::event::{KeyCode, KeyModifiers};
        
        let index = self.terminal_active_tab;
        self.ensure_terminal_pty(index);
        
        if let Some(Some(pty)) = self.terminal_ptys.get_mut(index) {
            let bytes: Vec<u8> = match key.code {
                KeyCode::Char(c) => {
                    if key.modifiers.contains(KeyModifiers::CONTROL) {
                        //Convert to control character
                        let ctrl_char = (c.to_ascii_uppercase() as u8).wrapping_sub(b'A').wrapping_add(1);
                        vec![ctrl_char]
                    } else {
                        c.to_string().into_bytes()
                    }
                }
                KeyCode::Enter => vec![b'\r'],
                KeyCode::Backspace => vec![127], //DEL character
                KeyCode::Tab => vec![b'\t'],
                KeyCode::Up => b"\x1b[A".to_vec(),
                KeyCode::Down => b"\x1b[B".to_vec(),
                KeyCode::Right => b"\x1b[C".to_vec(),
                KeyCode::Left => b"\x1b[D".to_vec(),
                KeyCode::Home => b"\x1b[H".to_vec(),
                KeyCode::End => b"\x1b[F".to_vec(),
                KeyCode::PageUp => b"\x1b[5~".to_vec(),
                KeyCode::PageDown => b"\x1b[6~".to_vec(),
                KeyCode::Delete => b"\x1b[3~".to_vec(),
                KeyCode::Insert => b"\x1b[2~".to_vec(),
                _ => return,
            };
            
            let _ = pty.writer.write_all(&bytes);
            let _ = pty.writer.flush();
        }
    }
    
    pub fn terminal_resize(&mut self, cols: u16, rows: u16) {
        let index = self.terminal_active_tab;
        if let Some(Some(pty)) = self.terminal_ptys.get_mut(index) {
            let _ = pty.pair.master.resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            });
        }
        if let Some(tab) = self.terminal_tabs.get_mut(index) {
            if tab.screen.width != cols || tab.screen.height != rows {
                tab.screen.resize(cols.max(1), rows.max(1));
            }
        }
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
