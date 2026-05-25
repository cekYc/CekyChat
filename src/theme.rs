use iced::theme::Palette;
use iced::Theme;
use iced::color;

pub fn get_custom_theme(is_dark: bool) -> Theme {
    if is_dark {
        // Dark theme with purple accents
        Theme::custom(
            "DomainExpansionDark".to_string(),
            Palette {
                background: color!(0x0F0F1A), // Deep dark purplish black
                text: color!(0xE0E0E0),
                primary: color!(0x9D4EDD),   // Vibrant Purple
                success: color!(0x00F5D4),   // Neon cyan/green for successful connections
                danger: color!(0xFF0054),
            }
        )
    } else {
        // Light theme with purple accents
        Theme::custom(
            "DomainExpansionLight".to_string(),
            Palette {
                background: color!(0xF8F9FA), // Very light gray/white
                text: color!(0x212529),
                primary: color!(0x7B2CBF),   // Darker vibrant purple
                success: color!(0x02C39A),   // Teal for successful connections
                danger: color!(0xD90429),
            }
        )
    }
}
