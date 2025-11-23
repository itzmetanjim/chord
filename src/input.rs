use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Rect, Layout, Constraint, Direction as LayoutDirection};
use crate::actions::{Action, Direction, Motion, SelectionScope, TextObject};
use crate::state::{EditorState, EditorMode};

pub fn get_action(key: KeyEvent) -> Option<Action> {
    match key.code {
        // 1. SYSTEM & META
        KeyCode::Char('q') if key.modifiers == KeyModifiers::CONTROL => Some(Action::Quit),
        KeyCode::Char('s') if key.modifiers == KeyModifiers::CONTROL => Some(Action::Save),
        KeyCode::Char('S') if key.modifiers == (KeyModifiers::CONTROL | KeyModifiers::SHIFT) => Some(Action::SaveAs),
        KeyCode::Char('o') if key.modifiers == KeyModifiers::CONTROL => Some(Action::Open),
        KeyCode::Char('r') if key.modifiers == KeyModifiers::CONTROL => Some(Action::OpenReplace),
        KeyCode::Char('h') if key.modifiers == KeyModifiers::CONTROL => Some(Action::Delete(Motion::Word, Direction::Backward)),
        KeyCode::Char('f') if key.modifiers == KeyModifiers::CONTROL => Some(Action::OpenFind),
        KeyCode::F(1) => Some(Action::Help),
        KeyCode::Char(' ') if key.modifiers == KeyModifiers::CONTROL => Some(Action::ClearSelection),
        KeyCode::Esc => Some(Action::ClearSelection),
        KeyCode::Char('l') if key.modifiers == KeyModifiers::CONTROL => Some(Action::Redraw),
        KeyCode::Char('m') if key.modifiers == KeyModifiers::ALT => Some(Action::CommandPalette),
        KeyCode::Char('i') if key.modifiers == (KeyModifiers::CONTROL | KeyModifiers::ALT) => Some(Action::EnterCountMode),
        KeyCode::Char(c) if key.modifiers == KeyModifiers::ALT && c.is_digit(10) => Some(Action::Debug(format!("QuickCount {}", c))),

        // 2. HISTORY & CLIPBOARD
        KeyCode::Char('z') if key.modifiers == KeyModifiers::CONTROL => Some(Action::Undo),
        KeyCode::Char('y') if key.modifiers == KeyModifiers::CONTROL => Some(Action::Redo),
        KeyCode::Char('z') if key.modifiers == (KeyModifiers::CONTROL | KeyModifiers::SHIFT) => Some(Action::Redo),
        KeyCode::Char('c') if key.modifiers == KeyModifiers::CONTROL => Some(Action::Copy),
        KeyCode::Char('x') if key.modifiers == KeyModifiers::CONTROL => Some(Action::Cut),
        KeyCode::Char('v') if key.modifiers == KeyModifiers::CONTROL => Some(Action::Paste),
        KeyCode::Char('a') if key.modifiers == KeyModifiers::CONTROL => Some(Action::SelectAll),

        // 3. BASIC NAVIGATION & 4. SELECTION
        KeyCode::Right => match key.modifiers {
            KeyModifiers::NONE => Some(Action::Move(Motion::Char, Direction::Right)),
            KeyModifiers::CONTROL => Some(Action::Move(Motion::Word, Direction::Right)),
            KeyModifiers::SHIFT => Some(Action::Select(Motion::Char, Direction::Right)),
            m if m == KeyModifiers::SHIFT | KeyModifiers::CONTROL => Some(Action::Select(Motion::Word, Direction::Right)),
            KeyModifiers::ALT => Some(Action::BlockSelect(Motion::Char, Direction::Right)),
            m if m == KeyModifiers::ALT | KeyModifiers::CONTROL => Some(Action::BlockSelect(Motion::Word, Direction::Right)),
            _ => None,
        },
        KeyCode::Left => match key.modifiers {
            KeyModifiers::NONE => Some(Action::Move(Motion::Char, Direction::Left)),
            KeyModifiers::CONTROL => Some(Action::Move(Motion::Word, Direction::Left)),
            KeyModifiers::SHIFT => Some(Action::Select(Motion::Char, Direction::Left)),
            m if m == KeyModifiers::SHIFT | KeyModifiers::CONTROL => Some(Action::Select(Motion::Word, Direction::Left)),
            KeyModifiers::ALT => Some(Action::BlockSelect(Motion::Char, Direction::Left)),
            m if m == KeyModifiers::ALT | KeyModifiers::CONTROL => Some(Action::BlockSelect(Motion::Word, Direction::Left)),
            _ => None,
        },
        KeyCode::Up => match key.modifiers {
            KeyModifiers::NONE => Some(Action::Move(Motion::Line, Direction::Up)),
            KeyModifiers::CONTROL => Some(Action::Move(Motion::Paragraph, Direction::Up)),
            KeyModifiers::SHIFT => Some(Action::Select(Motion::Line, Direction::Up)),
            m if m == KeyModifiers::SHIFT | KeyModifiers::CONTROL => Some(Action::Select(Motion::Paragraph, Direction::Up)),
            KeyModifiers::ALT => Some(Action::BlockSelect(Motion::Line, Direction::Up)),
            m if m == KeyModifiers::ALT | KeyModifiers::CONTROL => Some(Action::BlockSelect(Motion::Paragraph, Direction::Up)),
            m if m == KeyModifiers::ALT | KeyModifiers::SHIFT => Some(Action::AddCursor(Motion::Line, Direction::Up)),
            m if m == KeyModifiers::ALT | KeyModifiers::SHIFT | KeyModifiers::CONTROL => Some(Action::AddCursor(Motion::Word, Direction::Up)),
            _ => None,
        },
        KeyCode::Down => match key.modifiers {
            KeyModifiers::NONE => Some(Action::Move(Motion::Line, Direction::Down)),
            KeyModifiers::CONTROL => Some(Action::Move(Motion::Paragraph, Direction::Down)),
            KeyModifiers::SHIFT => Some(Action::Select(Motion::Line, Direction::Down)),
            m if m == KeyModifiers::SHIFT | KeyModifiers::CONTROL => Some(Action::Select(Motion::Paragraph, Direction::Down)),
            KeyModifiers::ALT => Some(Action::BlockSelect(Motion::Line, Direction::Down)),
            m if m == KeyModifiers::ALT | KeyModifiers::CONTROL => Some(Action::BlockSelect(Motion::Paragraph, Direction::Down)),
            m if m == KeyModifiers::ALT | KeyModifiers::SHIFT => Some(Action::AddCursor(Motion::Line, Direction::Down)),
            m if m == KeyModifiers::ALT | KeyModifiers::SHIFT | KeyModifiers::CONTROL => Some(Action::AddCursor(Motion::Word, Direction::Down)),
            _ => None,
        },
        
        KeyCode::Home => match key.modifiers {
            KeyModifiers::NONE => Some(Action::Move(Motion::Line, Direction::Backward)), // Line Start
            KeyModifiers::CONTROL => Some(Action::Move(Motion::File, Direction::Backward)), // File Start
            KeyModifiers::SHIFT => Some(Action::Select(Motion::Line, Direction::Backward)), // Select to Line Start
            m if m == KeyModifiers::SHIFT | KeyModifiers::CONTROL => Some(Action::Select(Motion::File, Direction::Backward)), // Select to File Start
            _ => None,
        },
        KeyCode::End => match key.modifiers {
            KeyModifiers::NONE => Some(Action::Move(Motion::Line, Direction::Forward)), // Line End
            KeyModifiers::CONTROL => Some(Action::Move(Motion::File, Direction::Forward)), // File End
            KeyModifiers::SHIFT => Some(Action::Select(Motion::Line, Direction::Forward)), // Select to Line End
            m if m == KeyModifiers::SHIFT | KeyModifiers::CONTROL => Some(Action::Select(Motion::File, Direction::Forward)), // Select to File End
            KeyModifiers::ALT => Some(Action::SelectTextObject(TextObject::Line, SelectionScope::Inner)), // M-End same as M-l
            _ => None,
        },
        KeyCode::PageUp => match key.modifiers {
            KeyModifiers::NONE => Some(Action::Move(Motion::Page, Direction::Backward)),
            KeyModifiers::SHIFT => Some(Action::Select(Motion::Page, Direction::Backward)),
            _ => None,
        },
        KeyCode::PageDown => match key.modifiers {
            KeyModifiers::NONE => Some(Action::Move(Motion::Page, Direction::Forward)),
            KeyModifiers::SHIFT => Some(Action::Select(Motion::Page, Direction::Forward)),
            _ => None,
        },

        // 5. POWER MOTIONS
        KeyCode::Char('f') if key.modifiers == KeyModifiers::ALT => Some(Action::FindChar(Direction::Forward)),
        KeyCode::Char('F') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT) => Some(Action::SelectToChar(Direction::Forward)),
        KeyCode::Char('f') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::CONTROL) => Some(Action::FindChar(Direction::Backward)),
        KeyCode::Char('F') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT | KeyModifiers::CONTROL) => Some(Action::SelectToChar(Direction::Backward)),
        // Fallback for terminals sending lowercase with shift
        KeyCode::Char('f') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT) => Some(Action::SelectToChar(Direction::Forward)),
        KeyCode::Char('f') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT | KeyModifiers::CONTROL) => Some(Action::SelectToChar(Direction::Backward)),
        
        KeyCode::Char('j') if key.modifiers == KeyModifiers::ALT => Some(Action::Leap),
        KeyCode::Char('J') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT) => Some(Action::LeapSelect),

        // 6. TEXT OBJECTS
        KeyCode::Char('w') if key.modifiers == KeyModifiers::ALT => Some(Action::SelectTextObject(TextObject::Word, SelectionScope::Inner)),
        KeyCode::Char('W') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT) => Some(Action::SelectTextObject(TextObject::Word, SelectionScope::Around)),
        KeyCode::Char('t') if key.modifiers == KeyModifiers::ALT => Some(Action::SelectTextObject(TextObject::Tag, SelectionScope::Inner)),
        KeyCode::Char('T') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT) => Some(Action::SelectTextObject(TextObject::Tag, SelectionScope::Around)),
        KeyCode::Char('y') if key.modifiers == KeyModifiers::ALT => Some(Action::SelectTextObject(TextObject::IndentBlock, SelectionScope::Inner)),
        KeyCode::Char('Y') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT) => Some(Action::SelectTextObject(TextObject::IndentBlock, SelectionScope::Around)),
        KeyCode::Char('l') if key.modifiers == KeyModifiers::ALT => Some(Action::SelectTextObject(TextObject::Line, SelectionScope::Inner)),
        KeyCode::Char('L') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT) => Some(Action::SelectTextObject(TextObject::Line, SelectionScope::Around)),

        // 7. ADVANCED SELECTION
        KeyCode::Char('d') if key.modifiers == KeyModifiers::CONTROL => Some(Action::SelectNextOccurrence),
        KeyCode::Char('u') if key.modifiers == KeyModifiers::CONTROL => Some(Action::UndoLastCursor),

        // 8. EDITING & TRANSFORMATION
        KeyCode::Char(c) if key.modifiers == KeyModifiers::NONE => Some(Action::InsertChar(c)),
        KeyCode::Char(c) if key.modifiers == KeyModifiers::SHIFT => Some(Action::InsertChar(c)),
        KeyCode::Enter if key.modifiers == KeyModifiers::NONE => Some(Action::InsertNewline),
        KeyCode::Enter if key.modifiers == KeyModifiers::SHIFT => Some(Action::InsertNewline), // S-Enter
        KeyCode::Tab if key.modifiers == KeyModifiers::NONE => Some(Action::InsertTab),
        KeyCode::BackTab => Some(Action::Dedent), // S-Tab usually comes as BackTab
        
        KeyCode::Backspace => match key.modifiers {
            KeyModifiers::NONE => Some(Action::Delete(Motion::Char, Direction::Backward)),
            KeyModifiers::CONTROL => Some(Action::Delete(Motion::Word, Direction::Backward)),
            KeyModifiers::ALT => Some(Action::DeleteTextObject(TextObject::Word)), // M-Backspace -> M-w Backspace
            _ => None,
        },
        KeyCode::Delete => match key.modifiers {
            KeyModifiers::NONE => Some(Action::Delete(Motion::Char, Direction::Forward)),
            KeyModifiers::CONTROL => Some(Action::Delete(Motion::Word, Direction::Forward)),
            _ => None,
        },
        
        KeyCode::Char('s') if key.modifiers == KeyModifiers::ALT => Some(Action::Surround),
        KeyCode::Char('o') if key.modifiers == KeyModifiers::ALT => Some(Action::ForceIndent),
        KeyCode::Char('O') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT) => Some(Action::ForceDedent),
        // Fallback
        KeyCode::Char('o') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT) => Some(Action::ForceDedent),
        KeyCode::Char('.') if key.modifiers == KeyModifiers::ALT => Some(Action::Repeat),
        KeyCode::Char('>') if key.modifiers == KeyModifiers::ALT => Some(Action::Repeat),

        // 9. SEARCH UI
        KeyCode::Char('f') if key.modifiers == KeyModifiers::CONTROL => Some(Action::OpenFind),
        KeyCode::Char('r') if key.modifiers == KeyModifiers::CONTROL => Some(Action::OpenReplace),
        KeyCode::Char('z') if key.modifiers == KeyModifiers::ALT => Some(Action::RepeatFind),
        KeyCode::Char('Z') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT) => Some(Action::RepeatFindReverse),

        // 10. OTHERS
        KeyCode::Char('e') if key.modifiers == KeyModifiers::CONTROL => Some(Action::ToggleFileExplorer),
        KeyCode::Char('`') if key.modifiers == KeyModifiers::CONTROL => Some(Action::ToggleTerminal),

        _ => None,
    }
}

