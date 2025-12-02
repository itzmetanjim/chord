use chord::state::EditorState;
use chord::actions::{Action, Motion, Direction, TextObject, SelectionScope};
use ropey::Rope;

#[test]
fn test_ctrl_backspace() {
    let mut state = EditorState::new(None).unwrap();
    state.buffer = Rope::from_str("hello world ");
    state.cursors[0].head = 12; // End of string
    
    // Ctrl+Backspace -> Delete Whitespace
    state.handle_action(Action::Delete(Motion::Word, Direction::Backward));
    assert_eq!(state.buffer.to_string(), "hello world");
    
    // Ctrl+Backspace -> Delete Word
    state.handle_action(Action::Delete(Motion::Word, Direction::Backward));
    assert_eq!(state.buffer.to_string(), "hello ");
    
    // Ctrl+Backspace -> Delete Whitespace
    state.handle_action(Action::Delete(Motion::Word, Direction::Backward));
    assert_eq!(state.buffer.to_string(), "hello");
    
    // Ctrl+Backspace -> Delete Word
    state.handle_action(Action::Delete(Motion::Word, Direction::Backward));
    assert_eq!(state.buffer.to_string(), "");
}

#[test]
fn test_undo_bug() {
    let mut state = EditorState::new(None).unwrap();
    state.buffer = Rope::new();
    state.cursors[0].head = 0;
    
    // Type "hello"
    state.handle_action(Action::InsertChar('h'));
    state.handle_action(Action::InsertChar('e'));
    state.handle_action(Action::InsertChar('l'));
    state.handle_action(Action::InsertChar('l'));
    state.handle_action(Action::InsertChar('o'));
    
    assert_eq!(state.buffer.to_string(), "hello");
    
    // Undo
    state.handle_action(Action::Undo);
    
    // Should be empty
    assert_eq!(state.buffer.to_string(), "");
}

#[test]
fn test_alt_backspace_inner() {
    let mut state = EditorState::new(None).unwrap();
    state.buffer = Rope::from_str(" foo ");
    state.cursors[0].head = 1; // 'f'
    
    // Alt+Backspace -> Delete Word Inner
    state.handle_action(Action::DeleteTextObject(TextObject::Word, SelectionScope::Inner));
    
    // Expect "  " (deletes "foo")
    assert_eq!(state.buffer.to_string(), "  ");
}
