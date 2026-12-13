//! Caret editing for single-line prompts. Indexes are Unicode scalars.
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

/// One reversed cell at `caret`. A caret at the end is a blank cell.
pub(in crate::tui) fn caret_line(text: &str, caret: usize, style: Style) -> Line<'static> {
    let chars: Vec<char> = text.chars().collect();
    let at = caret.min(chars.len());
    let before: String = chars[..at].iter().collect();
    let (cell, after): (String, String) = if at < chars.len() {
        (chars[at].to_string(), chars[at + 1..].iter().collect())
    } else {
        (" ".to_string(), String::new())
    };
    Line::from(vec![
        Span::styled(before, style),
        Span::styled(cell, style.add_modifier(Modifier::REVERSED)),
        Span::styled(after, style),
    ])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::tui) enum LineKey {
    Edited,
    Ignored,
}

pub(in crate::tui) fn apply_line_key(
    text: &mut String,
    caret: &mut usize,
    key: &KeyEvent,
) -> LineKey {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let len = text.chars().count();
    let at = (*caret).min(len);
    if is_kill_to_start(key) {
        *text = text.chars().skip(at).collect();
        *caret = 0;
        return LineKey::Edited;
    }
    match key.code {
        KeyCode::Left => {
            *caret = at.saturating_sub(1);
            LineKey::Edited
        }
        KeyCode::Right => {
            *caret = (at + 1).min(len);
            LineKey::Edited
        }
        KeyCode::Home => {
            *caret = 0;
            LineKey::Edited
        }
        KeyCode::End => {
            *caret = len;
            LineKey::Edited
        }
        KeyCode::Backspace => {
            if at == 0 {
                return LineKey::Edited;
            }
            let mut chars: Vec<char> = text.chars().collect();
            chars.remove(at - 1);
            *text = chars.into_iter().collect();
            *caret = at - 1;
            LineKey::Edited
        }
        KeyCode::Char(ch) if !ctrl => {
            let mut chars: Vec<char> = text.chars().collect();
            chars.insert(at, ch);
            *text = chars.into_iter().collect();
            *caret = at + 1;
            LineKey::Edited
        }
        _ => LineKey::Ignored,
    }
}

pub(in crate::tui) fn insert_at_caret(text: &mut String, caret: &mut usize, extra: &str) {
    let len = text.chars().count();
    let at = (*caret).min(len);
    let mut chars: Vec<char> = text.chars().collect();
    let extra: Vec<char> = extra.chars().collect();
    let added = extra.len();
    chars.splice(at..at, extra);
    *text = chars.into_iter().collect();
    *caret = at + added;
}

fn is_kill_to_start(key: &KeyEvent) -> bool {
    match key.code {
        KeyCode::Char('u' | 'U') if key.modifiers.contains(KeyModifiers::CONTROL) => true,
        KeyCode::Char('\u{15}') => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyModifiers;

    fn key(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, modifiers)
    }

    #[test]
    fn caret_inserts_and_ctrl_u_keeps_the_tail() {
        let mut text = "site.json".to_string();
        let mut caret = text.chars().count();
        assert_eq!(
            apply_line_key(
                &mut text,
                &mut caret,
                &key(KeyCode::Left, KeyModifiers::NONE)
            ),
            LineKey::Edited
        );
        assert_eq!(caret, "site.jso".chars().count());
        apply_line_key(
            &mut text,
            &mut caret,
            &key(KeyCode::Char('X'), KeyModifiers::NONE),
        );
        assert_eq!(text, "site.jsoXn");
        apply_line_key(
            &mut text,
            &mut caret,
            &key(KeyCode::Char('u'), KeyModifiers::CONTROL),
        );
        assert_eq!(text, "n");
        assert_eq!(caret, 0);
        apply_line_key(
            &mut text,
            &mut caret,
            &key(KeyCode::Home, KeyModifiers::NONE),
        );
        apply_line_key(
            &mut text,
            &mut caret,
            &key(KeyCode::End, KeyModifiers::NONE),
        );
        assert_eq!(caret, 1);
    }
}
