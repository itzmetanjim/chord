use ratatui::{
    Frame,
    layout::{Rect, Layout, Constraint, Direction, Alignment},
    style::{Color, Style, Modifier},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, List, ListItem, Clear, ListState},
};
use crate::state::{EditorState, EditorMode, PromptType};
use crate::icons;
use crate::theme::DARK_THEME;
use unicode_width::UnicodeWidthStr;

pub fn draw(f: &mut Frame, state: &mut EditorState) {
    let area = f.area();
    
    // Set background color for the entire editor
    let bg_block = Block::default().style(Style::default().bg(DARK_THEME.bg)); // Dark slight bluey grey
    f.render_widget(bg_block, area);

    // Reserve bottom line for status bar
    let editor_area = Rect {
        x: area.x,
        y: area.y,
        width: area.width,
        height: area.height.saturating_sub(1),
    };
    
    let status_area = Rect {
        x: area.x,
        y: area.y + editor_area.height,
        width: area.width,
        height: 1,
    };
    
    // Render the editor content
    render_editor(f, state, editor_area);
    
    // Render the status line
    render_status_line(f, state, status_area);

    // Render Prompt if active
    if let EditorMode::Prompt { prompt_type, input, cursor_idx, completion_options, selected_option, scroll_offset, .. } = &state.mode {
        render_prompt(f, area, prompt_type, input, *cursor_idx, completion_options, *selected_option, *scroll_offset, state);
    }
}

fn render_prompt(f: &mut Frame, area: Rect, prompt_type: &PromptType, input: &str, cursor_idx: usize, options: &[String], selected_option: usize, scroll_offset: usize, state: &EditorState) {
    let title = match prompt_type {
        PromptType::SaveAs => "Save As",
        PromptType::Open => "Open File",
        PromptType::Find => "Find",
        PromptType::Replace => "Replace",
        PromptType::Command => "Command Palette",
        PromptType::FindForReplace => "Find (Replace)",
    };

    // Compact UI for Find/Replace (Top Right)
    if *prompt_type == PromptType::Find || *prompt_type == PromptType::Replace || *prompt_type == PromptType::FindForReplace {
        let width = 50;
        let height = if *prompt_type == PromptType::Replace || *prompt_type == PromptType::FindForReplace { 9 } else { 7 };
        let x = area.width.saturating_sub(width + 2);
        let y = 1; // Below status bar? No, status bar is bottom. Top right.
        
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
             // Layout:
             // Row 1: Find Input (with toggles)
             // Row 2: Replace Input
             // Row 3: Buttons
             
             let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(1), // Find
                    Constraint::Length(1), // Spacer
                    Constraint::Length(1), // Replace
                    Constraint::Length(1), // Spacer
                    Constraint::Length(1), // Buttons
                    Constraint::Length(1), // Cancel/Exit
                ])
                .split(inner_area);
             
             // Find Input
             let find_text = if *prompt_type == PromptType::FindForReplace { input } else { &state.find_query };
             let find_style = if *prompt_type == PromptType::FindForReplace { Style::default().fg(Color::White) } else { Style::default().fg(Color::Gray) };
             
             // Toggles
             let regex_style = if state.find_regex { Style::default().bg(Color::Blue).fg(Color::White) } else { Style::default().fg(Color::Gray) };
             let case_style = if state.find_case_sensitive { Style::default().bg(Color::Blue).fg(Color::White) } else { Style::default().fg(Color::Gray) };
             
             let find_line = Line::from(vec![
                 Span::styled("Find: ", Style::default().fg(Color::Cyan)),
                 Span::styled(format!("{:width$}", find_text, width=30), find_style),
                 Span::styled(" 󰑑 ", regex_style),
                 Span::styled("  ", case_style),
             ]);
             f.render_widget(Paragraph::new(find_line), chunks[0]);
             
             // Replace Input
             let replace_text = if *prompt_type == PromptType::Replace { input } else { &state.replace_query };
             let replace_style = if *prompt_type == PromptType::Replace { Style::default().fg(Color::White) } else { Style::default().fg(Color::Gray) };
             
             let replace_line = Line::from(vec![
                 Span::styled("Repl: ", Style::default().fg(Color::Cyan)),
                 Span::styled(replace_text, replace_style),
             ]);
             f.render_widget(Paragraph::new(replace_line), chunks[2]);
             
             // Buttons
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
             
             // Cursor
             if *prompt_type == PromptType::FindForReplace {
                 f.set_cursor_position((inner_area.x + 6 + cursor_idx as u16, inner_area.y));
             } else {
                 f.set_cursor_position((inner_area.x + 6 + cursor_idx as u16, inner_area.y + 2));
             }
             
        } else if *prompt_type == PromptType::Find {
             // Find UI with toggles
             let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(1), // Find
                    Constraint::Length(1), // Spacer
                    Constraint::Length(1), // Prev/Next
                    Constraint::Length(1), // Spacer
                    Constraint::Length(1), // Cancel/Exit
                ])
                .split(inner_area);
             
             // Find Input
             let find_text = input;
             let find_style = Style::default().fg(Color::White);
             
             // Toggles
             let regex_style = if state.find_regex { Style::default().bg(Color::Blue).fg(Color::White) } else { Style::default().fg(Color::Gray) };
             let case_style = if state.find_case_sensitive { Style::default().bg(Color::Blue).fg(Color::White) } else { Style::default().fg(Color::Gray) };
             
             let find_line = Line::from(vec![
                 Span::styled("Find: ", Style::default().fg(Color::Cyan)),
                 Span::styled(format!("{:width$}", find_text, width=30), find_style),
                 Span::styled(" 󰑑 ", regex_style),
                 Span::styled("  ", case_style),
                 Span::styled("  ", Style::default().fg(Color::Gray)), // Toggle Replace (Expand)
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

    // Center the dialog for others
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

    // Clear background
    f.render_widget(Clear, popup_area);

    let block = Block::default()
        .title(title)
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
        .border_style(Style::default().fg(Color::Blue)) // Blue border
        .style(Style::default().bg(Color::Rgb(30, 30, 30))); // Dark background
    
    f.render_widget(block.clone(), popup_area);


    // Inner layout for Input and List
    let inner_area = block.inner(popup_area);
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Input box
            Constraint::Min(1),    // List
        ])
        .split(inner_area);

    // Input Box
    let input_title = match prompt_type {
        PromptType::Command => "Filter Commands",
        PromptType::Find => "Find",
        PromptType::Replace => "Replace",
        _ => "Search / Path",
    };
    let input_widget = Paragraph::new(input)
        .style(Style::default().fg(Color::White).bg(Color::Rgb(30, 30, 30))) // #1e1e1e like
        .block(Block::default().borders(Borders::ALL).title(input_title).style(Style::default().bg(Color::Rgb(30, 30, 30))));
    f.render_widget(input_widget, chunks[0]);

    // Cursor in input box
    f.set_cursor_position((chunks[0].x + 1 + cursor_idx as u16, chunks[0].y + 1));

    // File List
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

    let list_title = if *prompt_type == PromptType::Command { "Actions" } else { "Files" };
    let list = List::new(items)
        .block(Block::default().borders(Borders::ALL).title(list_title).style(Style::default().bg(Color::Rgb(30, 30, 30))))
        .highlight_style(Style::default().add_modifier(Modifier::BOLD));
    
    let mut list_state = ListState::default();
    list_state.select(Some(selected_option));
    *list_state.offset_mut() = scroll_offset;

    f.render_stateful_widget(list, chunks[1], &mut list_state);
}


