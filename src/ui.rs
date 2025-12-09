use ratatui::{
    Frame,
    layout::{Rect, Layout, Constraint, Direction, Alignment},
    style::{Color, Style, Modifier},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, List, ListItem, Clear, ListState},
};
use crate::state::{EditorState, EditorMode, PromptType, TAB_WIDTH};
use crate::icons;
use crate::theme::{DARK_THEME, Theme};
use crate::highlight;
use unicode_width::{UnicodeWidthStr, UnicodeWidthChar};

const TAB_BAR_HEIGHT: u16 = 1;

pub fn draw(f: &mut Frame, state: &mut EditorState) {
    let area = f.area();
    
    //Set background color for the entire editor
    let bg_block = Block::default().style(Style::default().bg(DARK_THEME.bg));
    f.render_widget(bg_block, area);

    //Tab bar at top
    let tab_area = Rect { x: area.x, y: area.y, width: area.width, height: TAB_BAR_HEIGHT.min(area.height) };

    //Calculate layout based on visible panels below tab bar
    let mut main_x = area.x;
    let mut main_width = area.width;
    let mut main_height = area.height.saturating_sub(tab_area.height).saturating_sub(1); //Reserve 1 for status bar
    let main_y = area.y + tab_area.height;
    
    //File explorer on the left
    let explorer_area = if state.show_file_explorer {
        let desired = state.explorer_width;
        let max_width = area.width.saturating_sub(20).max(5); //leave room for editor
        let width = desired.clamp(10, max_width).min(area.width / 2);
        state.explorer_width = width; //persist clamped value
        main_x = area.x + width;
        main_width = main_width.saturating_sub(width);
        Some(Rect {
            x: area.x,
            y: main_y,
            width,
            height: main_height,
        })
    } else {
        None
    };
    
    //Terminal at the bottom
    let terminal_area = if state.show_terminal {
        let desired = state.terminal_height;
        let max_height = main_height.saturating_sub(3).max(3);
        let height = desired.clamp(3, max_height);
        state.terminal_height = height;
        main_height = main_height.saturating_sub(height);
        Some(Rect {
            x: main_x,
            y: main_y + main_height,
            width: main_width,
            height,
        })
    } else {
        None
    };
    
    //Editor area (what remains)
    let editor_area = Rect {
        x: main_x,
        y: main_y,
        width: main_width,
        height: main_height,
    };
    
    let status_area = Rect {
        x: area.x,
        y: area.y + area.height.saturating_sub(1),
        width: area.width,
        height: 1,
    };

    render_tab_bar(f, state, tab_area);
    
    //Render file explorer if visible
    if let Some(explorer_rect) = explorer_area {
        render_file_explorer(f, state, explorer_rect);
    }
    
    //Render the editor content (don't set cursor if terminal is focused)
    render_editor(f, state, editor_area, !state.terminal_focused);
    
    //Render terminal if visible
    if let Some(terminal_rect) = terminal_area {
        render_terminal(f, state, terminal_rect);
    }
    
    //Render the status line
    render_status_line(f, state, status_area);

    //Render Prompt if active
    if let EditorMode::Prompt { prompt_type, input, cursor_idx, completion_options, selected_option, scroll_offset, .. } = &state.mode {
        render_prompt(f, area, prompt_type, input, *cursor_idx, completion_options, *selected_option, *scroll_offset, state);
    }

    //Unsaved changes dialog
    if let EditorMode::ConfirmUnsaved { tab_index } = state.mode {
        render_unsaved_dialog(f, area, state, tab_index);
    }
    
    //Render context menu LAST so it appears on top of everything
    if let Some((cx, cy)) = state.context_menu_pos {
        render_context_menu(f, state, cx, cy);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_prompt(f: &mut Frame, area: Rect, prompt_type: &PromptType, input: &str, cursor_idx: usize, options: &[String], selected_option: usize, scroll_offset: usize, state: &EditorState) {
    let title = match prompt_type {
        PromptType::SaveAs => "Save As",
        PromptType::Open => "Open File",
        PromptType::Find => "Find",
        PromptType::Replace => "Replace",
        PromptType::Command => "Command Palette",
        PromptType::FindForReplace => "Find (Replace)",
        PromptType::NewFile => "New File",
        PromptType::NewFolder => "New Folder",
        PromptType::ContextMenu => "Context Menu",
    };

    //Compact UI for Find/Replace (Top Right)
    if *prompt_type == PromptType::Find || *prompt_type == PromptType::Replace || *prompt_type == PromptType::FindForReplace {
        let width = 50;
        let height = if *prompt_type == PromptType::Replace || *prompt_type == PromptType::FindForReplace { 9 } else { 7 };
        let x = area.width.saturating_sub(width + 2);
        let y = 1; //Below status bar? No, status bar is bottom. Top right.
        
        let popup_area = Rect {
            x,
            y,
            width,
            height,
        };
        
        f.render_widget(Clear, popup_area);
        
        let block = Block::default()
            .title(title)
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Blue))
            .style(Style::default().bg(Color::Rgb(30, 30, 30)));
            
        f.render_widget(block.clone(), popup_area);
        
        let inner_area = block.inner(popup_area);
        
        if *prompt_type == PromptType::Replace || *prompt_type == PromptType::FindForReplace {
             //Layout:
             //Row 1: Find Input (with toggles)
             //Row 2: Replace Input
             //Row 3: Buttons
             
             let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(1), //Find
                    Constraint::Length(1), //Spacer
                    Constraint::Length(1), //Replace
                    Constraint::Length(1), //Spacer
                    Constraint::Length(1), //Buttons
                    Constraint::Length(1), //Cancel/Exit
                ])
                .split(inner_area);
             
             //Find Input
             let find_text = if *prompt_type == PromptType::FindForReplace { input } else { &state.find_query };
             let find_style = if *prompt_type == PromptType::FindForReplace { Style::default().fg(Color::White) } else { Style::default().fg(Color::Gray) };
             
             //Toggles
             let regex_style = if state.find_regex { Style::default().bg(Color::Blue).fg(Color::White) } else { Style::default().fg(Color::Gray) };
             let case_style = if state.find_case_sensitive { Style::default().bg(Color::Blue).fg(Color::White) } else { Style::default().fg(Color::Gray) };
             
             let find_line = Line::from(vec![
                 Span::styled("Find: ", Style::default().fg(Color::Cyan)),
                 Span::styled(format!("{:width$}", find_text, width=30), find_style),
                 Span::styled(" 󰑑 ", regex_style),
                 Span::styled("  ", case_style),
             ]);
             f.render_widget(Paragraph::new(find_line), chunks[0]);
             
             //Replace Input
             let replace_text = if *prompt_type == PromptType::Replace { input } else { &state.replace_query };
             let replace_style = if *prompt_type == PromptType::Replace { Style::default().fg(Color::White) } else { Style::default().fg(Color::Gray) };
             
             let replace_line = Line::from(vec![
                 Span::styled("Repl: ", Style::default().fg(Color::Cyan)),
                 Span::styled(replace_text, replace_style),
             ]);
             f.render_widget(Paragraph::new(replace_line), chunks[2]);
             
             //Buttons
             let buttons = Line::from(vec![
                 Span::styled(" [ Prev] ", Style::default().fg(Color::White).bg(Color::Rgb(50, 50, 50))),
                 Span::raw(" "),
                 Span::styled(" [ Next] ", Style::default().fg(Color::White).bg(Color::Rgb(50, 50, 50))),
                 Span::raw(" "),
                 Span::styled(" [ Replace] ", Style::default().fg(Color::White).bg(Color::Rgb(50, 50, 50))),
                 Span::raw(" "),
                 Span::styled(" [ All] ", Style::default().fg(Color::White).bg(Color::Rgb(50, 50, 50))),
             ]);
             f.render_widget(Paragraph::new(buttons), chunks[4]);

             let exit_line = Line::from(vec![
                 Span::styled(" [Cancel] ", Style::default().fg(Color::White).bg(Color::Rgb(80, 30, 30))),
                 Span::raw(" "),
                 Span::styled(" [Exit] ", Style::default().fg(Color::White).bg(Color::Rgb(30, 80, 30))),
             ]);
             f.render_widget(Paragraph::new(exit_line), chunks[5]);
             
             //Cursor
             if *prompt_type == PromptType::FindForReplace {
                 f.set_cursor_position((inner_area.x + 6 + cursor_idx as u16, inner_area.y));
             } else {
                 f.set_cursor_position((inner_area.x + 6 + cursor_idx as u16, inner_area.y + 2));
             }
             
        } else if *prompt_type == PromptType::Find {
             //Find UI with toggles
             let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(1), //Find
                    Constraint::Length(1), //Spacer
                    Constraint::Length(1), //Prev/Next
                    Constraint::Length(1), //Spacer
                    Constraint::Length(1), //Cancel/Exit
                ])
                .split(inner_area);
             
             //Find Input
             let find_text = input;
             let find_style = Style::default().fg(Color::White);
             
             //Toggles
             let regex_style = if state.find_regex { Style::default().bg(Color::Blue).fg(Color::White) } else { Style::default().fg(Color::Gray) };
             let case_style = if state.find_case_sensitive { Style::default().bg(Color::Blue).fg(Color::White) } else { Style::default().fg(Color::Gray) };
             
             let find_line = Line::from(vec![
                 Span::styled("Find: ", Style::default().fg(Color::Cyan)),
                 Span::styled(format!("{:width$}", find_text, width=30), find_style),
                 Span::styled(" 󰑑 ", regex_style),
                 Span::styled("  ", case_style),
                 Span::styled("  ", Style::default().fg(Color::Gray)), //Toggle Replace (Expand)
             ]);
             f.render_widget(Paragraph::new(find_line), chunks[0]);

             let nav_line = Line::from(vec![
                 Span::styled(" [ Prev] ", Style::default().fg(Color::White).bg(Color::Rgb(50, 50, 50))),
                 Span::raw(" "),
                 Span::styled(" [ Next] ", Style::default().fg(Color::White).bg(Color::Rgb(50, 50, 50))),
             ]);
             f.render_widget(Paragraph::new(nav_line), chunks[2]);

             let exit_line = Line::from(vec![
                 Span::styled(" [Cancel] ", Style::default().fg(Color::White).bg(Color::Rgb(80, 30, 30))),
                 Span::raw(" "),
                 Span::styled(" [Exit] ", Style::default().fg(Color::White).bg(Color::Rgb(30, 80, 30))),
             ]);
             f.render_widget(Paragraph::new(exit_line), chunks[4]);
             
             f.set_cursor_position((inner_area.x + 6 + cursor_idx as u16, chunks[0].y));
        } else {
            let input_widget = Paragraph::new(input)
                .style(Style::default().fg(Color::White));
            f.render_widget(input_widget, inner_area);
            
            f.set_cursor_position((inner_area.x + cursor_idx as u16, inner_area.y));
        }
        return;
    }

    //Center the dialog for others
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage(20),
            Constraint::Percentage(60),
            Constraint::Percentage(20),
        ])
        .split(area);

    let horizontal_layout = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(20),
            Constraint::Percentage(60),
            Constraint::Percentage(20),
        ])
        .split(popup_layout[1]);
    
    let popup_area = horizontal_layout[1];

    //Clear background
    f.render_widget(Clear, popup_area);

    //Add buttons to title for file/folder prompts
    let title_line = if *prompt_type == PromptType::Open {
        let new_file_icon = "\u{ea7f}";
        let new_folder_icon = "\u{ea80}";
        Line::from(vec![
            Span::raw(title),
            Span::raw("  "),
            Span::styled(new_file_icon, Style::default().fg(Color::Rgb(200, 200, 200))),
            Span::raw(" "),
            Span::styled(new_folder_icon, Style::default().fg(Color::Rgb(200, 200, 200))),
        ])
    } else {
        Line::from(title)
    };

    let block = Block::default()
        .title(title_line)
        .title_bottom(Line::from(vec![
            Span::raw(" [ "),
            Span::styled("Open", Style::default().fg(Color::White)),
            Span::raw(" ] "),
            Span::raw(" "),
            Span::raw(" [ "),
            Span::styled("Cancel", Style::default().fg(Color::White)),
            Span::raw(" ] "),
        ]).alignment(Alignment::Center))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Blue)) //Blue border
        .style(Style::default().bg(Color::Rgb(30, 30, 30))); //Dark background
    
    f.render_widget(block.clone(), popup_area);


    //Inner layout for Input and List
    let inner_area = block.inner(popup_area);
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), //Input box
            Constraint::Min(1),    //List
        ])
        .split(inner_area);

    //Input Box
    let input_title = match prompt_type {
        PromptType::Command => "Command Palette",
        PromptType::Find => "Find",
        PromptType::Replace => "Replace",
        _ => "Search / Path",
    };
    let input_widget = Paragraph::new(input)
        .style(Style::default().fg(Color::White).bg(Color::Rgb(30, 30, 30))) //#1e1e1e like
        .block(Block::default().borders(Borders::ALL).title(input_title).style(Style::default().bg(Color::Rgb(30, 30, 30))));
    f.render_widget(input_widget, chunks[0]);

    //Cursor in input box
    f.set_cursor_position((chunks[0].x + 1 + cursor_idx as u16, chunks[0].y + 1));

    //File List
    let items: Vec<ListItem> = options
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let (icon_symbol, icon_color) = if *prompt_type == PromptType::Command {
                 match s.as_str() {
                     "Quit" => ("", Color::Red),
                     "Force Quit" => ("", Color::Red),
                     "Save" => ("", Color::Green),
                     "Save As" => ("", Color::Yellow),
                     "Open" => ("", Color::Blue),
                     "Find" => ("", Color::Cyan),
                     "Replace" => ("", Color::Cyan),
                     "Undo" => ("", Color::Yellow),
                     "Redo" => ("", Color::Yellow),
                     "Copy" => ("", Color::White),
                     "Cut" => ("", Color::White),
                     "Paste" => ("", Color::White),
                     "Select All" => ("", Color::White),
                     "Clear Selection" => ("", Color::White),
                     "Help" => ("", Color::Magenta),
                     _ => ("", Color::White),
                 }
            } else {
                let is_dir = s.ends_with('/');
                let clean_name = s.trim_end_matches('/');
                let icon = icons::get_icon(clean_name, is_dir);
                (icon.symbol, icon.color)
            };
            
            let content = Line::from(vec![
                Span::styled(format!("{} ", icon_symbol), Style::default().fg(icon_color)),
                Span::raw(s),
            ]);

            let style = if i == selected_option {
                Style::default().fg(Color::Black).bg(Color::Rgb(180, 213, 254)).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::Gray).bg(Color::Rgb(30, 30, 30))
            };
            ListItem::new(content).style(style)
        })
        .collect();

    let list_title = if *prompt_type == PromptType::Command { "Commands" } else { "Files" };
    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(list_title).style(Style::default().bg(Color::Rgb(30, 30, 30))))
        .highlight_style(Style::default().add_modifier(Modifier::BOLD));
    
    let mut list_state = ListState::default();
    list_state.select(Some(selected_option));
    *list_state.offset_mut() = scroll_offset;

    f.render_stateful_widget(list, chunks[1], &mut list_state);
}