pub fn handle_mouse(mouse: crossterm::event::MouseEvent, state: &mut EditorState, area: Rect) {
    use crossterm::event::{MouseEventKind, MouseButton};
    
    use crate::state::PromptType;
    
    // Check for Prompt Mode first to avoid borrow checker issues
    let current_prompt_type = if let EditorMode::Prompt { ref prompt_type, .. } = state.mode {
        Some(prompt_type.clone())
    } else {
        None
    };

    if let Some(ref prompt_type) = current_prompt_type {
        // Handle Replace UI
        if *prompt_type == PromptType::Replace || *prompt_type == PromptType::FindForReplace {
            let width = 50;
            let _height = 9;
            let x = area.width.saturating_sub(width + 2);
            let y = 1;
            
            let inner_x = x + 1;
            let inner_y = y + 1;
            
            match mouse.kind {
                MouseEventKind::Down(MouseButton::Left) => {
                    let mx = mouse.column;
                    let my = mouse.row;
                    
                    // Row 1: Find Input (y+1)
                    if my == inner_y {
                        // Input: x+1 .. x+37 (Widen click area)
                        if mx >= inner_x && mx < inner_x + 36 {
                            // Switch to FindForReplace
                            if *prompt_type != PromptType::FindForReplace {
                                state.handle_action(Action::Debug("OpenFindInReplacePrompt".to_string()));
                            }
                        }
                        // Regex: x+37 .. x+40
                        if mx >= inner_x + 36 && mx < inner_x + 39 {
                            state.find_regex = !state.find_regex;
                            state.on_find_settings_changed();
                            state.handle_action(Action::RepeatFind); // Trigger search
                        }
                        // Case: x+40 .. x+43
                        if mx >= inner_x + 39 && mx < inner_x + 42 {
                            state.find_case_sensitive = !state.find_case_sensitive;
                            state.on_find_settings_changed();
                            state.handle_action(Action::RepeatFind); // Trigger search
                        }
                    }
                    
                    // Row 2: Replace Input (y+3)
                    if my == inner_y + 2 {
                        // Input: x+1 .. x+48 (Widen click area)
                        if mx >= inner_x && mx < inner_x + 48 {
                            // Switch to Replace
                            if *prompt_type != PromptType::Replace {
                                state.handle_action(Action::Debug("OpenReplacePrompt".to_string()));
                            }
                        }
                    }
                    
                    // Row 3: Search/Replace Buttons (y+5)
                    if my == inner_y + 4 {
                        // Prev: x+1 .. x+11
                        if mx >= inner_x && mx < inner_x + 10 {
                            state.handle_action(Action::RepeatFindReverse);
                        }
                        // Next: x+12 .. x+22
                        if mx >= inner_x + 11 && mx < inner_x + 21 {
                            state.handle_action(Action::RepeatFind);
                        }
                        // Replace: x+23 .. x+36
                        if mx >= inner_x + 22 && mx < inner_x + 35 {
                            state.handle_action(Action::Debug("ReplaceCurrent".to_string()));
                        }
                        // All: x+37 .. x+46
                        if mx >= inner_x + 36 && mx < inner_x + 45 {
                            state.handle_action(Action::Debug("ReplaceAll".to_string()));
                        }
                    }

                    // Row 4: Cancel / Exit (y+7)
                    if my == inner_y + 6 {
                        if mx >= inner_x && mx < inner_x + 12 {
                            state.handle_action(Action::PromptCancel);
                        }
                        if mx >= inner_x + 13 && mx < inner_x + 25 {
                            state.handle_action(Action::PromptExit);
                        }
                    }
                }
                _ => {}
            }
            return;
        }
        
        if *prompt_type == PromptType::Find {
            let width = 50;
            let _height = 7;
            let x = area.width.saturating_sub(width + 2);
            let y = 1;
            let inner_x = x + 1;
            let inner_y = y + 1;
            
            match mouse.kind {
                MouseEventKind::Down(MouseButton::Left) => {
                    let mx = mouse.column;
                    let my = mouse.row;
                    
                    if my == inner_y {
                        if mx >= inner_x + 36 && mx < inner_x + 39 {
                            state.find_regex = !state.find_regex;
                            state.on_find_settings_changed();
                            state.handle_action(Action::RepeatFind);
                        }
                        if mx >= inner_x + 39 && mx < inner_x + 42 {
                            state.find_case_sensitive = !state.find_case_sensitive;
                            state.on_find_settings_changed();
                            state.handle_action(Action::RepeatFind);
                        }
                        if mx >= inner_x + 42 && mx < inner_x + 45 {
                            state.handle_action(Action::Debug("OpenFindInReplacePrompt".to_string()));
                        }
                    }

                    // Row 2: Prev / Next buttons
                    if my == inner_y + 2 {
                        if mx >= inner_x && mx < inner_x + 12 {
                            state.handle_action(Action::RepeatFindReverse);
                        }
                        if mx >= inner_x + 13 && mx < inner_x + 25 {
                            state.handle_action(Action::RepeatFind);
                        }
                    }

                    // Row 3: Cancel / Exit
                    if my == inner_y + 4 {
                        if mx >= inner_x && mx < inner_x + 12 {
                            state.handle_action(Action::PromptCancel);
                        }
                        if mx >= inner_x + 13 && mx < inner_x + 25 {
                            state.handle_action(Action::PromptExit);
                        }
                    }
                }
                _ => {}
            }
            return;
        }
    }
    // Handle Prompt Mode Mouse Events (Normal Prompts)
    if let EditorMode::Prompt { ref mut selected_option, ref mut scroll_offset, ref completion_options, .. } = state.mode {
        // Re-calculate layout to find where we clicked
        // This duplicates logic from ui.rs, which is not ideal but necessary without a shared layout engine
        let popup_layout = Layout::default()
            .direction(LayoutDirection::Vertical)
            .constraints([
                Constraint::Percentage(20),
                Constraint::Percentage(60),
                Constraint::Percentage(20),
            ])
            .split(area);

        let horizontal_layout = Layout::default()
            .direction(LayoutDirection::Horizontal)
            .constraints([
                Constraint::Percentage(20),
                Constraint::Percentage(60),
                Constraint::Percentage(20),
            ])
            .split(popup_layout[1]);
        
        let popup_area = horizontal_layout[1];
        
        // Inner layout
        // Block takes 1 char border
        let inner_area = Rect {
            x: popup_area.x + 1,
            y: popup_area.y + 1,
            width: popup_area.width.saturating_sub(2),
            height: popup_area.height.saturating_sub(2),
        };

        let chunks = Layout::default()
            .direction(LayoutDirection::Vertical)
            .constraints([
                Constraint::Length(3), // Input box
                Constraint::Min(1),    // List
            ])
            .split(inner_area);
        
        let list_area = chunks[1];

        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                let mx = mouse.column;
                let my = mouse.row;

                // Check List Click
                if mx >= list_area.x && mx < list_area.x + list_area.width &&
                   my >= list_area.y && my < list_area.y + list_area.height {
                    
                    // Calculate index
                    // list_area has borders? No, chunks[1] is inside the main block.
                    // But List widget has borders too in ui.rs: .block(Block::default().borders(Borders::ALL)...)
                    // So actual list items are inside that.
                    let list_inner_area = Rect {
                        x: list_area.x + 1,
                        y: list_area.y + 1,
                        width: list_area.width.saturating_sub(2),
                        height: list_area.height.saturating_sub(2),
                    };

                    if mx >= list_inner_area.x && mx < list_inner_area.x + list_inner_area.width &&
                       my >= list_inner_area.y && my < list_inner_area.y + list_inner_area.height {
                        
                        let row_idx = (my - list_inner_area.y) as usize;
                        let index = *scroll_offset + row_idx;
                        
                        if index < completion_options.len() {
                            if *selected_option == index {
                                // Second click on same item -> Confirm
                                state.handle_action(Action::InsertNewline);
                                return;
                            }
                            *selected_option = index;
                        }
                    }
                }

                // Check Buttons Click (Bottom Border)
                // The popup_area includes the border.
                // Bottom border is at y = popup_area.y + popup_area.height - 1
                let bottom_y = popup_area.y + popup_area.height - 1;
                if my == bottom_y && mx >= popup_area.x && mx < popup_area.x + popup_area.width {
                    // We need to guess where "Open" and "Cancel" are.
                    // They are centered.
                    // " [ Open ]  [ Cancel ] "
                    // Lengths:
                    // " [ " = 3
                    // "Open" = 4
                    // " ] " = 3
                    // " " = 1
                    // " [ " = 3
                    // "Cancel" = 6
                    // " ] " = 3
                    // Total = 3+4+3 + 1 + 3+6+3 = 10 + 1 + 12 = 23 chars
                    
                    let center_x = popup_area.x + popup_area.width / 2;
                    let start_x = center_x.saturating_sub(23 / 2);
                    
                    // Open button range: start_x + 3 .. start_x + 3 + 4
                    let open_start = start_x + 3;
                    let open_end = open_start + 4;
                    
                    // Cancel button range: start_x + 10 + 1 + 3 .. start_x + 10 + 1 + 3 + 6
                    // = start_x + 14 .. start_x + 20
                    let cancel_start = start_x + 14;
                    let cancel_end = cancel_start + 6;
                    
                    if mx >= open_start && mx < open_end {
                        state.handle_action(Action::InsertNewline); // Confirm
                        return;
                    }
                    
                    if mx >= cancel_start && mx < cancel_end {
                        state.handle_action(Action::Quit); // Cancel
                        return;
                    }
                }
            }
            MouseEventKind::ScrollDown => {
                if *selected_option < completion_options.len().saturating_sub(1) {
                    *selected_option += 1;
                    // Adjust scroll
                    if *selected_option >= *scroll_offset + 10 { // Assuming 10 visible items approx
                        *scroll_offset = *selected_option + 1 - 10;
                    }
                }
            }
            MouseEventKind::ScrollUp => {
                if *selected_option > 0 {
                    *selected_option -= 1;
                    // Adjust scroll
                    if *selected_option < *scroll_offset {
                        *scroll_offset = *selected_option;
                    }
                }
            }
            _ => {}
        }
        return;
    }

    match mouse.kind {
        MouseEventKind::Down(MouseButton::Left) => {
            // Click to position cursor
            let clicked_line = (mouse.row as usize + state.scroll_line).min(state.buffer.len_lines().saturating_sub(1));
            let clicked_col = mouse.column as usize;
            
            let byte_idx = state.coord_to_byte(clicked_col, clicked_line);
            
            // Reset to single cursor
            state.cursors = vec![crate::state::Cursor::new(byte_idx)];
            state.main_cursor_idx = 0;
        }
        MouseEventKind::Drag(MouseButton::Left) => {
            // Calculate position first
            let clicked_line = (mouse.row as usize + state.scroll_line).min(state.buffer.len_lines().saturating_sub(1));
            let clicked_col = mouse.column as usize;
            let byte_idx = state.coord_to_byte(clicked_col, clicked_line);

            // Start/extend selection
            let cursor = &mut state.cursors[state.main_cursor_idx];
            if cursor.anchor.is_none() {
                cursor.anchor = Some(cursor.head);
            }
            cursor.head = byte_idx;
        }
        MouseEventKind::ScrollDown => {
            let lines_to_scroll = 3;
            let max_scroll = state.buffer.len_lines().saturating_sub(1);
            state.scroll_line = (state.scroll_line + lines_to_scroll).min(max_scroll);
            
            let _visible_lines = area.height.saturating_sub(1) as usize;
            let cursor = &mut state.cursors[state.main_cursor_idx];
            if cursor.head < state.buffer.len_bytes() {
                let cursor_line = state.buffer.byte_to_line(cursor.head);
                if cursor_line < state.scroll_line {
                    let new_cursor_line = state.scroll_line;
                    cursor.head = state.buffer.line_to_byte(new_cursor_line);
                }
            }
        }
        MouseEventKind::ScrollUp => {
            let lines_to_scroll = 3;
            state.scroll_line = state.scroll_line.saturating_sub(lines_to_scroll);
            
            let visible_lines = area.height.saturating_sub(1) as usize;
            let cursor = &mut state.cursors[state.main_cursor_idx];
            if cursor.head < state.buffer.len_bytes() {
                let cursor_line = state.buffer.byte_to_line(cursor.head);
                if cursor_line >= state.scroll_line + visible_lines {
                    let new_cursor_line = state.scroll_line + visible_lines - 1;
                    cursor.head = state.buffer.line_to_byte(new_cursor_line);
                }
            }
        }
        _ => {}
    }
}