fn render_editor(f: &mut Frame, state: &mut EditorState, area: Rect) {
    let theme = &DARK_THEME;
    let show_cursor = matches!(state.mode, EditorMode::Normal);

    let visible_lines = area.height as usize;
    let highlight_matches = state.should_highlight_matches();
    let mut match_ranges = Vec::new();
    let main_cursor_idx = state.main_cursor_idx;
    let main_cursor_head = state.cursors[main_cursor_idx].head;
    let (_, cursor_line) = state.byte_to_coord(main_cursor_head);
    
    // Adjust scroll to keep cursor in view
    if cursor_line < state.scroll_line {
        state.scroll_line = cursor_line;
    }
    if cursor_line >= state.scroll_line + visible_lines {
        state.scroll_line = cursor_line.saturating_sub(visible_lines - 1);
    }
    
    // Render visible lines
    let total_lines = state.buffer.len_lines();
    let start_line = state.scroll_line;
    let end_line = (start_line + visible_lines).min(total_lines);
    
    let line_num_width = total_lines.to_string().len() + 1;
    
    for (screen_row, line_idx) in (start_line..end_line).enumerate() {
        let line_start_byte = state.buffer.line_to_byte(line_idx);
        let line_end_byte = if line_idx + 1 < total_lines {
            state.buffer.line_to_byte(line_idx + 1)
        } else {
            state.buffer.len_bytes()
        };
        if highlight_matches {
            state.fill_line_match_ranges(line_start_byte, line_end_byte, &mut match_ranges);
        } else {
            match_ranges.clear();
        }
        let line = state.buffer.line(line_idx);
        
        // Calculate selection ranges for this line
        let mut selected_ranges = Vec::new();
        for cursor in &state.cursors {
            if let Some(anchor) = cursor.anchor {
                let start = anchor.min(cursor.head);
                let end = anchor.max(cursor.head);
                
                // Intersect with line
                let sel_start = start.max(line_start_byte);
                let sel_end = end.min(line_end_byte);
                
                if sel_start < sel_end {
                    selected_ranges.push((sel_start, sel_end));
                }
            }
        }
        
        let mut spans = Vec::new();
        
        // Line Number
        let line_num_style = if line_idx == cursor_line {
            Style::default().fg(theme.line_number_active_fg)
        } else {
            Style::default().fg(theme.line_number_fg)
        };
        spans.push(Span::styled(format!("{:>width$} ", line_idx + 1, width = line_num_width), line_num_style));
        
        let mut current_byte_idx = line_start_byte;
        let mut current_span_text = String::new();
        let mut current_style = Style::default().fg(theme.fg);
        
        for c in line.chars() {
            let char_len = c.len_utf8();
            let char_end = current_byte_idx + char_len;
            
            // Check selection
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
            
            // Check cursor (secondary)
            let mut is_secondary_cursor = false;
            if show_cursor {
                for (i, cursor) in state.cursors.iter().enumerate() {
                    if i != state.main_cursor_idx && cursor.head == current_byte_idx {
                        is_secondary_cursor = true;
                        break;
                    }
                }
            }
            
            let mut style = if is_selected {
                Style::default().bg(theme.selection_bg).fg(theme.selection_fg)
            } else {
                Style::default().fg(theme.fg)
            };
            
            if is_secondary_cursor {
                // Block cursor style for secondary cursors
                style = Style::default().bg(theme.cursor_fg).fg(theme.bg); 
            } else if is_match {
                style = Style::default().bg(theme.find_highlight_bg).fg(theme.find_highlight_fg);
            }
            
            // Handle Tab
            if c == '\t' {
                if !current_span_text.is_empty() {
                    spans.push(Span::styled(current_span_text.clone(), current_style));
                    current_span_text.clear();
                }
                let tab_text = ">   ";
                let tab_style = if is_selected { style } else { Style::default().fg(Color::DarkGray) };
                spans.push(Span::styled(tab_text, tab_style));
                current_style = style;
            } else if c == '\n' {
                // Handle newline (cursor might be here)
                if is_secondary_cursor {
                     if !current_span_text.is_empty() {
                        spans.push(Span::styled(current_span_text.clone(), current_style));
                        current_span_text.clear();
                    }
                    spans.push(Span::styled(" ", style)); // Render cursor block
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
        
        // Handle cursor at end of line
        if show_cursor {
             for (i, cursor) in state.cursors.iter().enumerate() {
                if i != state.main_cursor_idx && cursor.head == current_byte_idx {
                    spans.push(Span::styled(" ", Style::default().bg(theme.cursor_fg).fg(theme.bg)));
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
    
    // Set main cursor
    if show_cursor {
        let c_line = cursor_line;
        if c_line >= start_line && c_line < end_line {
            let screen_y = (c_line - start_line) as u16;
            
            // Calculate visual column accounting for tabs
            let line = state.buffer.line(c_line);
            let line_start = state.buffer.line_to_byte(c_line);
            let col_byte_offset = main_cursor_head - line_start;
            let line_slice = line.byte_slice(0..col_byte_offset);
            
            let mut visual_col = 0;
            for c in line_slice.chars() {
                if c == '\t' {
                    visual_col += 4;
                } else {
                    visual_col += 1; // Assuming 1 width for others (simplified)
                }
            }
            
            let screen_x = (line_num_width + 1 + visual_col).min(area.width.saturating_sub(1) as usize) as u16;
            f.set_cursor_position((area.x + screen_x, area.y + screen_y));
            
            // Make cursor underline in WaitingForInput mode?
            // User said "cursor still is not underline when its accepting input"
            // This usually refers to the terminal cursor shape.
            // We can't easily change terminal cursor shape via ratatui Frame.
            // We need to print escape codes to stdout.
            // But we are in raw mode.
            // Crossterm has SetCursorStyle.
            // We should do this in main loop or draw function but we need access to stdout/backend.
            // Ratatui doesn't expose this directly in draw.
            // We can do it in main.rs based on state.mode.
        }
    }
}

fn render_status_line(f: &mut Frame, state: &EditorState, area: Rect) {
    let main_cursor = &state.cursors[state.main_cursor_idx];
    let (col, line) = state.byte_to_coord(main_cursor.head);
    
    // Get file name or "[No Name]"
    let file_name = state.file_path
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("[No Name]");
    
    let icon = icons::get_icon(file_name, false);

    // old Format: "filename | Ln X, Col Y | Status Message"
    /*
    let status_text = if !state.input_status_message.is_empty() {
        format!("{} {} | Ln {}, Col {} | {}", icon.symbol, file_name, line + 1, col + 1, state.input_status_message)
    } else if state.status_message.is_empty() {
        format!("{} {} | Ln {}, Col {} | C-q quit, C-s save, C-o open", icon.symbol, file_name, line + 1, col + 1)
    } else {
        format!("{} {} | Ln {}, Col {} | {}", icon.symbol, file_name, line + 1, col + 1, state.status_message)
    };*/
    let rounded = "";
    let pointed = "";
    let pointedl = "";
    // form:
    // span1: icon + filename [fore white back HBG]
    // span2: pointed [fore HBG back SHBG]
    // span3: Ln X, Col Y [fore white back HBG]
    // span4: pointed [fore HBG back BG]
    // span5: status message [fore white back BG]
    // span6: enough spaces [fore  back BG]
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