fn render_unsaved_dialog(f: &mut Frame, area: Rect, state: &EditorState, tab_index: usize) {
    let width: u16 = 64;
    let height: u16 = 7;
    let x = area.x + (area.width.saturating_sub(width)) / 2;
    let y = area.y + (area.height.saturating_sub(height)) / 2;
    let popup = Rect { x, y, width, height };
    let theme = &DARK_THEME;

    f.render_widget(Clear, popup);

    let title = "Unsaved Changes!";
    let block = Block::default()
        .title(title)
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Red))
        .style(Style::default().bg(Color::Rgb(25, 25, 25)));
    f.render_widget(block.clone(), popup);
    let inner = block.inner(popup);

    let filename = state.tab_display_name(tab_index);
    let msg = format!("Do you want to save the changes to {}?", filename);
    let sub = "Your changes will be lost if you don't save them.";

    let save_lbl = "  [Save]  ";
    let dont_lbl = "  [Don't Save]  ";
    let cancel_lbl = "  [Cancel]  ";
    let gap = 2usize;
    let total_btn_len = save_lbl.len() + dont_lbl.len() + cancel_lbl.len() + gap * 2;
    let start_pad = inner.width as usize / 2usize;
    let start_pad = start_pad.saturating_sub(total_btn_len / 2);
    let button_line = format!(
        "{pad}{save}{gap1}{dont}{gap2}{cancel}",
        pad = " ".repeat(start_pad),
        save = save_lbl,
        gap1 = " ".repeat(gap),
        dont = dont_lbl,
        gap2 = " ".repeat(gap),
        cancel = cancel_lbl,
    );

    let text = vec![
        Line::from(Span::styled(msg, Style::default().fg(theme.fg))),
        Line::from(Span::styled(sub, Style::default().fg(Color::Gray))),
        Line::from(Span::raw("")),
        Line::from(Span::styled(button_line, Style::default().fg(Color::White))),
    ];

    let paragraph = Paragraph::new(text).alignment(Alignment::Left);
    f.render_widget(paragraph, inner);
}


