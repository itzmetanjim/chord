use ratatui::style::Color;

pub struct Icon {
    pub symbol: &'static str,
    pub color: Color,
}

pub fn get_icon(name: &str, is_dir: bool) -> Icon {
    if is_dir {
        return match name {
            ".git" => Icon { symbol: "\u{e5fb}", color: Color::Black },
            "node_modules" => Icon { symbol: "\u{e5fa}", color: Color::Green },
            s if s.starts_with('.') => Icon { symbol: "\u{f0256}", color: Color::Gray },
            _ => Icon { symbol: "\u{f024b}", color: Color::Yellow },
        };
    }

    let lower_name = name.to_lowercase();
    
    // Exact filename matches
    match lower_name.as_str() {
        ".gitignore" => return Icon { symbol: "\u{e65d}", color: Color::DarkGray },
        "cargo.toml" => return Icon { symbol: "\u{e60b}", color: Color::Red }, // Rust crate
        "makefile" => return Icon { symbol: "\u{f15b}", color: Color::DarkGray },
        _ => {}
    }

    // Extension matches
    if let Some(idx) = lower_name.rfind('.') {
        let ext = &lower_name[idx+1..];
        match ext {
            "rs" => Icon { symbol: "\u{f1617}", color: Color::Rgb(255, 165, 0) }, // Orange
            "py" => Icon { symbol: "\u{f0320}", color: Color::Blue },
            "js" => Icon { symbol: "\u{f031e}", color: Color::Yellow },
            "ts" => Icon { symbol: "\u{f06e6}", color: Color::LightBlue },
            "html" => Icon { symbol: "\u{f031d}", color: Color::Rgb(255, 69, 0) }, // Orange-Red
            "css" => Icon { symbol: "\u{e74a}", color: Color::Cyan },
            "json" => Icon { symbol: "\u{e60b}", color: Color::Yellow },
            "md" => Icon { symbol: "\u{f0354}", color: Color::Gray },
            "c" => Icon { symbol: "\u{f0671}", color: Color::Blue },
            "cpp" | "cc" | "cxx" => Icon { symbol: "\u{f0672}", color: Color::Blue },
            "h" | "hpp" => Icon { symbol: "\u{f0671}", color: Color::Magenta }, // Purple for headers
            "java" => Icon { symbol: "\u{f0b37}", color: Color::Rgb(255, 165, 0) },
            "go" => Icon { symbol: "\u{f07d3}", color: Color::LightBlue },
            "rb" => Icon { symbol: "\u{f0d2d}", color: Color::Red },
            "php" => Icon { symbol: "\u{f031f}", color: Color::Magenta }, // Violet
            "sh" | "bash" | "zsh" => Icon { symbol: "\u{f15c}", color: Color::Green }, // Script
            "txt" => Icon { symbol: "\u{f15c}", color: Color::Gray },
            "pdf" => Icon { symbol: "\u{eaeb}", color: Color::Red },
            "zip" | "tar" | "gz" | "7z" | "rar" => Icon { symbol: "\u{eaef}", color: Color::Rgb(165, 42, 42) }, // Brown
            "png" | "jpg" | "jpeg" | "gif" | "svg" => Icon { symbol: "\u{f1c5}", color: Color::Magenta },
            "mp3" | "wav" | "ogg" => Icon { symbol: "\u{f1c7}", color: Color::Magenta }, // Violet
            "mp4" | "mkv" | "avi" => Icon { symbol: "\u{f1c8}", color: Color::Magenta }, // Purple
            "csv" => Icon { symbol: "\u{eefc}", color: Color::Green },
            "toml" | "yaml" | "yml" | "ini" | "conf" => Icon { symbol: "\u{e60b}", color: Color::Yellow }, // Config
            _ => Icon { symbol: "\u{f15b}", color: Color::Blue }, // Default file
        }
    } else {
        // No extension
        if lower_name.starts_with('.') {
             Icon { symbol: "\u{ea7b}", color: Color::Blue } // Dotfile
        } else {
             Icon { symbol: "\u{f15b}", color: Color::Blue } // Default file
        }
    }
}
