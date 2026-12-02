//! Onglet Apparence.

#![allow(unused_imports)]

use super::super::*;

pub fn appearance_tab(c: &mut Canvas, app: &Backend, t: Theme, x: i32, top: i32) {
    let (hue, saturation, brightness) = rgb_to_hsv(app.accent);
    let px = x + 28;
    let py = top + 62;
    let plane_w = 300_u32;
    let plane_h = 128_u32;
    let hue_color = hsv_to_rgb(hue, 1.0, 1.0);
    c.text(
        x + 28,
        top + 38,
        "Couleur d'accentuation",
        17.0,
        Medium,
        t.fg,
        320,
    );

    // Surface HSV : la couleur de base forme un cadre arrondi visible,
    // tandis que les deux dégradés restent légèrement à l'intérieur du cadre.
    // Cela évite que le remplissage rectangulaire des dégradés déborde sur
    // les quatre coins arrondis du sélecteur.
    c.bx(px - 1, py - 1, plane_w + 2, plane_h + 2, 9, t.inner);
    c.bx(
        px,
        py,
        plane_w,
        plane_h,
        8,
        Color::rgb(hue_color[0], hue_color[1], hue_color[2]),
    );
    const GRADIENT_INSET: i32 = 3;
    let gradient_area = (
        px + GRADIENT_INSET,
        py + GRADIENT_INSET,
        plane_w - (GRADIENT_INSET as u32 * 2),
        plane_h - (GRADIENT_INSET as u32 * 2),
    );
    c.gradient_stops(
        gradient_area,
        &[(0.0, Color::WHITE), (1.0, Color::rgba(255, 255, 255, 0))],
        true,
    );
    c.gradient_stops(
        gradient_area,
        &[(0.0, Color::rgba(0, 0, 0, 0)), (1.0, Color::BLACK)],
        false,
    );
    let mx = px + (saturation * (plane_w - 1) as f32).round() as i32;
    let my = py + ((1.0 - brightness) * (plane_h - 1) as f32).round() as i32;
    // Curseur contrasté pour rester visible sur toutes les teintes.
    c.bx(mx - 8, my - 8, 16, 16, 8, Color::BLACK);
    c.bx(mx - 5, my - 5, 10, 10, 5, Color::WHITE);
    c.hit(px, py, plane_w, plane_h, Action::AccentSvPicker);

    // Curseur horizontal de teinte.
    let hy = py + plane_h as i32 + 12;
    let hue_stops = [
        (0.0, Color::rgb(255, 0, 0)),
        (0.1667, Color::rgb(255, 255, 0)),
        (0.3333, Color::rgb(0, 255, 0)),
        (0.5, Color::rgb(0, 255, 255)),
        (0.6667, Color::rgb(0, 0, 255)),
        (0.8333, Color::rgb(255, 0, 255)),
        (1.0, Color::rgb(255, 0, 0)),
    ];
    c.bx(px - 1, hy - 1, plane_w + 2, 16, 8, t.inner);
    c.gradient_stops((px, hy, plane_w, 14), &hue_stops, true);
    let hue_x = px + (hue / 360.0 * (plane_w - 1) as f32).round() as i32;
    c.bx(hue_x - 4, hy - 3, 8, 20, 4, Color::BLACK);
    c.bx(hue_x - 2, hy - 2, 4, 18, 2, Color::WHITE);
    c.hit(px, hy - 3, plane_w, 20, Action::AccentHuePicker);

    // Réglages H/S/V et RGB précis, par incréments.
    let vx = x + 365;
    let vy = top + 58;
    let values = [
        ("H", format!("{hue:.0}°"), 0_u8, 5_i16),
        ("S", format!("{:.0}%", saturation * 100.0), 1, 5),
        ("V", format!("{:.0}%", brightness * 100.0), 2, 5),
        ("R", app.accent[0].to_string(), 3, 8),
        ("G", app.accent[1].to_string(), 4, 8),
        ("B", app.accent[2].to_string(), 5, 8),
    ];
    for (index, (label, shown, component, step)) in values.iter().enumerate() {
        let yy = vy + index as i32 * 28;
        c.text(vx, yy + 17, label, 13.0, Medium, t.dim, 22);
        c.text(vx + 24, yy + 17, shown, 13.0, Medium, t.fg, 58);

        let minus_x = vx + 92;
        c.bx(minus_x, yy, 24, 24, 7, t.inner);
        c.text(minus_x + 7, yy + 17, "−", 14.0, Bold, t.fg, 18);
        c.hit(
            minus_x,
            yy,
            24,
            24,
            Action::AdjustAccentComponent(*component, -*step),
        );

        c.bx(minus_x + 30, yy, 24, 24, 7, t.inner);
        c.text(minus_x + 37, yy + 17, "+", 14.0, Bold, t.fg, 18);
        c.hit(
            minus_x + 30,
            yy,
            24,
            24,
            Action::AdjustAccentComponent(*component, *step),
        );
    }

    let hex = if app.typing == Typing::Hex {
        format!("HEX  {}|", app.edit)
    } else {
        format!(
            "HEX  #{:02X}{:02X}{:02X}",
            app.accent[0], app.accent[1], app.accent[2]
        )
    };
    button(
        c,
        t,
        (vx, top + 238, 210),
        &hex,
        app.typing == Typing::Hex,
        Some(Action::HexAccent),
    );

    c.text(x + 28, top + 238, "Préréglages", 13.0, Medium, t.dim, 130);
    for (i, [r, g, b]) in ACCENTS.into_iter().enumerate() {
        let cx = x + 28 + i as i32 * 44;
        if app.accent == [r, g, b] {
            c.bx(cx - 3, top + 260, 34, 34, 17, t.fg);
        }
        c.bx(cx, top + 263, 28, 28, 14, Color::rgb(r, g, b));
        c.hit(cx - 2, top + 261, 32, 32, Action::Accent(i));
    }

    c.text(
        x + 28,
        top + 346,
        "Luminosité du thème",
        17.0,
        Medium,
        t.fg,
        500,
    );
    button(
        c,
        t,
        (x + 28, top + 370, 130),
        "Clair",
        !app.dark,
        Some(Action::Dark(false)),
    );
    button(
        c,
        t,
        (x + 170, top + 370, 130),
        "Sombre",
        app.dark,
        Some(Action::Dark(true)),
    );

    c.text(
        x + 760,
        top + 38,
        "Langue de l’application",
        17.0,
        Medium,
        t.fg,
        300,
    );
    let languages = crate::i18n::LANGUAGES;
    let current_language = languages
        .iter()
        .find(|(code, _)| *code == app.language)
        .map_or("Français", |(_, name)| *name);
    c.bx(x + 760, top + 60, 300, 40, 8, t.inner);
    c.text(x + 774, top + 86, current_language, 15.0, Medium, t.fg, 250);
    // Chevron dessiné (la police n'a pas les glyphes ▴ / ▾).
    for row in 0..4 {
        let half = if app.language_menu_open { row } else { 3 - row };
        c.bx(
            x + 1042 - half * 2,
            top + 76 + row * 3,
            (half * 4 + 2) as u32,
            3,
            1,
            t.dim,
        );
    }
    c.hit(x + 760, top + 60, 300, 40, Action::ToggleLanguageMenu);
    if app.language_menu_open {
        let menu_y = top + 104;
        let row_height = 34;
        c.bx(
            x + 760,
            menu_y,
            300,
            languages.len() as u32 * row_height as u32 + 8,
            8,
            t.card,
        );
        for (index, (code, name)) in languages.iter().enumerate() {
            let row_y = menu_y + 4 + index as i32 * row_height;
            let selected = app.language == *code;
            if selected {
                c.bx(x + 764, row_y, 292, row_height as u32 - 2, 6, t.inner);
            }
            c.text(
                x + 776,
                row_y + 22,
                name,
                14.0,
                if selected { Bold } else { Regular },
                t.fg,
                260,
            );
            c.hit(
                x + 764,
                row_y,
                292,
                row_height as u32,
                Action::SetLanguage(index),
            );
        }
    }
    button(
        c,
        t,
        (x + 28, top + 460, 300),
        "Rétablir les valeurs par défaut",
        false,
        Some(Action::ResetAppearance),
    );
}