fn render_editor(f: &mut Frame, state: &mut EditorState, area: Rect, set_cursor: bool) {
    let theme = &DARK_THEME;
    let show_cursor = matches!(state.mode, EditorMode::Normal) && set_cursor;

    let highlight_matches = state.should_highlight_matches();
    let total_lines = state.buffer.len_lines().max(1);
    let line_num_width = total_lines.to_string().len() + 1;
    let mut content_width = area
        .width
        .saturating_sub(line_num_width as u16 + 1) as usize;
    if content_width == 0 {
        content_width = 1;
    }
    let visible_rows = area.height as usize;

    state.clamp_scroll_position(content_width);

    let main_cursor_idx = state.main_cursor_idx;
    let main_cursor_head = state.cursors[main_cursor_idx].head;
    let cursor_line = state.buffer.byte_to_line(main_cursor_head);
    let cursor_wrap = state.wrap_index_for_byte(cursor_line, main_cursor_head, content_width);

    //If the cursor is outside the current viewport, jump scroll to it immediately
    let (top_line, top_wrap) = (state.scroll_line, state.scroll_wrap);
    let (bottom_line, bottom_wrap) = state.advance_visual_position(
        top_line,
        top_wrap,
        visible_rows.saturating_sub(1),
        content_width,
    );
    let cursor_above = cursor_line < top_line || (cursor_line == top_line && cursor_wrap < top_wrap);
    let cursor_below = cursor_line > bottom_line || (cursor_line == bottom_line && cursor_wrap > bottom_wrap);
    if cursor_above || cursor_below {
        state.scroll_line = cursor_line;
        state.scroll_wrap = cursor_wrap;
        state.clamp_scroll_position(content_width);
    }

    let (_bottom_line, _bottom_wrap) = state.advance_visual_position(
        state.scroll_line,
        state.scroll_wrap,
        visible_rows.saturating_sub(1),
        content_width,
    );

    let segments = collect_visible_segments(state, content_width, visible_rows, total_lines);
    let visible_ranges: Vec<_> = segments
        .iter()
        .filter(|seg| seg.start_byte < seg.end_byte)
        .map(|seg| seg.start_byte..seg.end_byte)
        .collect();
    //Persist visible ranges for modes like leap
    state.visible_ranges = visible_ranges.clone();

    let highlight_spans: Vec<crate::highlight::HighlightSpan> =
        state
            .highlight
            .highlight_ranges(&state.buffer, &visible_ranges)
            .unwrap_or_default();
    let mut highlight_cursor_idx = 0usize;
    let mut match_ranges = Vec::new();
    let mut selected_ranges = Vec::new();
    let mut current_match_line: Option<usize> = None;
    let mut line_start_byte = 0;
    let leap_active = state.leap_active;
    let leap_hits: std::collections::HashSet<usize> = if leap_active {
        state.leap_targets.iter().copied().collect()
    } else {
        Default::default()
    };

    for (screen_row, segment) in segments.iter().enumerate() {
        if Some(segment.line_idx) != current_match_line {
            current_match_line = Some(segment.line_idx);
            line_start_byte = state.buffer.line_to_byte(segment.line_idx);
            let line_end_byte = if segment.line_idx + 1 < total_lines {
                state.buffer.line_to_byte(segment.line_idx + 1)
            } else {
                state.buffer.len_bytes()
            };
            if highlight_matches {
                state.fill_line_match_ranges(line_start_byte, line_end_byte, &mut match_ranges);
            } else {
                match_ranges.clear();
            }
        }

        selected_ranges.clear();
        for cursor in &state.cursors {
            if let Some(anchor) = cursor.anchor {
                let start = anchor.min(cursor.head);
                let end = anchor.max(cursor.head);
                let sel_start = start.max(segment.start_byte);
                let sel_end = end.min(segment.end_byte);
                if sel_start < sel_end {
                    selected_ranges.push((sel_start, sel_end));
                }
            }
        }

        let mut spans = Vec::new();
        let line_num_style = if segment.line_idx == cursor_line {
            Style::default().fg(theme.line_number_active_fg)
        } else {
            Style::default().fg(theme.line_number_fg)
        };
        let line_label = if segment.wrap_idx == 0 {
            format!("{:>width$} ", segment.line_idx + 1, width = line_num_width)
        } else {
            format!("{:>width$} ", "", width = line_num_width)
        };
        spans.push(Span::styled(line_label, line_num_style));

        let mut current_byte_idx = segment.start_byte;
        let mut current_span_text = String::new();
        let mut current_style = Style::default().fg(theme.fg);
        let wrap_rel_start = segment.start_byte - line_start_byte;
        let wrap_rel_end = segment.end_byte - line_start_byte;
        let line_slice = state.buffer.line(segment.line_idx);

        for c in line_slice.byte_slice(wrap_rel_start..wrap_rel_end).chars() {
            let char_len = c.len_utf8();
            let char_end = current_byte_idx + char_len;

            let mut is_selected = false;
            for (start, end) in &selected_ranges {
                if current_byte_idx < *end && char_end > *start {
                    is_selected = true;
                    break;
                }
            }

            let mut is_match = false;
            if !is_selected {
                for (start, end) in &match_ranges {
                    if current_byte_idx < *end && char_end > *start {
                        is_match = true;
                        break;
                    }
                }
            }

            let mut is_leap = false;
            if leap_active && !is_selected && !is_match {
                if leap_hits.contains(&current_byte_idx) {
                    is_leap = true;
                }
            }

            let mut is_secondary_cursor = false;
            if show_cursor {
                for (i, cursor) in state.cursors.iter().enumerate() {
                    if i != state.main_cursor_idx && cursor.head == current_byte_idx {
                        is_secondary_cursor = true;
                        break;
                    }
                }
            }

            let syntax_style = if let Some(id) = active_highlight_span(
                &highlight_spans,
                &mut highlight_cursor_idx,
                current_byte_idx,
            ) {
                style_for_highlight(highlight::highlight_name(id), theme)
            } else {
                Style::default().fg(theme.fg)
            };

            let mut style = if is_selected {
                Style::default().bg(theme.selection_bg).fg(theme.selection_fg)
            } else {
                syntax_style
            };

            if is_secondary_cursor {
                style = Style::default().bg(theme.cursor_fg).fg(theme.bg);
            } else if is_leap {
                style = Style::default().bg(Color::Rgb(80, 70, 40)).fg(theme.fg);
            } else if is_match {
                style = Style::default()
                    .bg(theme.find_highlight_bg)
                    .fg(theme.find_highlight_fg);
            }

            if c == '\t' {
                if !current_span_text.is_empty() {
                    spans.push(Span::styled(current_span_text.clone(), current_style));
                    current_span_text.clear();
                }
                let tab_style = if is_selected {
                    style
                } else {
                    Style::default().fg(Color::DarkGray)
                };
                spans.push(Span::styled(">   ", tab_style));
                current_style = style;
            } else if c == '\n' {
                if is_secondary_cursor {
                    if !current_span_text.is_empty() {
                        spans.push(Span::styled(current_span_text.clone(), current_style));
                        current_span_text.clear();
                    }
                    spans.push(Span::styled(" ", style));
                }
            } else {
                if style != current_style {
                    if !current_span_text.is_empty() {
                        spans.push(Span::styled(current_span_text.clone(), current_style));
                        current_span_text.clear();
                    }
                    current_style = style;
                }
                current_span_text.push(c);
            }

            current_byte_idx += char_len;
        }

        if !current_span_text.is_empty() {
            spans.push(Span::styled(current_span_text, current_style));
        }

        if show_cursor {
            for (i, cursor) in state.cursors.iter().enumerate() {
                if i != state.main_cursor_idx && cursor.head == current_byte_idx {
                    spans.push(Span::styled(
                        " ",
                        Style::default().bg(theme.cursor_fg).fg(theme.bg),
                    ));
                    break;
                }
            }
        }

        f.render_widget(
            Line::from(spans),
            Rect {
                x: area.x,
                y: area.y + screen_row as u16,
                width: area.width,
                height: 1,
            },
        );
    }

    if show_cursor && visible_rows > 0 {
        let mut screen_row_idx = None;
        let mut iter_line = state.scroll_line;
        let mut iter_wrap = state.scroll_wrap;
        for row in 0..visible_rows {
            if iter_line == cursor_line && iter_wrap == cursor_wrap {
                screen_row_idx = Some(row as u16);
                break;
            }
            let (next_line, next_wrap) =
                state.advance_visual_position(iter_line, iter_wrap, 1, content_width);
            if next_line == iter_line && next_wrap == iter_wrap {
                break;
            }
            iter_line = next_line;
            iter_wrap = next_wrap;
        }

        if let Some(screen_y) = screen_row_idx {
            let cursor_line_slice = state.buffer.line(cursor_line);
            let cursor_line_start = state.buffer.line_to_byte(cursor_line);
            let wraps = state.wrap_segments_for_line(cursor_line, content_width);
            let (wrap_start, _wrap_end) = wraps
                .get(cursor_wrap)
                .copied()
                .unwrap_or((0, cursor_line_slice.len_bytes()));
            let wrap_start_byte = cursor_line_start + wrap_start;
            let cursor_rel = main_cursor_head.saturating_sub(wrap_start_byte);
            let max_rel = cursor_line_slice
                .len_bytes()
                .saturating_sub(wrap_start);
            let cursor_rel = cursor_rel.min(max_rel);
            let slice = cursor_line_slice.byte_slice(wrap_start..wrap_start + cursor_rel);
            let mut visual_col = 0;
            for c in slice.chars() {
                if c == '\t' {
                    visual_col += TAB_WIDTH;
                } else {
                    visual_col += 1;
                }
            }
            let screen_x = (line_num_width + 1 + visual_col)
                .min(area.width.saturating_sub(1) as usize) as u16;
            f.set_cursor_position((area.x + screen_x, area.y + screen_y));
        }
    }
}

