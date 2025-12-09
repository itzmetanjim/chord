use std::io::stdout;
use crossterm::{
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, PushKeyboardEnhancementFlags, KeyboardEnhancementFlags},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};
use anyhow::Result;

use shelledit::input;
use shelledit::state;
use shelledit::ui;
use shelledit::state::EditorState;

fn main() -> Result<()> {
    //Parse CLI args
    let args: Vec<String> = std::env::args().collect();
    let file_path = if args.len() > 1 {
        Some(std::path::PathBuf::from(&args[1]))
    } else {
        None
    };

    //1. SETUP TERMINAL
    enable_raw_mode()?;
    let mut stdout = stdout();
    execute!(
        stdout, 
        EnterAlternateScreen, 
        EnableMouseCapture,
        crossterm::cursor::SetCursorStyle::SteadyBar, //Line cursor
        //THIS IS CRITICAL FOR YOUR SHORTCUTS (C-i vs Tab, Shift+Arrows)
        PushKeyboardEnhancementFlags(
            KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES |
            KeyboardEnhancementFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES
        )
    )?;

    //Panic Hook to restore terminal
    let default_panic = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(std::io::stdout(), LeaveAlternateScreen, DisableMouseCapture);
        let _ = execute!(std::io::stdout(), crossterm::event::PopKeyboardEnhancementFlags);
        default_panic(info);
    }));

    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    //Initialize State
    let mut state = EditorState::new(file_path)?;

    //2. RUN APP LOOP
    let res = run_app(&mut terminal, &mut state);

    //3. CLEANUP (Must run or terminal breaks)
    disable_raw_mode()?;
    execute!(std::io::stdout(), LeaveAlternateScreen, DisableMouseCapture)?;
    //Note: You usually need to PopKeyboardEnhancementFlags here too, but exiting cleans up mostly.
    //Ideally we should pop them.
    execute!(std::io::stdout(), crossterm::event::PopKeyboardEnhancementFlags)?;
    
    if let Err(err) = res {
        println!("{:?}", err);
    }
    Ok(())
}

fn run_app(terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>, state: &mut EditorState) -> Result<()> {
    loop {
        //Update cursor style based on mode
        match state.mode {
            state::EditorMode::Normal => {
                execute!(std::io::stdout(), crossterm::cursor::SetCursorStyle::SteadyBar)?;
            }
            state::EditorMode::Prompt { .. }
            | state::EditorMode::WaitingForInput { .. }
            | state::EditorMode::InlineInput { .. }
            | state::EditorMode::ConfirmUnsaved { .. } => {
                execute!(std::io::stdout(), crossterm::cursor::SetCursorStyle::SteadyUnderScore)?;
            }
        }

        terminal.draw(|f| {
            ui::draw(f, state);
        })?;
        
        state.tick();

        if event::poll(std::time::Duration::from_millis(16))? {
            match event::read()? {
                Event::Key(key) => {
                    let Some(key) = state.apply_modifier_latch(key) else { continue; };
                    //Handle terminal input when focused
                    if state.terminal_focused && state.show_terminal {
                        use crossterm::event::{KeyCode, KeyModifiers};
                        match key.code {
                            KeyCode::Esc => {
                                state.unfocus_terminal();
                            }
                            KeyCode::Char('`') if key.modifiers == KeyModifiers::CONTROL => {
                                state.toggle_terminal();
                            }
                            KeyCode::Char('2') if key.modifiers == (KeyModifiers::CONTROL | KeyModifiers::SHIFT) => {
                                state.toggle_terminal();
                            }
                            KeyCode::F(3) => {
                                state.toggle_terminal();
                            }
                            _ => {
                                //Send all other keys to the PTY
                                state.terminal_send_key(key);
                            }
                        }
                    } else if let Some(action) = input::get_action(key) {
                        //Reset status timer on action if it sets a message
                        //But handle_action sets message.
                        //We need to know if message changed.
                        //Let's just update status_time in handle_action whenever we set status_message.
                        //But handle_action is in state.rs.
                        //We can't easily hook it here.
                        //But we added status_time to state.
                        //So we need to update status_time when setting status_message in state.rs.
                        state.handle_action(action);
                        if state.should_quit {
                            break;
                        }
                    }
                }
                Event::Mouse(mouse) => {
                    let size = terminal.size()?;
                    let area = ratatui::layout::Rect::new(0, 0, size.width, size.height);
                    input::handle_mouse(mouse, state, area);
                }
                _ => {}
            }
        }
    }
    Ok(())
}
