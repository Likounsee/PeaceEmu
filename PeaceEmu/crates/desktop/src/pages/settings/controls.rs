//! Onglet Commandes (manette NES).

#![allow(unused_imports)]

use super::super::*;

/// Manette NES : la touche assignée est écrite sur chaque bouton, cliquable.
pub(crate) fn controller(c: &mut Canvas, app: &Backend, t: Theme, x: i32, y: i32) {
    c.bx(x, y, 580, 240, 22, rgb(0xd9dbe0));
    c.bx(x + 18, y + 44, 544, 178, 12, rgb(0x1a1b1f));
    let key = |c: &mut Canvas,
               action: usize,
               bx: i32,
               by: i32,
               w: u32,
               h: u32,
               radius: u32,
               color: u32| {
        let selected = app.capture == Some(action);
        c.bx(
            bx,
            by,
            w,
            h,
            radius,
            if selected { t.acc } else { rgb(color) },
        );
        let label = app.key_label(action);
        let tw = c.width(&label, 13.0, Bold).min(w as f32);
        c.text(
            bx + ((w as f32 - tw) / 2.0) as i32,
            by + h as i32 / 2 + 5,
            &label,
            13.0,
            Bold,
            if selected { t.onacc } else { rgb(0xffffff) },
            w,
        );
        c.hit(bx, by, w, h, Action::Capture(action));
    };
    if app.controls_profile == 1 {
        key(c, 6, x + 24, y + 8, 92, 30, 8, 0x42454d);
        key(c, 7, x + 464, y + 8, 92, 30, 8, 0x42454d);
        c.text(x + 62, y + 30, "L", 12.0, Bold, rgb(0xffffff), 24);
        c.text(x + 502, y + 30, "R", 12.0, Bold, rgb(0xffffff), 24);
    }
    key(c, 0, x + 98, y + 66, 52, 48, 6, 0x42454d);
    key(c, 1, x + 98, y + 162, 52, 48, 6, 0x42454d);
    key(c, 2, x + 44, y + 114, 54, 48, 6, 0x42454d);
    key(c, 3, x + 150, y + 114, 54, 48, 6, 0x42454d);
    key(c, 9, x + 222, y + 146, 76, 34, 17, 0x5b5e66);
    key(c, 8, x + 308, y + 146, 76, 34, 17, 0x5b5e66);
    key(c, 5, x + 400, y + 128, 70, 70, 35, 0xbe3e48);
    key(c, 4, x + 482, y + 128, 70, 70, 35, 0xbe3e48);
    c.text(x + 232, y + 202, "SELECT", 12.0, Bold, rgb(0xd0545e), 80);
    c.text(x + 322, y + 202, "START", 12.0, Bold, rgb(0xd0545e), 80);
    c.text(x + 430, y + 216, "B", 14.0, Bold, rgb(0xd0545e), 20);
    c.text(x + 512, y + 216, "A", 14.0, Bold, rgb(0xd0545e), 20);
}

/// Réglage turbo : curseur de 0,5× à 4,0× par pas de 0,1 et coupure du son.
pub(crate) fn turbo_bar(c: &mut Canvas, app: &Backend, t: Theme, x: i32, y: i32) {
    c.text(
        x,
        y + 27,
        l(app, "Vitesse turbo", "Turbo speed"),
        15.0,
        Medium,
        t.fg,
        130,
    );
    let left = x + 140;
    c.bx(left, y + 18, 360, 6, 3, t.inner);
    let knob = left + ((app.turbo_speed * 10.0).round() as i32 - 5) * 10;
    c.bx(left, y + 18, (knob - left + 5).max(6) as u32, 6, 3, t.acc);
    c.bx(knob - 3, y + 9, 16, 24, 8, t.acc);
    for tenths in 5u8..=40 {
        c.hit(
            left + i32::from(tenths - 5) * 10,
            y,
            10,
            42,
            Action::TurboSet(tenths),
        );
    }
    c.text(
        left + 380,
        y + 27,
        &format!("{:.1}×", app.turbo_speed),
        17.0,
        Bold,
        t.fg,
        60,
    );
    let label = if app.turbo_mute {
        l(
            app,
            "Couper le son en turbo : oui",
            "Mute audio during turbo: yes",
        )
    } else {
        l(
            app,
            "Couper le son en turbo : non",
            "Mute audio during turbo: no",
        )
    };
    button(
        c,
        t,
        (left + 460, y, 290),
        label,
        false,
        Some(Action::TurboMute),
    );
}