fn render_tab_bar(f: &mut Frame, state: &mut EditorState, area: Rect) {
    if area.height == 0 {
        return;
    }
    let theme = &DARK_THEME;
    state.ensure_active_tab_visible(area.width);
    let layout = state.tab_layout(area.width);
    let titles = state.tab_titles();
    let mut spans: Vec<Span> = Vec::new();
    let mut cursor: u16 = 0;

    //Left button
    if layout.buttons_width > 0 {
        let style = if layout.left_overflow {
            Style::default().bg(theme.status_bar_bg).fg(theme.fg)
        } else {
            Style::default().bg(theme.status_bar_bg).fg(Color::DarkGray)
        };
        spans.push(Span::styled("< ", style));
        cursor = 2;
    }

    for tab in layout.tabs {
        let idx = tab.index;
        let active = idx == state.active_tab_index;
        let style = if active {
            Style::default().bg(theme.status_bar_hbg).fg(theme.bg).add_modifier(Modifier::BOLD)
        } else {
            Style::default().bg(theme.status_bar_bg).fg(theme.fg)
        };
        let start = tab.start_x;
        if start > cursor {
            spans.push(Span::raw(" ".repeat((start - cursor) as usize)));
            cursor = start;
        }
        if let Some(title) = titles.get(idx) {
            let label = format!(" {} × ", title);
            let mut skipped = 0u16;
            let mut rendered = String::new();
            let target_width = tab.visible_width as usize;
            for ch in label.chars() {
                let cw = ch.width().unwrap_or(1) as u16;
                if skipped < tab.hidden_left {
                    skipped = skipped.saturating_add(cw);
                    continue;
                }
                let current_w = unicode_width::UnicodeWidthStr::width(rendered.as_str());
                if current_w + cw as usize > target_width {
                    break;
                }
                rendered.push(ch);
            }
            let current_w = unicode_width::UnicodeWidthStr::width(rendered.as_str());
            if current_w < target_width {
                rendered.push_str(&" ".repeat(target_width - current_w));
            }
            spans.push(Span::styled(rendered, style));
            cursor = tab.end_x;
        }
    }

    //Right button
    if layout.buttons_width > 0 {
        let right_start = 2 + layout.scrollable_width;
        if right_start > cursor {
            spans.push(Span::raw(" ".repeat((right_start - cursor) as usize)));
        }
        let style = if layout.right_overflow {
            Style::default().bg(theme.status_bar_bg).fg(theme.fg)
        } else {
            Style::default().bg(theme.status_bar_bg).fg(Color::DarkGray)
        };
        spans.push(Span::styled(" >", style));
    }

    let line = Line::from(spans);
    let block = Block::default().style(Style::default().bg(theme.status_bar_bg));
    let paragraph = Paragraph::new(line).block(block);
    f.render_widget(paragraph, area);
}

