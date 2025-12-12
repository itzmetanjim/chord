use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use unicode_width::UnicodeWidthStr;
use ratatui::layout::{Rect, Layout, Constraint, Direction as LayoutDirection};
use crate::actions::{Action, Direction, Motion, SelectionScope, TextObject};
use crate::state::{EditorState, EditorMode, PanelDrag};

const TAB_BAR_HEIGHT: u16 = 1;

pub fn get_action(key: KeyEvent) -> Option<Action> {
    match key.code {
        //1. SYSTEM & META
        KeyCode::Char('q') if key.modifiers == KeyModifiers::CONTROL => Some(Action::Quit),
        KeyCode::Char('s') if key.modifiers == KeyModifiers::CONTROL => Some(Action::Save),
        KeyCode::Char('S') if key.modifiers == (KeyModifiers::CONTROL | KeyModifiers::SHIFT) => Some(Action::SaveAs),
        KeyCode::Char('o') if key.modifiers == KeyModifiers::CONTROL => Some(Action::OpenNative),
        KeyCode::Char('o') if key.modifiers == (KeyModifiers::CONTROL | KeyModifiers::ALT) => Some(Action::Open),
        KeyCode::Char('r') if key.modifiers == KeyModifiers::CONTROL => Some(Action::OpenReplace),
        KeyCode::Char('h') if key.modifiers == KeyModifiers::CONTROL => Some(Action::Delete(Motion::Word, Direction::Backward)),
        KeyCode::Char('f') if key.modifiers == KeyModifiers::CONTROL => Some(Action::OpenFind),
        KeyCode::F(2) => Some(Action::EnterCountMode),
        KeyCode::F(1) => Some(Action::Help),
        KeyCode::Char(' ') if key.modifiers == KeyModifiers::CONTROL => Some(Action::ClearSelection),
        KeyCode::Esc => Some(Action::ClearSelection),
        KeyCode::Char('l') if key.modifiers == KeyModifiers::CONTROL => Some(Action::Redraw),
        KeyCode::Char('m') if key.modifiers == KeyModifiers::ALT => Some(Action::CommandPalette),
        KeyCode::Char(c) if key.modifiers == KeyModifiers::ALT && c.is_ascii_digit() => Some(Action::Debug(format!("QuickCount {}", c))),

        //2. HISTORY & CLIPBOARD
        KeyCode::Char('z') if key.modifiers == KeyModifiers::CONTROL => Some(Action::Undo),
        KeyCode::Char('y') if key.modifiers == KeyModifiers::CONTROL => Some(Action::Redo),
        KeyCode::Char('z') if key.modifiers == (KeyModifiers::CONTROL | KeyModifiers::SHIFT) => Some(Action::Redo),
        KeyCode::Char('c') if key.modifiers == KeyModifiers::CONTROL => Some(Action::Copy),
        KeyCode::Char('x') if key.modifiers == KeyModifiers::CONTROL => Some(Action::Cut),
        KeyCode::Char('v') if key.modifiers == KeyModifiers::CONTROL => Some(Action::Paste),
        KeyCode::Char('a') if key.modifiers == KeyModifiers::CONTROL => Some(Action::SelectAll),

        //3. BASIC NAVIGATION & 4. SELECTION
        KeyCode::Right => match key.modifiers {
            KeyModifiers::NONE => Some(Action::Move(Motion::Char, Direction::Right)),
            KeyModifiers::CONTROL => Some(Action::Move(Motion::Word, Direction::Right)),
            KeyModifiers::SHIFT => Some(Action::Select(Motion::Char, Direction::Right)),
            m if m == KeyModifiers::SHIFT | KeyModifiers::CONTROL => Some(Action::Select(Motion::Word, Direction::Right)),
            m if m == KeyModifiers::ALT | KeyModifiers::SHIFT => Some(Action::BlockSelect(Motion::Char, Direction::Right)),
            m if m == KeyModifiers::ALT | KeyModifiers::SHIFT | KeyModifiers::CONTROL => Some(Action::BlockSelect(Motion::Word, Direction::Right)),
            _ => None,
        },
        KeyCode::Left => match key.modifiers {
            KeyModifiers::NONE => Some(Action::Move(Motion::Char, Direction::Left)),
            KeyModifiers::CONTROL => Some(Action::Move(Motion::Word, Direction::Left)),
            KeyModifiers::SHIFT => Some(Action::Select(Motion::Char, Direction::Left)),
            m if m == KeyModifiers::SHIFT | KeyModifiers::CONTROL => Some(Action::Select(Motion::Word, Direction::Left)),
            m if m == KeyModifiers::ALT | KeyModifiers::SHIFT => Some(Action::BlockSelect(Motion::Char, Direction::Left)),
            m if m == KeyModifiers::ALT | KeyModifiers::SHIFT | KeyModifiers::CONTROL => Some(Action::BlockSelect(Motion::Word, Direction::Left)),
            _ => None,
        },
        KeyCode::Up => match key.modifiers {
            KeyModifiers::NONE => Some(Action::Move(Motion::Line, Direction::Up)),
            KeyModifiers::CONTROL => Some(Action::Move(Motion::Paragraph, Direction::Up)),
            KeyModifiers::SHIFT => Some(Action::Select(Motion::Line, Direction::Up)),
            m if m == KeyModifiers::SHIFT | KeyModifiers::CONTROL => Some(Action::Select(Motion::Paragraph, Direction::Up)),
            m if m == KeyModifiers::ALT | KeyModifiers::SHIFT => Some(Action::BlockSelect(Motion::Line, Direction::Up)),
            m if m == KeyModifiers::ALT | KeyModifiers::SHIFT | KeyModifiers::CONTROL => Some(Action::BlockSelect(Motion::Paragraph, Direction::Up)),
            KeyModifiers::ALT => Some(Action::AddCursor(Motion::Line, Direction::Up)),
            m if m == KeyModifiers::ALT | KeyModifiers::CONTROL => Some(Action::AddCursor(Motion::Word, Direction::Up)),
            _ => None,
        },
        KeyCode::Down => match key.modifiers {
            KeyModifiers::NONE => Some(Action::Move(Motion::Line, Direction::Down)),
            KeyModifiers::CONTROL => Some(Action::Move(Motion::Paragraph, Direction::Down)),
            KeyModifiers::SHIFT => Some(Action::Select(Motion::Line, Direction::Down)),
            m if m == KeyModifiers::SHIFT | KeyModifiers::CONTROL => Some(Action::Select(Motion::Paragraph, Direction::Down)),
            m if m == KeyModifiers::ALT | KeyModifiers::SHIFT => Some(Action::BlockSelect(Motion::Line, Direction::Down)),
            m if m == KeyModifiers::ALT | KeyModifiers::SHIFT | KeyModifiers::CONTROL => Some(Action::BlockSelect(Motion::Paragraph, Direction::Down)),
            KeyModifiers::ALT => Some(Action::AddCursor(Motion::Line, Direction::Down)),
            m if m == KeyModifiers::ALT | KeyModifiers::CONTROL => Some(Action::AddCursor(Motion::Word, Direction::Down)),
            _ => None,
        },
        
        KeyCode::Home => match key.modifiers {
            KeyModifiers::NONE => Some(Action::Move(Motion::Line, Direction::Backward)), //Line Start
            KeyModifiers::CONTROL => Some(Action::Move(Motion::File, Direction::Backward)), //File Start
            KeyModifiers::SHIFT => Some(Action::Select(Motion::Line, Direction::Backward)), //Select to Line Start
            m if m == KeyModifiers::SHIFT | KeyModifiers::CONTROL => Some(Action::Select(Motion::File, Direction::Backward)), //Select to File Start
            _ => None,
        },
        KeyCode::End => match key.modifiers {
            KeyModifiers::NONE => Some(Action::Move(Motion::Line, Direction::Forward)), //Line End
            KeyModifiers::CONTROL => Some(Action::Move(Motion::File, Direction::Forward)), //File End
            KeyModifiers::SHIFT => Some(Action::Select(Motion::Line, Direction::Forward)), //Select to Line End
            m if m == KeyModifiers::SHIFT | KeyModifiers::CONTROL => Some(Action::Select(Motion::File, Direction::Forward)), //Select to File End
            KeyModifiers::ALT => Some(Action::SelectTextObject(TextObject::Line, SelectionScope::Inner)), //M-End same as M-l
            _ => None,
        },
        KeyCode::PageUp => match key.modifiers {
            KeyModifiers::NONE => Some(Action::Move(Motion::Page, Direction::Backward)),
            KeyModifiers::SHIFT => Some(Action::Select(Motion::Page, Direction::Backward)),
            KeyModifiers::CONTROL => Some(Action::PrevTab),
            _ => None,
        },
        KeyCode::PageDown => match key.modifiers {
            KeyModifiers::NONE => Some(Action::Move(Motion::Page, Direction::Forward)),
            KeyModifiers::SHIFT => Some(Action::Select(Motion::Page, Direction::Forward)),
            KeyModifiers::CONTROL => Some(Action::NextTab),
            _ => None,
        },

        //5. POWER MOTIONS
        KeyCode::Char('f') if key.modifiers == KeyModifiers::ALT => Some(Action::FindChar(Direction::Forward)),
        KeyCode::Char('F') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT) => Some(Action::SelectToChar(Direction::Forward)),
        KeyCode::Char('f') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::CONTROL) => Some(Action::FindChar(Direction::Backward)),
        KeyCode::Char('F') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT | KeyModifiers::CONTROL) => Some(Action::SelectToChar(Direction::Backward)),
        //Fallback for terminals sending lowercase with shift
        KeyCode::Char('f') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT) => Some(Action::SelectToChar(Direction::Forward)),
        KeyCode::Char('f') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT | KeyModifiers::CONTROL) => Some(Action::SelectToChar(Direction::Backward)),
        
        KeyCode::Char('j') if key.modifiers == KeyModifiers::ALT => Some(Action::Leap),
        KeyCode::Char('J') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT) => Some(Action::LeapSelect),

        //6. TEXT OBJECTS
        KeyCode::Char('w') if key.modifiers == KeyModifiers::ALT => Some(Action::SelectTextObject(TextObject::Word, SelectionScope::Inner)),
        KeyCode::Char('W') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT) => Some(Action::SelectTextObject(TextObject::Word, SelectionScope::Around)),
        KeyCode::Char('t') if key.modifiers == KeyModifiers::ALT => Some(Action::SelectTextObject(TextObject::Tag, SelectionScope::Inner)),
        KeyCode::Char('T') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT) => Some(Action::SelectTextObject(TextObject::Tag, SelectionScope::Around)),
        KeyCode::Char('y') if key.modifiers == KeyModifiers::ALT => Some(Action::SelectTextObject(TextObject::IndentBlock, SelectionScope::Inner)),
        KeyCode::Char('Y') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT) => Some(Action::SelectTextObject(TextObject::IndentBlock, SelectionScope::Around)),
        KeyCode::Char('l') if key.modifiers == KeyModifiers::ALT => Some(Action::SelectTextObject(TextObject::Line, SelectionScope::Inner)),
        KeyCode::Char('L') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT) => Some(Action::SelectTextObject(TextObject::Line, SelectionScope::Around)),

        //7. ADVANCED SELECTION
        KeyCode::Char('d') if key.modifiers == KeyModifiers::CONTROL => Some(Action::SelectNextOccurrence),
        KeyCode::Char('k') if key.modifiers == KeyModifiers::CONTROL => Some(Action::SkipNextOccurrence),
        KeyCode::Char('u') if key.modifiers == KeyModifiers::CONTROL => Some(Action::UndoLastCursor),

        //8. EDITING & TRANSFORMATION
        KeyCode::Char(c) if key.modifiers == KeyModifiers::NONE => Some(Action::InsertChar(c)),
        KeyCode::Char(c) if key.modifiers == KeyModifiers::SHIFT => Some(Action::InsertChar(c)),
        KeyCode::Enter if key.modifiers == KeyModifiers::NONE => Some(Action::InsertNewline),
        KeyCode::Enter if key.modifiers == KeyModifiers::SHIFT => Some(Action::InsertNewline), //S-Enter
        KeyCode::Tab if key.modifiers == KeyModifiers::NONE => Some(Action::InsertTab),
        KeyCode::BackTab => Some(Action::Dedent), //S-Tab usually comes as BackTab
        
        KeyCode::Backspace => match key.modifiers {
            KeyModifiers::NONE => Some(Action::Delete(Motion::Char, Direction::Backward)),
            KeyModifiers::CONTROL => Some(Action::Delete(Motion::Word, Direction::Backward)),
            KeyModifiers::ALT => Some(Action::DeleteTextObject(TextObject::Word, SelectionScope::Inner)), //M-Backspace -> M-w Backspace
            _ => None,
        },
        KeyCode::Delete => match key.modifiers {
            KeyModifiers::NONE => Some(Action::Delete(Motion::Char, Direction::Forward)),
            KeyModifiers::CONTROL => Some(Action::Delete(Motion::Word, Direction::Forward)),
            _ => None,
        },
        
        KeyCode::Char('s') if key.modifiers == KeyModifiers::ALT => Some(Action::Surround),
        KeyCode::Char('S') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT) => Some(Action::SurroundSelectOuter),
        KeyCode::Char('=') if key.modifiers == KeyModifiers::ALT => Some(Action::ExpandSelection),
        KeyCode::Char('-') if key.modifiers == KeyModifiers::ALT => Some(Action::ShrinkSelection),
        KeyCode::Char('o') if key.modifiers == KeyModifiers::ALT => Some(Action::ForceIndent),
        KeyCode::Char('O') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT) => Some(Action::ForceDedent),
        //Fallback
        KeyCode::Char('o') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT) => Some(Action::ForceDedent),
        KeyCode::Char('.') if key.modifiers == KeyModifiers::ALT => Some(Action::Repeat),
        KeyCode::Char('>') if key.modifiers == KeyModifiers::ALT => Some(Action::Repeat),
        KeyCode::Char('[') if key.modifiers == KeyModifiers::ALT => Some(Action::MoveLineUp),
        KeyCode::Char(']') if key.modifiers == KeyModifiers::ALT => Some(Action::MoveLineDown),

        //9. SEARCH UI
        KeyCode::Char('f') if key.modifiers == KeyModifiers::CONTROL => Some(Action::OpenFind),
        KeyCode::Char('r') if key.modifiers == KeyModifiers::CONTROL => Some(Action::OpenReplace),
        KeyCode::Char('z') if key.modifiers == KeyModifiers::ALT => Some(Action::RepeatFind),
        KeyCode::Char('Z') if key.modifiers == (KeyModifiers::ALT | KeyModifiers::SHIFT) => Some(Action::RepeatFindReverse),

        //10. PANELS
        KeyCode::Char('e') if key.modifiers == KeyModifiers::CONTROL => Some(Action::ToggleFileExplorer),
        KeyCode::F(5) => Some(Action::ToggleFileExplorer), //Fallback for C-e
        KeyCode::Char('`') if key.modifiers == KeyModifiers::CONTROL => Some(Action::ToggleTerminal),
        KeyCode::Char('2') if key.modifiers == (KeyModifiers::CONTROL | KeyModifiers::SHIFT) => Some(Action::ToggleTerminal), //C-` sends C-S-2
        KeyCode::F(3) => Some(Action::ToggleTerminal), //Fallback
        KeyCode::F(4) => Some(Action::OpenProblems), //Problems panel

        //11. SCROLL & TABS
        KeyCode::Char(';') if key.modifiers == KeyModifiers::ALT => Some(Action::ScrollUp),
        KeyCode::Char('\'') if key.modifiers == KeyModifiers::ALT => Some(Action::ScrollDown),
        KeyCode::Char('w') if key.modifiers == KeyModifiers::CONTROL => Some(Action::CloseTab),

        _ => None,
    }
}

