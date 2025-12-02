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

#[allow(clippy::too_many_arguments)]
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
        PromptType::Command => "Command Palette",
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

    let list_title = if *prompt_type == PromptType::Command { "Commands" } else { "Files" };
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

    if cursor_line < state.scroll_line
        || (cursor_line == state.scroll_line && cursor_wrap < state.scroll_wrap)
    {
        state.scroll_line = cursor_line;
        state.scroll_wrap = cursor_wrap;
    } else {
        let (bottom_line, bottom_wrap) = state.advance_visual_position(
            state.scroll_line,
            state.scroll_wrap,
            visible_rows.saturating_sub(1),
            content_width,
        );
        if cursor_line > bottom_line
            || (cursor_line == bottom_line && cursor_wrap > bottom_wrap)
        {
            let (new_line, new_wrap) = state.retreat_visual_position(
                cursor_line,
                cursor_wrap,
                visible_rows.saturating_sub(1),
                content_width,
            );
            state.scroll_line = new_line;
            state.scroll_wrap = new_wrap;
        }
    }

    let segments = collect_visible_segments(state, content_width, visible_rows, total_lines);
    let visible_ranges: Vec<_> = segments
        .iter()
        .filter(|seg| seg.start_byte < seg.end_byte)
        .map(|seg| seg.start_byte..seg.end_byte)
        .collect();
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
    let _rounded = "";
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