struct VisualSegment {
    line_idx: usize,
    wrap_idx: usize,
    start_byte: usize,
    end_byte: usize,
}

fn collect_visible_segments(
    state: &EditorState,
    content_width: usize,
    max_rows: usize,
    total_lines: usize,
) -> Vec<VisualSegment> {
    let mut segments = Vec::new();
    if max_rows == 0 || total_lines == 0 {
        return segments;
    }

    let mut line_idx = state.scroll_line.min(total_lines.saturating_sub(1));
    let mut wrap_idx = state.scroll_wrap;

    while segments.len() < max_rows && line_idx < total_lines {
        let wraps = state.wrap_segments_for_line(line_idx, content_width);
        if wrap_idx >= wraps.len() {
            line_idx += 1;
            wrap_idx = 0;
            continue;
        }
        let line_start = state.buffer.line_to_byte(line_idx);
        let (rel_start, rel_end) = wraps[wrap_idx];
        segments.push(VisualSegment {
            line_idx,
            wrap_idx,
            start_byte: line_start + rel_start,
            end_byte: line_start + rel_end,
        });
        wrap_idx += 1;
    }

    segments
}

fn active_highlight_span(
    spans: &[crate::highlight::HighlightSpan],
    cursor: &mut usize,
    byte_idx: usize,
) -> Option<usize> {
    while *cursor < spans.len() && spans[*cursor].range.end <= byte_idx {
        *cursor += 1;
    }
    if *cursor < spans.len() {
        let span = &spans[*cursor];
        if span.range.start <= byte_idx && byte_idx < span.range.end {
            return Some(span.highlight_id);
        }
    }
    None
}