pub fn handle_mouse(mouse: crossterm::event::MouseEvent, state: &mut EditorState, area: Rect) {
    use crossterm::event::{KeyModifiers, MouseButton, MouseEventKind};
    
    use crate::state::PromptType;
    
    let mx = mouse.column;
    let my = mouse.row;

    if let EditorMode::ConfirmUnsaved { .. } = state.mode {
        let width: u16 = 64;
        let height: u16 = 7;
        let x = area.x + (area.width.saturating_sub(width)) / 2;
        let y = area.y + (area.height.saturating_sub(height)) / 2;
        let popup = Rect { x, y, width, height };
        let inner = Rect {
            x: popup.x + 1,
            y: popup.y + 1,
            width: popup.width.saturating_sub(2),
            height: popup.height.saturating_sub(2),
        };
        if let MouseEventKind::Down(MouseButton::Left) = mouse.kind {
            //Buttons are on line 3 inside inner
            if my == inner.y + 3 {
                let save_lbl = "  [Save]  ";
                let dont_lbl = "  [Don't Save]  ";
                let cancel_lbl = "  [Cancel]  ";
                let gap = 2usize;
                let total_btn_len = save_lbl.len() + dont_lbl.len() + cancel_lbl.len() + gap * 2;
                let start_pad = inner.width as usize / 2usize;
                let start_pad = start_pad.saturating_sub(total_btn_len / 2) as u16;
                let save_start = inner.x + start_pad;
                let save_end = save_start + save_lbl.len() as u16;
                let dont_start = save_end + gap as u16;
                let dont_end = dont_start + dont_lbl.len() as u16;
                let cancel_start = dont_end + gap as u16;
                let cancel_end = cancel_start + cancel_lbl.len() as u16;

                if mx >= save_start && mx < save_end {
                    state.handle_action(crate::actions::Action::ConfirmSave);
                    return;
                }
                if mx >= dont_start && mx < dont_end {
                    state.handle_action(crate::actions::Action::ConfirmDontSave);
                    return;
                }
                if mx >= cancel_start && mx < cancel_end {
                    state.handle_action(crate::actions::Action::ConfirmCancel);
                    return;
                }
            }
            //Click outside dialog cancels
            if mx < popup.x || mx >= popup.x + popup.width || my < popup.y || my >= popup.y + popup.height {
                state.handle_action(crate::actions::Action::ConfirmCancel);
            }
        }
        return;
    }

    let tab_height = TAB_BAR_HEIGHT.min(area.height);
    if my < area.y + tab_height {
        state.ensure_active_tab_visible(area.width);
        let layout = state.tab_layout(area.width);
        let left_btn_range = if layout.buttons_width > 0 {
            Some((area.x, area.x + 2))
        } else {
            None
        };
        let right_btn_range = if layout.buttons_width > 0 {
            let start = area.x + 2 + layout.scrollable_width;
            Some((start, start + 2))
        } else { None };

        match mouse.kind {
            MouseEventKind::ScrollUp => {
                state.adjust_tab_scroll(area.width, -4);
                return;
            }
            MouseEventKind::ScrollDown => {
                state.adjust_tab_scroll(area.width, 4);
                return;
            }
            MouseEventKind::Down(MouseButton::Left) => {
                state.tab_close_armed = None;
                state.tab_press_armed = None;
                if let Some((l0, l1)) = left_btn_range {
                    if mx >= l0 && mx < l1 {
                        state.adjust_tab_scroll(area.width, -10);
                        return;
                    }
                }
                if let Some((r0, r1)) = right_btn_range {
                    if mx >= r0 && mx < r1 {
                        state.adjust_tab_scroll(area.width, 10);
                        return;
                    }
                }
                for tab in layout.tabs.iter() {
                    let start_x = area.x.saturating_add(tab.start_x);
                    let end_x = area.x.saturating_add(tab.end_x);
                    let close_start = tab.close_start.map(|c| area.x.saturating_add(c));
                    if mx >= start_x && mx < end_x {
                        if let Some(close_start) = close_start {
                            if mx >= close_start && mx < end_x {
                                state.tab_close_armed = Some(tab.index);
                                return;
                            }
                        }
                        state.tab_press_armed = Some(tab.index);
                        return;
                    }
                }
            }
            MouseEventKind::Up(MouseButton::Left) => {
                //Close only if release is on same close target that was armed
                if let Some(armed) = state.tab_close_armed.take() {
                    for tab in layout.tabs.iter() {
                        let start_x = area.x.saturating_add(tab.start_x);
                        let end_x = area.x.saturating_add(tab.end_x);
                        let close_start = tab.close_start.map(|c| area.x.saturating_add(c));
                        if tab.index == armed {
                            if let Some(close_start) = close_start {
                                if mx >= close_start && mx < end_x && my >= area.y && my < area.y + tab_height {
                                    state.request_close_tab(tab.index);
                                }
                            }
                            break;
                        } else if mx >= start_x && mx < end_x {
                            //release on different tab cancels close
                            break;
                        }
                    }
                    //do not fall through to switch after a close attempt
                    state.tab_press_armed = None;
                    return;
                }

                //Switch only if the press started on this tab and release ended on it
                if let Some(armed_tab) = state.tab_press_armed.take() {
                    for tab in layout.tabs.iter() {
                        if tab.index != armed_tab { continue; }
                        let start_x = area.x.saturating_add(tab.start_x);
                        let end_x = area.x.saturating_add(tab.end_x);
                        if mx >= start_x && mx < end_x && my >= area.y && my < area.y + tab_height {
                            state.switch_to_tab(armed_tab);
                        }
                        break;
                    }
                    return;
                }
            }
            _ => {}
        }
        return;
    }

    let area = Rect {
        x: area.x,
        y: area.y + tab_height,
        width: area.width,
        height: area.height.saturating_sub(tab_height),
    };
    
    //Handle context menu clicks first
    if let Some((menu_x, menu_y)) = state.context_menu_pos {
        let items = state.context_menu_items();
        let menu_width = items.iter().map(|i| i.label.len()).max().unwrap_or(10) + 6;
        let menu_height = items.len() + 2;
        
        //Clamp menu position to screen
        let menu_x = menu_x.min(area.width.saturating_sub(menu_width as u16));
        let menu_y = menu_y.min(area.height.saturating_sub(menu_height as u16));
        
        if mx >= menu_x && mx < menu_x + menu_width as u16 && my >= menu_y && my < menu_y + menu_height as u16 {
            match mouse.kind {
                MouseEventKind::Down(MouseButton::Left) => {
                    //Click inside menu
                    let rel_y = (my - menu_y).saturating_sub(1); //-1 for border
                    if (rel_y as usize) < items.len() {
                        state.invoke_context_menu_action(rel_y as usize);
                    }
                    return;
                }
                MouseEventKind::Down(MouseButton::Right) => {
                    //Right-click in menu closes it
                    state.clear_context_menu();
                    return;
                }
                _ => return, //Consume all events in menu area
            }
        } else if matches!(mouse.kind, MouseEventKind::Down(MouseButton::Left)) {
            //Left-click outside menu closes it
            state.clear_context_menu();
            //Fall through to handle the click normally
        } else if matches!(mouse.kind, MouseEventKind::Down(MouseButton::Right)) {
            //Right-click outside menu closes it and opens new menu at location
            state.clear_context_menu();
            //Fall through to handle the right-click normally (will open new menu)
        } else if matches!(mouse.kind, MouseEventKind::Up(_) | MouseEventKind::Moved | MouseEventKind::Drag(_)) {
            //Consume Up/Move/Drag events while menu is open - don't let them interfere
            return;
        }
    }
    
    //Check for Prompt Mode first to avoid borrow checker issues
    let current_prompt_type = if let EditorMode::Prompt { ref prompt_type, .. } = state.mode {
        Some(prompt_type.clone())
    } else {
        None
    };

    if let Some(ref prompt_type) = current_prompt_type {
        //Handle Replace UI
        if *prompt_type == PromptType::Replace || *prompt_type == PromptType::FindForReplace {
            let width = 50;
            let _height = 9;
            let x = area.width.saturating_sub(width + 2);
            let y = 1;
            
            let inner_x = x + 1;
            let inner_y = y + 1;
            
            if let MouseEventKind::Down(MouseButton::Left) = mouse.kind {
                
                //Row 1: Find Input (y+1)
                if my == inner_y {
                    //Input: x+1 .. x+37 (Widen click area)
                    if mx >= inner_x && mx < inner_x + 36 {
                        //Switch to FindForReplace
                        if *prompt_type != PromptType::FindForReplace {
                            state.handle_action(Action::Debug("OpenFindInReplacePrompt".to_string()));
                        }
                    }
                    //Regex: x+37 .. x+40
                    if mx >= inner_x + 36 && mx < inner_x + 39 {
                        state.find_regex = !state.find_regex;
                        state.on_find_settings_changed();
                        state.handle_action(Action::RepeatFind); //Trigger search
                    }
                    //Case: x+40 .. x+43
                    if mx >= inner_x + 39 && mx < inner_x + 42 {
                        state.find_case_sensitive = !state.find_case_sensitive;
                        state.on_find_settings_changed();
                        state.handle_action(Action::RepeatFind); //Trigger search
                    }
                }
                
                //Row 2: Replace Input (y+3)
                if my == inner_y + 2 {
                    //Input: x+1 .. x+48 (Widen click area)
                    if mx >= inner_x && mx < inner_x + 48 {
                        //Switch to Replace
                        if *prompt_type != PromptType::Replace {
                            state.handle_action(Action::Debug("OpenReplacePrompt".to_string()));
                        }
                    }
                }
                
                //Row 3: Search/Replace Buttons (y+5)
                if my == inner_y + 4 {
                    //Prev: x+1 .. x+11
                    if mx >= inner_x && mx < inner_x + 10 {
                        state.handle_action(Action::RepeatFindReverse);
                    }
                    //Next: x+12 .. x+22
                    if mx >= inner_x + 11 && mx < inner_x + 21 {
                        state.handle_action(Action::RepeatFind);
                    }
                    //Replace: x+23 .. x+36
                    if mx >= inner_x + 22 && mx < inner_x + 35 {
                        state.handle_action(Action::Debug("ReplaceCurrent".to_string()));
                    }
                    //All: x+37 .. x+46
                    if mx >= inner_x + 36 && mx < inner_x + 45 {
                        state.handle_action(Action::Debug("ReplaceAll".to_string()));
                    }
                }

                //Row 4: Cancel / Exit (y+7)
                if my == inner_y + 6 {
                    if mx >= inner_x && mx < inner_x + 12 {
                        state.handle_action(Action::PromptCancel);
                    }
                    if mx >= inner_x + 13 && mx < inner_x + 25 {
                        state.handle_action(Action::PromptExit);
                    }
                }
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
            
            if let MouseEventKind::Down(MouseButton::Left) = mouse.kind {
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

                //Row 2: Prev / Next buttons
                if my == inner_y + 2 {
                    if mx >= inner_x && mx < inner_x + 12 {
                        state.handle_action(Action::RepeatFindReverse);
                    }
                    if mx >= inner_x + 13 && mx < inner_x + 25 {
                        state.handle_action(Action::RepeatFind);
                    }
                }

                //Row 3: Cancel / Exit
                if my == inner_y + 4 {
                    if mx >= inner_x && mx < inner_x + 12 {
                        state.handle_action(Action::PromptCancel);
                    }
                    if mx >= inner_x + 13 && mx < inner_x + 25 {
                        state.handle_action(Action::PromptExit);
                    }
                }
            }
            return;
        }
    }
    //Handle Prompt Mode Mouse Events (Normal Prompts)
    if let EditorMode::Prompt { ref mut selected_option, ref mut scroll_offset, ref completion_options, ref prompt_type, ref base_dir, ref input, .. } = state.mode {
        //Re-calculate layout to find where we clicked
        //This duplicates logic from ui.rs, which is not ideal but necessary without a shared layout engine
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
        
        //Inner layout
        //Block takes 1 char border
        let inner_area = Rect {
            x: popup_area.x + 1,
            y: popup_area.y + 1,
            width: popup_area.width.saturating_sub(2),
            height: popup_area.height.saturating_sub(2),
        };

        let chunks = Layout::default()
            .direction(LayoutDirection::Vertical)
            .constraints([
                Constraint::Length(3), //Input box
                Constraint::Min(1),    //List
            ])
            .split(inner_area);
        
        let list_area = chunks[1];
        
        let is_open_prompt = *prompt_type == PromptType::Open;
        let base_dir_clone = base_dir.clone();
        let input_clone = input.clone();

        match mouse.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                
                //Check title bar buttons (new file/folder) for Open prompt
                let title_y = popup_area.y;
                if my == title_y && mx >= popup_area.x && mx < popup_area.x + popup_area.width && is_open_prompt {
                    //Derive width from actual button text to match render
                    let button_text = format!(" {} {}", "\u{ea7f}", "\u{ea80}");
                    let button_w = UnicodeWidthStr::width(button_text.as_str()) as u16;
                    let available = popup_area.width.saturating_sub(1); //border
                    let padding = available.saturating_sub(button_w);
                    let button_start_x = popup_area.x + padding;

                    let bw = button_w.max(2);
                    let half = bw / 2;
                    let mid = button_start_x + half;
                    let end = button_start_x + bw;

                    if mx < mid {
                        let _ = selected_option;
                        let _ = scroll_offset;
                        let _ = completion_options;
                        state.start_inline_new_file(None);
                        return;
                    } else if mx < end {
                        let _ = selected_option;
                        let _ = scroll_offset;
                        let _ = completion_options;
                        state.start_inline_new_folder(None);
                        return;
                    }
                }

                if mx >= list_area.x && mx < list_area.x + list_area.width &&
                   my >= list_area.y && my < list_area.y + list_area.height {
                    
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
                                state.handle_action(Action::InsertNewline);
                                return;
                            }
                            *selected_option = index;
                        }
                    }
                }

                let bottom_y = popup_area.y + popup_area.height - 1;
                if my == bottom_y && mx >= popup_area.x && mx < popup_area.x + popup_area.width {
                    
                    let center_x = popup_area.x + popup_area.width / 2;
                    let start_x = center_x.saturating_sub(23 / 2);
                    
                    let open_start = start_x + 3;
                    let open_end = open_start + 4;
                    
                    let cancel_start = start_x + 14;
                    let cancel_end = cancel_start + 6;
                    
                    if mx >= open_start && mx < open_end {
                        state.handle_action(Action::InsertNewline); //Confirm
                        return;
                    }
                    
                    if mx >= cancel_start && mx < cancel_end {
                        state.handle_action(Action::Quit); //Cancel
                        return;
                    }
                }
            }
            MouseEventKind::Down(MouseButton::Right) => {
                //Right-click on item in prompt list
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
                        *selected_option = index;
                        //Get the selected path
                        let selected_str = &completion_options[index];
                        
                        //Build the full path using cloned input
                        let prefix = if let Some(idx) = input_clone.rfind('/') {
                            &input_clone[..=idx]
                        } else {
                            ""
                        };
                        
                        let full_input = format!("{}{}", prefix, selected_str);
                        let expanded = if full_input.starts_with("~") {
                            if let Ok(home) = std::env::var("HOME") {
                                full_input.replacen("~", &home, 1)
                            } else { full_input }
                        } else { full_input };
                        
                        let path = base_dir_clone.join(&expanded);
                        let is_dir = selected_str.ends_with('/') || path.is_dir();
                        
                        let selection = crate::state::ContextSelection {
                            path,
                            is_dir,
                            location: crate::state::ContextLocation::OpenDialog,
                        };
                        
                        let _ = selected_option;
                        let _ = scroll_offset;
                        let _ = completion_options;
                        state.set_context_menu((mx, my), selection);
                        return;
                    }
                }
            }
            MouseEventKind::ScrollDown => {
                if *selected_option < completion_options.len().saturating_sub(1) {
                    *selected_option += 1;
                    //Adjust scroll
                    if *selected_option >= *scroll_offset + 10 { //Assuming 10 visible items approx
                        *scroll_offset = *selected_option + 1 - 10;
                    }
                }
            }
            MouseEventKind::ScrollUp => {
                if *selected_option > 0 {
                    *selected_option -= 1;
                    //Adjust scroll
                    if *selected_option < *scroll_offset {
                        *scroll_offset = *selected_option;
                    }
                }
            }
            _ => {}
        }
        return;
    }

    //Calculate panel areas (must match ui.rs layout)
    let mut main_x = area.x;
    let mut main_width = area.width;
    let mut main_height = area.height.saturating_sub(1); //Reserve 1 for status bar
    let explorer_area = if state.show_file_explorer {
        let desired = state.explorer_width;
        let max_width = area.width.saturating_sub(20).max(5);
        let width = desired.clamp(10, max_width).min(area.width / 2);
        state.explorer_width = width;
        main_x = area.x + width;
        main_width = main_width.saturating_sub(width);
        Some(Rect {
            x: area.x,
            y: area.y,
            width,
            height: main_height,
        })
    } else {
        None
    };
    
    let terminal_area = if state.show_terminal {
        let desired = state.terminal_height;
        let max_height = main_height.saturating_sub(3).max(3);
        let height = desired.clamp(3, max_height);
        state.terminal_height = height;
        main_height = main_height.saturating_sub(height);
        Some(Rect {
            x: main_x,
            y: area.y + main_height,
            width: main_width,
            height,
        })
    } else {
        None
    };
    
    let editor_area = Rect {
        x: main_x,
        y: area.y,
        width: main_width,
        height: main_height,
    };
    
    let mx = mouse.column;
    let my = mouse.row;

    // Track which panel is hovered for keyboard scroll commands
    state.explorer_hovered = if let Some(exp_area) = explorer_area {
        mx >= exp_area.x && mx < exp_area.x + exp_area.width 
            && my >= exp_area.y && my < exp_area.y + exp_area.height
    } else {
        false
    };
    //Handle drag start/stop and live resize for explorer/terminal dividers
    match mouse.kind {
        MouseEventKind::Down(MouseButton::Left) => {
            if let Some(exp_area) = explorer_area {
                let divider_x = exp_area.x + exp_area.width;
                if mx == divider_x && my >= exp_area.y && my < exp_area.y + exp_area.height {
                    state.dragging_panel = Some(PanelDrag::Explorer);
                    return;
                }
            }
            if let Some(term_area) = terminal_area {
                let divider_y = term_area.y;
                if my == divider_y && mx >= term_area.x && mx < term_area.x + term_area.width {
                    state.dragging_panel = Some(PanelDrag::Terminal);
                    return;
                }
            }
        }
        MouseEventKind::Up(_) => {
            state.dragging_panel = None;
        }
        MouseEventKind::Drag(MouseButton::Left) | MouseEventKind::Moved => {
            match state.dragging_panel {
                Some(PanelDrag::Explorer) => {
                    let max_width = area.width.saturating_sub(20).max(5);
                    let new_width = (mx.saturating_sub(area.x) + 1).clamp(10, max_width).min(area.width / 2);
                    state.explorer_width = new_width;
                    return;
                }
                Some(PanelDrag::Terminal) => {
                    let main_h = area.height.saturating_sub(1);
                    let max_h = main_h.saturating_sub(3).max(3);
                    //terminal height is from divider to bottom of main area
                    let new_height = (area.y + main_h).saturating_sub(my).clamp(3, max_h);
                    state.terminal_height = new_height;
                    return;
                }
                None => {}
            }
        }
        _ => {}
    }
    
    //Handle file explorer clicks
    if let Some(exp_area) = explorer_area
        && mx >= exp_area.x && mx < exp_area.x + exp_area.width 
        && my >= exp_area.y && my < exp_area.y + exp_area.height 
    {
        match mouse.kind {
                MouseEventKind::Down(MouseButton::Left) => {
                    state.unfocus_terminal();
                    
                    //No header buttons; allow header clicks to fall through (no selection triggered for y == exp_area.y)
                    if my == exp_area.y {
                        return;
                    }
                    
                    //Header is at y=0, content starts at y=1
                    if my > exp_area.y {
                        let row = (my - exp_area.y - 1) as usize; //-1 for header
                        let index = state.explorer_scroll + row;
                        let visible_height = (exp_area.height.saturating_sub(1)) as usize; // -1 for header
                        if index < state.explorer_entries.len() {
                            if state.explorer_selected == index {
                                //Double click - toggle/open
                                state.explorer_toggle_or_open();
                            } else {
                                state.explorer_selected = index;
                                // Auto-scroll if clicking top or bottom visible item
                                if row == 0 && state.explorer_scroll > 0 {
                                    // Clicked topmost visible - scroll up to center it
                                    let scroll_amount = visible_height / 2;
                                    state.explorer_scroll = state.explorer_scroll.saturating_sub(scroll_amount);
                                } else if row == visible_height.saturating_sub(1) && index + 1 < state.explorer_entries.len() {
                                    // Clicked bottommost visible - scroll down to center it
                                    let scroll_amount = visible_height / 2;
                                    let max_scroll = state.explorer_entries.len().saturating_sub(visible_height);
                                    state.explorer_scroll = (state.explorer_scroll + scroll_amount).min(max_scroll);
                                }
                            }
                        }
                    }
                }
                MouseEventKind::Down(MouseButton::Right) => {
                    state.unfocus_terminal();
                    //Right-click in content area
                    if my > exp_area.y {
                        let row = (my - exp_area.y - 1) as usize;
                        let index = state.explorer_scroll + row;
                        if index < state.explorer_entries.len() {
                            state.explorer_selected = index;
                            if let Some(entry) = state.explorer_entries.get(index) {
                                let selection = crate::state::ContextSelection {
                                    path: entry.path.clone(),
                                    is_dir: entry.is_dir,
                                    location: crate::state::ContextLocation::Explorer,
                                };
                                state.set_context_menu((mx, my), selection);
                            }
                        } else {
                            //Empty space: show limited menu targeting the root
                            let selection = crate::state::ContextSelection {
                                path: state.explorer_root.clone(),
                                is_dir: true,
                                location: crate::state::ContextLocation::ExplorerEmpty,
                            };
                            state.set_context_menu((mx, my), selection);
                        }
                    } else {
                        //Header area counts as empty-space menu
                        let selection = crate::state::ContextSelection {
                            path: state.explorer_root.clone(),
                            is_dir: true,
                            location: crate::state::ContextLocation::ExplorerEmpty,
                        };
                        state.set_context_menu((mx, my), selection);
                    }
                }
                MouseEventKind::ScrollDown => {
                    state.explorer_select_next();
                }
                MouseEventKind::ScrollUp => {
                    state.explorer_select_prev();
                }
                _ => {}
            }
            return;
    }
    
    //Handle terminal clicks
    if let Some(term_area) = terminal_area
        && mx >= term_area.x && mx < term_area.x + term_area.width 
        && my >= term_area.y && my < term_area.y + term_area.height 
    {
        if let MouseEventKind::Down(MouseButton::Left) = mouse.kind {
            state.focus_terminal();
            
            //Check if clicking on tab bar (row 1 = y+1)
            let tab_bar_y = term_area.y + 1;
            if my == tab_bar_y {
                //Parse tab positions - Layout: " TERMINAL   tab1 ×  + "
                //TERMINAL label takes about 12 characters
                let mut x_pos = term_area.x + 12; //After "TERMINAL  "
                
                for (i, tab) in state.terminal_tabs.iter().enumerate() {
                    //Calculate actual tab width including spaces
                    let tab_content_width = tab.title.len() as u16 + 2; //" title "
                    let close_width = if state.terminal_tabs.len() > 1 { 3 } else { 0 }; //" × "
                    let total_tab_width = tab_content_width + close_width + 1; //+1 for separator
                    
                    if mx >= x_pos && mx < x_pos + total_tab_width {
                        if state.terminal_tabs.len() > 1 {
                            //Check if clicking close button (last 3 chars " × ")
                            let close_start = x_pos + tab_content_width;
                            if mx >= close_start && mx < close_start + 3 {
                                state.terminal_close_tab(i);
                                return;
                            }
                        }
                        state.terminal_switch_tab(i);
                        return;
                    }
                    x_pos += total_tab_width;
                }
                
                //Check if clicking "+ " button (new tab) - it's after all tabs
                if mx >= x_pos && mx < x_pos + 4 {
                    state.terminal_add_tab();
                    return;
                }
            }
        }
        return;
    }
    
    //Unfocus terminal only when clicking in editor area (not just hovering)
    if let MouseEventKind::Down(MouseButton::Left) = mouse.kind {
        state.unfocus_terminal();
    }

    let (content_width, line_num_width) = editor_metrics(state, editor_area);
    state.clamp_scroll_position(content_width);

    //Adjust mouse coordinates relative to editor area
    let rel_row = my.saturating_sub(editor_area.y) as usize;
    let rel_col = mx.saturating_sub(editor_area.x);

    match mouse.kind {
        MouseEventKind::Down(MouseButton::Left) => {
            let (line_idx, wrap_idx) = state.advance_visual_position(
                state.scroll_line,
                state.scroll_wrap,
                rel_row,
                content_width,
            );
            let gutter = (line_num_width as u16 + 1).min(editor_area.width);
            let text_col = rel_col.saturating_sub(gutter) as usize;
            let byte_idx = state.byte_for_visual_col(line_idx, wrap_idx, text_col, content_width);

            if mouse.modifiers.contains(KeyModifiers::ALT) {
                // Add cursor at clicked position (M-click)
                state.cursors.push(crate::state::Cursor::new(byte_idx));
                state.main_cursor_idx = state.cursors.len().saturating_sub(1);
            } else {
                state.cursors = vec![crate::state::Cursor::new(byte_idx)];
                state.main_cursor_idx = 0;
            }
        }
        MouseEventKind::Drag(MouseButton::Left) => {
            let (line_idx, wrap_idx) = state.advance_visual_position(
                state.scroll_line,
                state.scroll_wrap,
                rel_row,
                content_width,
            );
            let gutter = (line_num_width as u16 + 1).min(editor_area.width);
            let text_col = rel_col.saturating_sub(gutter) as usize;
            let byte_idx = state.byte_for_visual_col(line_idx, wrap_idx, text_col, content_width);

            let cursor = &mut state.cursors[state.main_cursor_idx];
            if cursor.anchor.is_none() {
                cursor.anchor = Some(cursor.head);
            }
            cursor.head = byte_idx;
        }
        MouseEventKind::ScrollDown => {
            let rows_to_scroll = 3;
            let (new_line, new_wrap) = state.advance_visual_position(
                state.scroll_line,
                state.scroll_wrap,
                rows_to_scroll,
                content_width,
            );
            state.scroll_line = new_line;
            state.scroll_wrap = new_wrap;
        }
        MouseEventKind::ScrollUp => {
            let rows_to_scroll = 3;
            let (new_line, new_wrap) = state.retreat_visual_position(
                state.scroll_line,
                state.scroll_wrap,
                rows_to_scroll,
                content_width,
            );
            state.scroll_line = new_line;
            state.scroll_wrap = new_wrap;
        }
        _ => {}
    }
}

fn editor_metrics(state: &EditorState, area: Rect) -> (usize, usize) {
    let total_lines = state.buffer.len_lines().max(1);
    let line_num_width = total_lines.to_string().len() + 1;
    let mut content_width = area
        .width
        .saturating_sub(line_num_width as u16 + 1) as usize;
    if content_width == 0 {
        content_width = 1;
    }
    (content_width, line_num_width)
}
