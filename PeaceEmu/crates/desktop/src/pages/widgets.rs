//! Composants d'affichage partagés par toutes les pages.

#![allow(unused_imports)]

use super::*;

/// Bouton centré ; sans action, il est affiché grisé.
pub fn button(
    c: &mut Canvas,
    t: Theme,
    (x, y, w): (i32, i32, u32),
    label: &str,
    primary: bool,
    action: Option<Action>,
) {
    let (bg, mut fg) = if primary {
        (t.acc, t.onacc)
    } else {
        (t.inner, t.fg)
    };
    if action.is_none() {
        fg = t.dim;
    }
    c.bx(x, y, w, 42, 12, bg);
    let tw = c
        .width(crate::i18n::translate(c.english, label), 15.0, Medium)
        .min(w as f32 - 12.0);
    c.text(
        x + ((w as f32 - tw) / 2.0) as i32,
        y + 27,
        label,
        15.0,
        Medium,
        fg,
        w - 10,
    );
    if let Some(action) = action {
        c.hit(x, y, w, 42, action);
    }
}

pub fn header(c: &mut Canvas, t: Theme, title: &str, subtitle: &str) {
    c.text(t.x, t.y + 38, title, 34.0, Bold, t.fg, t.w);
    c.text(t.x, t.y + 68, subtitle, 15.0, Regular, t.dim, t.w);
}

pub fn rows(
    c: &mut Canvas,
    t: Theme,
    x: i32,
    y: i32,
    label_width: u32,
    value_width: u32,
    items: &[(&str, String)],
) {
    for (i, (label, value)) in items.iter().enumerate() {
        let yy = y + i as i32 * 34;
        c.text(x, yy, label, 15.0, Regular, t.dim, label_width);
        c.text(
            x + label_width as i32 + 16,
            yy,
            value,
            15.0,
            Medium,
            t.fg,
            value_width,
        );
    }
}

pub fn size_label(bytes: u64, english: bool) -> String {
    let (kib, mib) = if english {
        ("KiB", "MiB")
    } else {
        ("Kio", "Mio")
    };
    if bytes >= 1024 * 1024 {
        format!("{:.2} {mib}", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.1} {kib}", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} {}", if english { "B" } else { "o" })
    }
}

/// Texte réparti sur plusieurs lignes ; renvoie le nombre de lignes.
#[allow(clippy::too_many_arguments)]
pub(crate) fn wrapped(
    c: &mut Canvas,
    x: i32,
    y: i32,
    text: &str,
    size: f32,
    color: Color,
    width: u32,
    max_lines: usize,
) -> i32 {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if !line.is_empty() && c.width(&candidate, size, Regular) > width as f32 {
                lines.push(std::mem::replace(&mut line, word.to_owned()));
            } else {
                line = candidate;
            }
        }
        lines.push(line);
    }
    for (i, line) in lines.iter().take(max_lines).enumerate() {
        c.text(
            x,
            y + i as i32 * (size as i32 + 7),
            line,
            size,
            Regular,
            color,
            width,
        );
    }
    lines.len().min(max_lines) as i32
}

#[allow(clippy::too_many_arguments)]
pub fn card_game(
    c: &mut Canvas,
    app: &Backend,
    t: Theme,
    index: usize,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
) {
    let game = &app.games[index];
    if Some(&game.path) == app.selected.as_ref() {
        c.bx(x - 4, y - 4, w + 8, h + 8, 15, t.acc);
    }
    c.cover(
        (x, y, w, h),
        app.covers.get(&game.path).map(|p| p.as_path()),
        &game.title,
    );
    c.text(x, y + h as i32 + 26, &game.title, 16.0, Bold, t.fg, w);
    let note = if game.available {
        game.console.clone()
    } else {
        format!(
            "{} · {}",
            game.console,
            l(app, "fichier introuvable", "file missing")
        )
    };
    c.text(x, y + h as i32 + 46, &note, 13.0, Regular, t.dim, w);
    c.hit(x, y, w, h + 50, Action::Select(index));
}