fn style_for_highlight(name: &str, theme: &Theme) -> Style {
    let color = if name.starts_with("keyword") {
        Color::Rgb(235, 118, 0)
    } else if name.starts_with("string") {
        Color::Rgb(152, 195, 121)
    } else if name.starts_with("comment") {
        Color::Rgb(92, 99, 112)
    } else if name.starts_with("function") {
        Color::Rgb(97, 175, 239)
    } else if name.starts_with("type") {
        Color::Rgb(229, 192, 123)
    } else if name.starts_with("constant")
        || name.starts_with("number")
        || name == "boolean"
    {
        Color::Rgb(209, 154, 102)
    } else if name.contains("parameter") {
        Color::Rgb(198, 120, 221)
    } else if name.starts_with("tag") || name.starts_with("markup") {
        Color::Rgb(224, 108, 117)
    } else if name.starts_with("punctuation") || name.starts_with("operator") {
        Color::Rgb(136, 192, 208)
    } else {
        theme.fg
    };

    Style::default().fg(color)
}

fn render_status_line(f: &mut Frame, state: &EditorState, area: Rect) {
    let main_cursor = &state.cursors[state.main_cursor_idx];
    let (col, line) = state.byte_to_coord(main_cursor.head);
    
    //Get file name or "[No Name]"
    let file_name = state.file_path
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("[No Name]");
    
    let icon = icons::get_icon(file_name, false);

    //old Format: "filename | Ln X, Col Y | Status Message"
    /*
    let status_text = if !state.input_status_message.is_empty() {
        format!("{} {} | Ln {}, Col {} | {}", icon.symbol, file_name, line + 1, col + 1, state.input_status_message)
    } else if state.status_message.is_empty() {
        format!("{} {} | Ln {}, Col {} | C-q quit, C-s save, C-o open", icon.symbol, file_name, line + 1, col + 1)
    } else {
        format!("{} {} | Ln {}, Col {} | {}", icon.symbol, file_name, line + 1, col + 1, state.status_message)
    };*/
    let _rounded = "";
    let pointed = "";
    let pointedl = "";
    //form:
    //span1: icon + filename [fore white back HBG]
    //span2: pointed [fore HBG back SHBG]
    //span3: Ln X, Col Y [fore white back HBG]
    //span4: pointed [fore HBG back BG]
    //span5: status message [fore white back BG]
    //span6: enough spaces [fore  back BG]
    let xw = area.width as usize;

    let span1 = Span::styled(
        format!("{} {}", icon.symbol, file_name),
        Style::default().fg(DARK_THEME.status_bar_fg).bg(DARK_THEME.status_bar_hbg),
    );
    let span2 = Span::styled(
        pointed,
        Style::default().fg(DARK_THEME.status_bar_hbg).bg(DARK_THEME.status_bar_shbg),
    );
    let span3 = Span::styled(
        format!(" Ln {}, Col {} ", line + 1, col + 1),
        Style::default().fg(DARK_THEME.status_bar_fg).bg(DARK_THEME.status_bar_shbg),
    );
    let span4 = Span::styled(
        pointed,
        Style::default().fg(DARK_THEME.status_bar_shbg).bg(DARK_THEME.status_bar_bg),
    );
    let span5 = Span::styled(
        format!(" {}  ", if !state.input_status_message.is_empty() { &state.input_status_message } else if state.status_message.is_empty() { "C-q quit, C-s save, C-o open" } else { &state.status_message } ),
        Style::default().fg(DARK_THEME.status_bar_fg).bg(DARK_THEME.status_bar_bg),
    );
    
    let total_len_l = span1.content.width()
        + span2.content.width()
        + span3.content.width()
        + span4.content.width()
        + span5.content.width();
    let span_r1 = Span::styled(pointedl,Style::default().fg(DARK_THEME.status_bar_hbg).bg(DARK_THEME.status_bar_bg));
    let time = chrono::Local::now();
    let timestr = time.format(" %H:%M").to_string();
    let span_r2 = Span::styled(
        format!(" {} ", timestr),
        Style::default().fg(DARK_THEME.status_bar_fg).bg(DARK_THEME.status_bar_hbg),
    );
    let total_len_r = span_r1.content.width() + span_r2.content.width();
    let total_len_middle = xw.saturating_sub(total_len_l + total_len_r);
    let span6 = Span::styled(
        " ".repeat(total_len_middle),
        Style::default().fg(DARK_THEME.status_bar_bg).bg(DARK_THEME.status_bar_bg),
    );

    let status_line = Line::from(vec![span1, span2, span3, span4, span5, span6, span_r1, span_r2]);
    /*
    let status_line = Line::from(Span::styled(
        status_text,
        Style::default().bg(DARK_THEME.status_bar_bg).fg(DARK_THEME.status_bar_fg),
    ));*/
    
    f.render_widget(status_line, area);
}