pub(crate) fn rgb_to_hsv(rgb: [u8; 3]) -> (f32, f32, f32) {
    let r = f32::from(rgb[0]) / 255.0;
    let g = f32::from(rgb[1]) / 255.0;
    let b = f32::from(rgb[2]) / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let hue = if delta <= f32::EPSILON {
        0.0
    } else if max == r {
        60.0 * ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    (
        hue.rem_euclid(360.0),
        if max <= f32::EPSILON {
            0.0
        } else {
            delta / max
        },
        max,
    )
}

pub(crate) fn hsv_to_rgb(hue: f32, saturation: f32, value: f32) -> [u8; 3] {
    let h = hue.rem_euclid(360.0) / 60.0;
    let s = saturation.clamp(0.0, 1.0);
    let v = value.clamp(0.0, 1.0);
    let chroma = v * s;
    let secondary = chroma * (1.0 - (h.rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (chroma, secondary, 0.0),
        1 => (secondary, chroma, 0.0),
        2 => (0.0, chroma, secondary),
        3 => (0.0, secondary, chroma),
        4 => (secondary, 0.0, chroma),
        _ => (chroma, 0.0, secondary),
    };
    let m = v - chroma;
    let byte = |n: f32| ((n + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    [byte(r), byte(g), byte(b)]
}
