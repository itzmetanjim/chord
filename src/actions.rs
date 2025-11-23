#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
    Forward,
    Backward,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Char,
    Word,
    Paragraph,
    Line,
    File,
    Page,
    // For text objects
    TextObject(TextObject),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextObject {
    Word,
    Tag,
    IndentBlock,
    Line,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionScope {
    Inner,
    Around,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Quit,
    ForceQuit, // Quit without saving
    Save,
    SaveAs,
    Open,
    Help,
    Undo,
    Redo,
    
    // Clipboard
    Copy,
    Cut,
    Paste,
    
    // Navigation
    Move(Motion, Direction),
    
    // Selection
    Select(Motion, Direction),
    SelectTextObject(TextObject, SelectionScope),
    SelectAll,
    ClearSelection,
    
    // Editing
    InsertChar(char),
    InsertNewline,
    Delete(Motion, Direction), // e.g. Delete Char Backward (Backspace)
    DeleteTextObject(TextObject), // M-Backspace
    
    // Block Selection
    BlockSelect(Motion, Direction),
    
    // Multi-Cursor
    AddCursor(Motion, Direction), // M-S-Up/Down
    SelectNextOccurrence, // C-d
    UndoLastCursor, // C-u
    
    // Advanced Motions
    FindChar(Direction), // M-f, M-C-f
    SelectToChar(Direction), // M-S-f, M-S-C-f
    Leap, // M-j
    LeapSelect, // M-S-j
    
    // Transformations
    Surround, // M-s
    ForceIndent, // M-o
    ForceDedent, // M-S-o
    InsertTab, // Tab
    Dedent, // S-Tab
    Repeat, // M-.
    
    // UI
    EnterCountMode,
    CommandPalette,
    Redraw, // C-l
    PromptCancel,
    PromptExit,
    
    // Debug
    Debug(String),
    
    // Search
    OpenFind,
    OpenReplace,
    RepeatFind,
    RepeatFindReverse,
    
    // Toggles
    ToggleFileExplorer,
    ToggleTerminal,
}