fn render_file_explorer(f: &mut Frame, state: &mut EditorState, area: Rect) {
    let theme = &DARK_THEME;
    
    //Get the folder name for the title
    let folder_name = state.explorer_root
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("EXPLORER");
    
    //Header area (with different background)
    let header_area = Rect {
        x: area.x,
        y: area.y,
        width: area.width,
        height: 1,
    };
    
    let content_area = Rect {
        x: area.x,
            y: area.y + 1,
            width: area.width, // Use full width so selection/background reach the border-adjacent column
        height: area.height.saturating_sub(1),
    };
    
    //Render header with different background and buttons
    let title_text = format!(" {} ", folder_name.to_uppercase());
    let title_display_width = unicode_width::UnicodeWidthStr::width(title_text.as_str()) as u16;
    //Reserve 1 cell for the right border
        let available = area.width;
    let padding_len = available.saturating_sub(title_display_width);
    
    let header = Line::from(vec![
        Span::styled(
            title_text,
            Style::default()
                .fg(Color::Rgb(187, 187, 187))
                .bg(Color::Rgb(60, 60, 60))
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            " ".repeat(padding_len as usize),
            Style::default().bg(Color::Rgb(60, 60, 60)),
        ),
    ]);
    f.render_widget(Paragraph::new(header), header_area);

    //Cover the column just before the border with header/content background to avoid stray color
    if area.width > 0 {
        let stripe = Rect {
            x: area.x + area.width - 1,
            y: area.y,
            width: 1,
            height: area.height,
        };
        f.render_widget(
            Block::default().style(Style::default().bg(Color::Rgb(60, 60, 60))),
            stripe,
        );
    }
    
    //Draw right border aligned with resize handle (one cell to the right)
    for y in area.y..area.y + area.height {
        let border_cell = Rect {
            x: area.x + area.width,
            y,
            width: 1,
            height: 1,
        };
        f.render_widget(
            Paragraph::new("│").style(Style::default().fg(Color::Rgb(60, 60, 60)).bg(Color::Rgb(24, 24, 24))),
            border_cell,
        );
    }
    
    //Fill background
    let bg = Block::default().style(Style::default().bg(Color::Rgb(24, 24, 24)));
    f.render_widget(bg, content_area);
    
    if state.explorer_entries.is_empty() {
        let empty_msg = Paragraph::new("No files")
            .style(Style::default().fg(Color::DarkGray).bg(Color::Rgb(24, 24, 24)))
            .alignment(Alignment::Center);
        f.render_widget(empty_msg, content_area);
        return;
    }
    
    //Calculate visible range
    let visible_height = content_area.height as usize;
    
    //Adjust scroll to keep selected visible and persist it for input hit-testing
    let scroll = if state.explorer_selected >= state.explorer_scroll + visible_height {
        state.explorer_selected.saturating_sub(visible_height - 1)
    } else if state.explorer_selected < state.explorer_scroll {
        state.explorer_selected
    } else {
        state.explorer_scroll
    };
    state.explorer_scroll = scroll;
    
    //Render each entry
    let mut visual_row = 0;
    for (i, entry) in state.explorer_entries
        .iter()
        .enumerate()
        .skip(scroll)
        .take(visible_height)
    {
        let y = content_area.y + visual_row as u16;
        if y >= content_area.y + content_area.height {
            break;
        }
        
        let indent = "  ".repeat(entry.depth);
        let (icon, icon_color) = if entry.is_dir {
            //Get special folder color from icons module
            let special_icon = icons::get_icon(&entry.name, true);
            let folder_color = special_icon.color;
            
            if entry.expanded {
                ("󰝰", folder_color) //Open folder icon
            } else {
                ("󰉋", folder_color) //Closed folder icon
            }
        } else {
            let file_icon = icons::get_icon(&entry.name, false);
            (file_icon.symbol, file_icon.color)
        };
        
        let display_name = if entry.is_dir {
            format!("{}/", entry.name)
        } else {
            entry.name.clone()
        };
        
        let is_selected = i == state.explorer_selected;
        let bg_color = if is_selected {
            Color::Rgb(62, 68, 81) //VS Code selection blue-ish
        } else {
            Color::Rgb(24, 24, 24)
        };
        
        let text_color = if entry.is_dir {
            Color::Rgb(220, 220, 170) //Folder color
        } else {
            theme.fg
        };
        
        //Build the line
        let line_content = format!("{}{} {}", indent, icon, display_name);
        let padding = content_area.width.saturating_sub(line_content.width() as u16);
        
        let line = Line::from(vec![
            Span::styled(&indent, Style::default().bg(bg_color)),
            Span::styled(format!("{} ", icon), Style::default().fg(icon_color).bg(bg_color)),
            Span::styled(&display_name, Style::default().fg(text_color).bg(bg_color)),
            Span::styled(" ".repeat(padding as usize), Style::default().bg(bg_color)),
        ]);
        
        let line_area = Rect {
            x: content_area.x,
            y,
            width: content_area.width,
            height: 1,
        };
        
        f.render_widget(Paragraph::new(line), line_area);
        visual_row += 1;
        
        //Render inline input if active at this position
        if let EditorMode::InlineInput { ref input, ref cursor_idx, ref input_type, .. } = state.mode {
            if state.inline_input_at_index == Some(i) && visual_row < visible_height {
                let input_y = content_area.y + visual_row as u16;
                if input_y < content_area.y + content_area.height {
                    let input_indent = if entry.is_dir {
                        "  ".repeat(entry.depth + 1)
                    } else {
                        "  ".repeat(entry.depth)
                    };
                    
                    let icon = match input_type {
                        crate::state::InlineInputType::NewFile => "\u{ea7f}",
                        crate::state::InlineInputType::NewFolder => "\u{ea80}",
                    };
                    
                    let line_content = format!("{}{} {}", input_indent, icon, input);
                    let padding = content_area.width.saturating_sub(line_content.width() as u16);
                    
                    let inline_line = Line::from(vec![
                        Span::styled(&input_indent, Style::default().bg(Color::Rgb(40, 40, 40))),
                        Span::styled(format!("{} ", icon), Style::default().fg(Color::Rgb(200, 200, 200)).bg(Color::Rgb(40, 40, 40))),
                        Span::styled(input, Style::default().fg(Color::White).bg(Color::Rgb(40, 40, 40))),
                        Span::styled(" ".repeat(padding as usize), Style::default().bg(Color::Rgb(40, 40, 40))),
                    ]);
                    
                    let input_line_area = Rect {
                        x: content_area.x,
                        y: input_y,
                        width: content_area.width,
                        height: 1,
                    };
                    
                    f.render_widget(Paragraph::new(inline_line), input_line_area);
                    
                    //Render cursor
                    let cursor_x = content_area.x + (input_indent.len() + icon.len() + 1 + *cursor_idx) as u16;
                    f.set_cursor_position((cursor_x, input_y));
                    
                    visual_row += 1;
                }
            }
        }
    }
}

