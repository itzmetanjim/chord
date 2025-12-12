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
    ForceQuit,
    Save,
    SaveAs,
    Open,
    OpenNative,
    Help,
    Undo,
    Redo,
    

    Copy,
    Cut,
    Paste,
    

    Move(Motion, Direction),
    

    Select(Motion, Direction),
    SelectTextObject(TextObject, SelectionScope),
    SelectAll,
    ClearSelection,
    

    InsertChar(char),
    InsertNewline,
    Delete(Motion, Direction),
    DeleteTextObject(TextObject, SelectionScope),
    

    BlockSelect(Motion, Direction),
    

    AddCursor(Motion, Direction),
    SelectNextOccurrence,
    UndoLastCursor,
    

    FindChar(Direction),
    SelectToChar(Direction),
    Leap,
    LeapSelect, //M-S-j
    
    //Transformations
    Surround, //M-s
    SurroundSelectOuter, //M-S-s select surrounding incl delimiters
    ForceIndent, //M-o
    ForceDedent, //M-S-o
    InsertTab, //Tab
    Dedent, //S-Tab
    Repeat, //M-.
    
    //UI
    EnterCountMode,
    CommandPalette,
    Redraw, //C-l
    PromptCancel,
    PromptExit,
    

    Debug(String),
    

    OpenFind,
    OpenReplace,
    RepeatFind,
    RepeatFindReverse,
    SkipNextOccurrence,
    ExpandSelection,
    ShrinkSelection,
    MoveLineUp,
    MoveLineDown,
    

    ToggleFileExplorer,
    ToggleTerminal,
    OpenProblems,
    ScrollUp,
    ScrollDown,

    NextTab,
    PrevTab,
    CloseTab,
    ConfirmSave,
    ConfirmDontSave,
    ConfirmCancel,


    NewFile,
    NewFolder,
    DeleteSelection,
    CopyPath,
    CopySelection,
    CutSelection,
    PasteSelection,
    OpenInExternal,
    ExplorerReload,
    ExplorerCollapse,
}
