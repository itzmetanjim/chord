use ratatui::style::Color;

pub struct Theme {
    pub bg: Color,
    pub fg: Color,
    pub selection_bg: Color,
    pub selection_fg: Color,
    pub status_bar_bg: Color,
    pub status_bar_fg: Color,
    pub line_number_fg: Color,
    pub line_number_active_fg: Color,
    pub cursor_fg: Color,
    pub find_highlight_bg: Color,
    pub find_highlight_fg: Color,
    pub status_bar_hbg: Color,
    pub status_bar_shbg: Color,
}

pub const DARK_THEME: Theme = Theme {
    bg: Color::Rgb(46, 52, 64), //Dark slight bluey grey rgba(46, 52, 64,1)
    fg: Color::White,
    selection_bg: Color::Blue,
    selection_fg: Color::White,
 //status_bar_hbg: Color::Rgb(213, 110, 8), //highlight, rgba(129, 161, 193,1)
    status_bar_hbg: Color::Rgb(129, 161, 193), //highlight, rgba(129, 161, 193,1)
    status_bar_shbg: Color::Rgb(67, 76, 94), //sub highligh, rgba(67, 76, 94,1)
    status_bar_bg: Color::Rgb(59,66,82), //
    status_bar_fg: Color::White,
    line_number_fg: Color::DarkGray,
    line_number_active_fg: Color::White,
    cursor_fg: Color::White,
    find_highlight_bg: Color::Yellow,
    find_highlight_fg: Color::Black,
};