fn render_terminal(f: &mut Frame, state: &mut EditorState, area: Rect) {
    let terminal_bg = Color::Rgb(30, 30, 30);
    let tab_bg = Color::Rgb(45, 45, 45);
    let active_tab_bg = Color::Rgb(30, 30, 30);
    let border_color = Color::Rgb(60, 60, 60);
    
    //Top border
    let border_area = Rect {
        x: area.x,
        y: area.y,
        width: area.width,
        height: 1,
    };
    
    //Tab bar area
    let tab_area = Rect {
        x: area.x,
        y: area.y + 1,
        width: area.width,
        height: 1,
    };
    
    //Content area
    let content_area = Rect {
        x: area.x,
        y: area.y + 2,
        width: area.width,
        height: area.height.saturating_sub(2),
    };
    
    //Render border
    let border_line = "─".repeat(area.width as usize);
    f.render_widget(
        Paragraph::new(border_line).style(Style::default().fg(border_color).bg(terminal_bg)),
        border_area,
    );
    
    //Render tab bar
    let mut tab_spans = Vec::new();
    
    //TERMINAL label
    tab_spans.push(Span::styled(" TERMINAL ", Style::default().fg(Color::Rgb(187, 187, 187)).bg(tab_bg).add_modifier(Modifier::BOLD)));
    tab_spans.push(Span::styled(" ", Style::default().bg(tab_bg)));
    
    //Tabs
    for (i, tab) in state.terminal_tabs.iter().enumerate() {
        let is_active = i == state.terminal_active_tab;
        let bg = if is_active { active_tab_bg } else { tab_bg };
        let fg = if is_active { Color::White } else { Color::Rgb(150, 150, 150) };
        
        tab_spans.push(Span::styled(" ", Style::default().bg(tab_bg)));
        tab_spans.push(Span::styled(
            format!(" {} ", tab.title),
            Style::default().fg(fg).bg(bg),
        ));
        //Close button for each tab (only show if more than one tab)
        if state.terminal_tabs.len() > 1 {
            tab_spans.push(Span::styled(
                " × ",
                Style::default().fg(Color::Rgb(150, 150, 150)).bg(bg),
            ));
        }
    }
    
    //Add new tab button
    tab_spans.push(Span::styled(" ", Style::default().bg(tab_bg)));
    tab_spans.push(Span::styled(
        " + ",
        Style::default().fg(Color::Rgb(150, 150, 150)).bg(tab_bg),
    ));
    
    //Fill rest of tab bar
    let used_width: usize = tab_spans.iter().map(|s| s.content.width()).sum();
    let remaining = area.width.saturating_sub(used_width as u16) as usize;
    tab_spans.push(Span::styled(" ".repeat(remaining), Style::default().bg(tab_bg)));
    
    f.render_widget(Paragraph::new(Line::from(tab_spans)), tab_area);
    
    //Background for content
    f.render_widget(
        Block::default().style(Style::default().bg(terminal_bg)),
        content_area,
    );
    
    if content_area.height < 1 {
        return;
    }

    //Resize PTY and process output into the screen buffer
    state.terminal_resize(content_area.width, content_area.height);
    state.terminal_process_output(content_area.width, content_area.height);

    let tab = match state.terminal_tabs.get(state.terminal_active_tab) {
        Some(t) => t,
        None => return,
    };

    let screen_lines = tab.screen.as_lines();
    let visible = content_area.height as usize;
    let mut output_lines: Vec<Line> = Vec::with_capacity(visible);

    for row in 0..visible.min(screen_lines.len()) {
        let mut spans: Vec<Span> = Vec::new();
        let mut buf = String::new();
        let mut current_style: Option<(Color, Color, bool)> = None;
        for cell in &screen_lines[row] {
            let style_key = (cell.fg, cell.bg, cell.bold);
            if current_style == Some(style_key) {
                buf.push(cell.ch);
            } else {
                if let Some((fg, bg, bold)) = current_style {
                    let mut st = Style::default().fg(fg).bg(bg);
                    if bold { st = st.add_modifier(Modifier::BOLD); }
                    spans.push(Span::styled(buf.clone(), st));
                }
                buf.clear();
                buf.push(cell.ch);
                current_style = Some(style_key);
            }
        }
        if let Some((fg, bg, bold)) = current_style {
            let mut st = Style::default().fg(fg).bg(bg);
            if bold { st = st.add_modifier(Modifier::BOLD); }
            spans.push(Span::styled(buf, st));
        }
        output_lines.push(Line::from(spans));
    }

    let output = Paragraph::new(output_lines)
        .style(Style::default().bg(terminal_bg));
    f.render_widget(output, content_area);

    //Position cursor inside terminal when focused
    if state.terminal_focused {
        let cx = content_area.x + tab.screen.cursor_x.min(content_area.width.saturating_sub(1));
        let cy = content_area.y + tab.screen.cursor_y.min(content_area.height.saturating_sub(1));
        f.set_cursor_position((cx, cy));
    }
}

fn render_context_menu(f: &mut Frame, state: &EditorState, x: u16, y: u16) {
    let items = state.context_menu_items();
    let selected = state.context_menu_selected.unwrap_or(0);
    
    let max_label_width = items.iter().map(|i| i.label.len()).max().unwrap_or(10);
    let menu_width = (max_label_width + 6) as u16; //icon + space + label + padding
    let menu_height = items.len() as u16 + 2; //+2 for borders
    
    //Ensure menu fits on screen
    let area = f.area();
    let menu_x = x.min(area.width.saturating_sub(menu_width));
    let menu_y = y.min(area.height.saturating_sub(menu_height));
    
    let menu_area = Rect {
        x: menu_x,
        y: menu_y,
        width: menu_width,
        height: menu_height,
    };
    
    //Clear and draw border
    f.render_widget(Clear, menu_area);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Rgb(100, 100, 100)))
        .style(Style::default().bg(Color::Rgb(40, 40, 40)));
    f.render_widget(block.clone(), menu_area);
    
    let inner = block.inner(menu_area);
    
    //Render menu items
    for (i, item) in items.iter().enumerate() {
        if i >= inner.height as usize {
            break;
        }
        
        let item_y = inner.y + i as u16;
        let item_area = Rect {
            x: inner.x,
            y: item_y,
            width: inner.width,
            height: 1,
        };
        
        let is_selected = i == selected;
        let bg = if is_selected { Color::Rgb(60, 60, 60) } else { Color::Rgb(40, 40, 40) };
        let fg = if is_selected { Color::White } else { Color::Rgb(200, 200, 200) };
        
        let line = Line::from(vec![
            Span::styled(" ", Style::default().bg(bg)),
            Span::styled(item.icon, Style::default().fg(fg).bg(bg)),
            Span::styled(" ", Style::default().bg(bg)),
            Span::styled(item.label, Style::default().fg(fg).bg(bg)),
            Span::styled(
                " ".repeat(inner.width.saturating_sub((item.icon.len() + item.label.len() + 2) as u16) as usize),
                Style::default().bg(bg)
            ),
        ]);
        
        f.render_widget(Paragraph::new(line), item_area);
    }
}
