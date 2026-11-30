use ghostengine::*;
use std::fs;
const W: u32 = 1600;
const H: u32 = 900;
fn rgb(v: u32) -> Color {
    Color::rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
fn rgba(v: u32, a: u8) -> Color {
    let mut c = rgb(v);
    c.a = a;
    c
}
fn r(x: i32, y: i32, w: u32, h: u32) -> Rect {
    Rect::new(x as u32, y as u32, w, h)
}
#[derive(Clone, Copy, PartialEq)]
enum Act {
    Style(usize),
    Page(usize),
    Filter(usize),
    Game(usize),
    Tab(usize),
    Play,
    Pause,
    Stop,
    Close,
    Module,
    Key(usize),
    Accent(usize),
}
#[derive(Clone, Copy)]
struct St {
    style: usize,
    page: usize,
    filter: usize,
    sel: usize,
    tab: usize,
    session: Option<(usize, bool)>,
    module: bool,
    capture: Option<usize>,
    accent: usize,
}
const CONS: [&str; 3] = ["Toutes", "NES", "Game Boy"];
fn console(i: usize) -> usize {
    [1, 2, 1, 2, 1, 1, 2, 1][i]
}
/// indices des jeux visibles, regroupés par console
fn visible(f: usize) -> Vec<usize> {
    let mut v: Vec<usize> = (0..8).filter(|&i| f == 0 || console(i) == f).collect();
    v.sort_by_key(|&i| (console(i), i));
    v
}
struct C {
    fb: Framebuffer,
    reg: FontFace,
    med: FontFace,
    bold: FontFace,
    bird: Texture,
    hits: Vec<(Rect, Act)>,
    st: St,
}
impl C {
    fn bx(&mut self, x: i32, y: i32, w: u32, h: u32, rad: u32, c: Color) {
        fill_rounded_rect_aa(&mut self.fb, r(x, y, w, h), rad, c)
    }
    fn t(&mut self, x: i32, y: i32, s: &str, px: f32, c: Color) {
        draw_text(&mut self.fb, &self.reg, s, Point::new(x, y), px, c);
    }
    fn m(&mut self, x: i32, y: i32, s: &str, px: f32, c: Color) {
        draw_text(&mut self.fb, &self.med, s, Point::new(x, y), px, c);
    }
    fn b(&mut self, x: i32, y: i32, s: &str, px: f32, c: Color) {
        draw_text(&mut self.fb, &self.bold, s, Point::new(x, y), px, c);
    }
    fn logo(&mut self, x: i32, y: i32, s: u32) {
        let h = s * self.bird.height() / self.bird.width();
        let all = r(0, 0, W, H);
        draw_texture_clipped(
            &mut self.fb,
            &self.bird,
            r(x, y, s, h),
            TextureFilter::Bilinear,
            all,
        )
    }
    /// rounded linear gradient, optionally with abstract origami shapes
    fn grad(&mut self, x: i32, y: i32, w: u32, h: u32, rad: u32, a: u32, b: u32, art: Option<u32>) {
        let mut l = Framebuffer::new(w, h, rgb(a)).unwrap();
        let g = Gradient::new(vec![
            GradientStop {
                position: 0.0,
                color: rgb(a),
            },
            GradientStop {
                position: 1.0,
                color: rgb(b),
            },
        ])
        .unwrap();
        fill_rect_linear_gradient_parallel(
            &mut l,
            r(0, 0, w, h),
            Vector::new(0.0, 0.0),
            Vector::new(w as f32, h as f32),
            &g,
        );
        if let Some(k) = art {
            let (wf, hf) = (w as i32, h as i32);
            for i in 0..4u32 {
                let q = (k * 37 + i * 53) % 100;
                let cx = wf * (20 + (q as i32 * 7) % 65) / 100;
                let cy = hf * (18 + (q as i32 * 3 + i as i32 * 17) % 50) / 100;
                let s = wf.min(hf) * (22 + (q as i32 % 24)) / 100;
                fill_polygon_aa(
                    &mut l,
                    &[
                        Point::new(cx - s, cy + s / 3),
                        Point::new(cx + s / 2, cy - s),
                        Point::new(cx + s / 4, cy + s),
                    ],
                    rgba(0xffffff, 22 + (i as u8) * 10),
                );
            }
        }
        let mut px = l.pixels().to_vec();
        let rf = rad as f32;
        for j in 0..h {
            for i in 0..w {
                let fx = i as f32 + 0.5;
                let fy = j as f32 + 0.5;
                let dx = (rf - fx).max(fx - (w as f32 - rf)).max(0.0);
                let dy = (rf - fy).max(fy - (h as f32 - rf)).max(0.0);
                let cov = (rf + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
                if dx > 0.0 && dy > 0.0 {
                    px[(j * w + i) as usize].a = (cov * 255.0) as u8;
                }
            }
        }
        let tx = Texture::new(w, h, px).unwrap();
        draw_texture_clipped(
            &mut self.fb,
            &tx,
            r(x, y, w, h),
            TextureFilter::Nearest,
            r(0, 0, W, H),
        );
    }
}
const G: [(&str, u32, u32); 8] = [
    ("Jeu démo 1", 0x1b6ca8, 0x0b2340),
    ("Jeu démo 2", 0x2f9e77, 0x0d3b34),
    ("Jeu démo 3", 0x7a4fb5, 0x251541),
    ("Jeu démo 4", 0xc4683c, 0x3d1a14),
    ("Jeu démo 5", 0x3a8fb7, 0x16324a),
    ("Jeu démo 6", 0xb54f78, 0x3a1530),
    ("Jeu démo 7", 0x8a9a3c, 0x27300f),
    ("Jeu démo 8", 0x4f63b5, 0x151c41),
];

// A : console de salon
fn a(c: &mut C) {
    c.grad(0, 0, W, H, 0, 0x0e3a4a, 0x05090f, None);
    c.grad(
        880,
        150,
        648,
        390,
        32,
        G[c.st.sel].1,
        G[c.st.sel].2,
        Some(1),
    );
    c.logo(56, 36, 58);
    c.b(128, 72, "PeaceEmu", 28.0, rgb(0xffffff));
    nav_a(c);
    c.m(
        72,
        238,
        &format!("REPRENDRE  ·  {}", CONS[console(c.st.sel)]),
        16.0,
        rgb(0x69ea82),
    );
    c.b(68, 322, G[c.st.sel].0, 76.0, rgb(0xffffff));
    c.t(
        72,
        372,
        "Ta dernière partie, prête à reprendre là où tu l'as laissée.",
        22.0,
        rgba(0xffffff, 180),
    );
    c.grad(72, 414, 210, 62, 31, 0x00caf0, 0x7cf56c, None);
    c.b(129, 453, "▶  Jouer", 22.0, rgb(0x04141a));
    c.hit(72, 414, 210, 62, Act::Play);
    c.bx(300, 414, 220, 62, 31, rgba(0xffffff, 28));
    c.m(342, 452, "Sauvegardes", 21.0, rgb(0xffffff));
    c.b(72, 570, "Récemment joués", 24.0, rgb(0xffffff));
    let mut x = 72;
    for (i, g) in G.iter().enumerate().take(6) {
        let f = i == c.st.sel;
        let (w, h, y) = if f { (244, 214, 590) } else { (216, 190, 604) };
        if f {
            c.bx(x - 5, y - 5, w + 10, h + 10, 23, rgb(0x69ea82));
        }
        c.grad(x, y, w, h, 18, g.1, g.2, Some(i as u32 + 1));
        c.b(x + 16, y + h as i32 - 20, g.0, 19.0, rgb(0xffffff));
        c.hit(x, y, w, h, Act::Game(i));
        x += w as i32 + 24;
    }
    let mut x = 72;
    for (k, l) in [
        ("A", "Jouer"),
        ("X", "Options"),
        ("Y", "Rechercher"),
        ("LB / RB", "Changer d'onglet"),
    ] {
        let kw = if k.len() > 1 { 86 } else { 32 };
        c.bx(x, 845, kw, 32, 16, rgba(0xffffff, 38));
        c.b(x + 10, 867, k, 16.0, rgb(0xffffff));
        c.t(x + kw as i32 + 10, 867, l, 17.0, rgba(0xffffff, 170));
        x += kw as i32 + 190;
    }
}
// C : clair et épuré
fn cc(c: &mut C) {
    c.fb.clear(rgb(0xf4f7f5));
    c.logo(64, 30, 48);
    c.b(124, 64, "PeaceEmu", 24.0, rgb(0x10241f));
    nav_c(c);
    c.grad(64, 116, 1000, 372, 28, 0xbdf3d0, 0xa9e4f4, None);
    c.grad(
        700,
        140,
        330,
        324,
        22,
        G[c.st.sel].1,
        G[c.st.sel].2,
        Some(5),
    );
    c.m(112, 196, "Continuer à jouer", 18.0, rgb(0x23735c));
    c.b(108, 272, G[c.st.sel].0, 58.0, rgb(0x0c2a22));
    c.t(112, 316, CONS[console(c.st.sel)], 19.0, rgb(0x39665a));
    c.bx(112, 370, 184, 58, 29, rgb(0x0c2a22));
    c.b(165, 406, "▶  Jouer", 19.0, rgb(0xffffff));
    c.hit(112, 370, 184, 58, Act::Play);
    c.bx(1088, 116, 448, 372, 28, rgb(0xffffff));
    c.b(1124, 168, "Ton PeaceEmu", 22.0, rgb(0x10241f));
    for (i, (k, v)) in [
        ("Jeux dans la bibliothèque", "8"),
        ("Modules installés", if c.st.module { "1" } else { "0" }),
        (
            "Sessions ouvertes",
            if c.st.session.is_some() { "1" } else { "0" },
        ),
    ]
    .iter()
    .enumerate()
    {
        let y = 226 + i as i32 * 66;
        c.t(1124, y, k, 17.0, rgb(0x5a6e68));
        c.b(1480, y + 3, v, 26.0, rgb(0x10241f));
        c.bx(1124, y + 26, 376, 1, 0, rgb(0xe3ebe7));
    }
    c.bx(1124, 416, 376, 48, 24, rgb(0xe4f6ec));
    c.b(1236, 446, "+ Importer un jeu", 16.0, rgb(0x176248));
    c.b(64, 556, "Ajoutés récemment", 24.0, rgb(0x10241f));
    c.m(1438, 556, "Tout voir →", 16.0, rgb(0x23735c));
    c.hit(1420, 530, 130, 40, Act::Page(1));
    for (i, g) in G.iter().enumerate().take(6) {
        let x = 64 + i as i32 * 250;
        c.bx(x, 584, 222, 272, 20, rgb(0xffffff));
        c.grad(x + 10, 594, 202, 196, 14, g.1, g.2, Some(i as u32 + 4));
        c.b(x + 16, 822, g.0, 17.0, rgb(0x10241f));
        c.hit(x, 584, 222, 272, Act::Game(i));
        c.t(x + 16, 843, CONS[console(i)], 13.0, rgb(0x7a8c86));
    }
}
impl C {
    fn hit(&mut self, x: i32, y: i32, w: u32, h: u32, a: Act) {
        self.hits.push((r(x, y, w, h), a))
    }
    /// pastille cliquable
    fn chip(
        &mut self,
        x: i32,
        y: i32,
        w: u32,
        label: &str,
        on: bool,
        bg: Color,
        fg: Color,
        onbg: Color,
        onfg: Color,
        a: Act,
    ) {
        self.bx(x, y, w, 42, 21, if on { onbg } else { bg });
        let tw = self.med.measure(label, 16.0).width;
        self.m(
            x + ((w as f32 - tw) / 2.0) as i32,
            y + 27,
            label,
            16.0,
            if on { onfg } else { fg },
        );
        self.hit(x, y, w, 42, a)
    }
}
const NAV: [&str; 6] = [
    "Accueil",
    "Bibliothèque",
    "Jeu",
    "Sessions",
    "Systèmes",
    "Paramètres",
];
fn start(style: usize, page: usize) -> St {
    St {
        style,
        page,
        filter: 0,
        sel: 0,
        tab: 0,
        session: None,
        module: true,
        capture: None,
        accent: 0,
    }
}
fn nav_a(c: &mut C) {
    for i in 0..6 {
        let on = c.st.page == i;
        c.chip(
            420 + i as i32 * 180,
            38,
            166,
            NAV[i],
            on,
            rgba(0xffffff, 0),
            rgb(0xc9d6da),
            rgb(0xffffff),
            rgb(0x08131a),
            Act::Page(i),
        );
    }
}
fn nav_c(c: &mut C) {
    c.bx(420, 28, 964, 54, 27, rgb(0xffffff));
    for i in 0..6 {
        let on = c.st.page == i;
        c.chip(
            426 + i as i32 * 159,
            34,
            157,
            NAV[i],
            on,
            rgb(0xffffff),
            rgb(0x5a6e68),
            rgb(0x10241f),
            rgb(0xffffff),
            Act::Page(i),
        );
    }
}
fn side_b(c: &mut C) {
    c.fb.clear(rgb(0x0f1217));
    c.bx(0, 0, 248, H, 0, rgb(0x151a21));
    c.logo(24, 26, 46);
    c.b(82, 57, "PeaceEmu", 23.0, rgb(0xf2f5f7));
    for i in 0..6 {
        let y = 100 + i as i32 * 48;
        if c.st.page == i {
            c.bx(12, y, 224, 44, 10, rgba(0x2fe3a0, 30));
            c.bx(12, y + 10, 4, 24, 2, rgb(0x2fe3a0));
            c.b(36, y + 29, NAV[i], 17.0, rgb(0xffffff));
        } else {
            c.m(36, y + 29, NAV[i], 17.0, rgb(0x98a4b3));
        }
        c.hit(12, y, 224, 44, Act::Page(i));
    }
    c.b(28, 430, "CONSOLES", 12.0, rgb(0x657182));
    for f in 0..3 {
        let y = 446 + f as i32 * 46;
        if c.st.filter == f && c.st.page == 1 {
            c.bx(12, y, 224, 40, 10, rgb(0x222b35));
        }
        c.m(28, y + 26, CONS[f], 16.0, rgb(0xc5ced8));
        c.t(
            206,
            y + 26,
            &visible(f).len().to_string(),
            15.0,
            rgb(0x657182),
        );
        c.hit(12, y, 224, 40, Act::Filter(f));
    }
}
fn detail_b(c: &mut C) {
    let s = c.st.sel;
    c.bx(1272, 0, 328, H, 0, rgb(0x151a21));
    c.grad(1296, 28, 280, 300, 14, G[s].1, G[s].2, Some(2));
    c.b(1296, 374, G[s].0, 28.0, rgb(0xffffff));
    c.t(1296, 402, CONS[console(s)], 15.0, rgb(0x8d99a8));
    c.bx(1296, 428, 280, 52, 12, rgb(0x2fe3a0));
    c.b(1397, 461, "▶  Jouer", 18.0, rgb(0x06150f));
    c.hit(1296, 428, 280, 52, Act::Play);
}
fn home_b(c: &mut C) {
    side_b(c);
    detail_b(c);
    c.b(288, 64, "Accueil", 34.0, rgb(0xffffff));
    let s = c.st.sel;
    c.grad(288, 100, 952, 330, 18, G[s].1, G[s].2, Some(3));
    c.m(320, 320, "CONTINUER À JOUER", 14.0, rgb(0x2fe3a0));
    c.b(320, 374, G[s].0, 44.0, rgb(0xffffff));
    c.t(320, 406, CONS[console(s)], 17.0, rgb(0xd5dee8));
    c.b(288, 490, "Ajoutés récemment", 22.0, rgb(0xffffff));
    for i in 0..5 {
        let x = 288 + i as i32 * 192;
        if i == s {
            c.bx(x - 3, 515, 176, 230, 15, rgb(0x2fe3a0));
        }
        c.grad(x, 518, 170, 224, 12, G[i].1, G[i].2, Some(i as u32 + 2));
        c.b(x + 2, 774, G[i].0, 16.0, rgb(0xf2f5f7));
        c.t(x + 2, 796, CONS[console(i)], 13.0, rgb(0x7d8998));
        c.hit(x, 518, 170, 224, Act::Game(i));
    }
}
/// grille commune : 4 colonnes, 2 rangées
fn grid(
    c: &mut C,
    x0: i32,
    y0: i32,
    step: i32,
    cw: u32,
    ch: u32,
    title: Color,
    sub: Color,
    acc: Color,
) {
    for (n, i) in visible(c.st.filter).into_iter().enumerate() {
        let x = x0 + (n as i32 % 4) * step;
        let y = y0 + (n as i32 / 4) * (ch as i32 + 72);
        if i == c.st.sel {
            c.bx(x - 4, y - 4, cw + 8, ch + 8, 18, acc);
        }
        c.grad(x, y, cw, ch, 14, G[i].1, G[i].2, Some(i as u32 + 2));
        c.b(x + 2, y + ch as i32 + 28, G[i].0, 17.0, title);
        c.t(x + 2, y + ch as i32 + 49, CONS[console(i)], 13.0, sub);
        c.hit(x, y, cw, ch, Act::Game(i));
    }
}
fn lib_a(c: &mut C) {
    c.grad(0, 0, W, H, 0, 0x0e3a4a, 0x05090f, None);
    c.logo(56, 36, 58);
    c.b(128, 72, "PeaceEmu", 28.0, rgb(0xffffff));
    nav_a(c);
    c.b(72, 172, "Bibliothèque", 46.0, rgb(0xffffff));
    for f in 0..3 {
        c.chip(
            72 + f as i32 * 166,
            204,
            150,
            CONS[f],
            c.st.filter == f,
            rgba(0xffffff, 28),
            rgb(0xffffff),
            rgb(0x69ea82),
            rgb(0x04141a),
            Act::Filter(f),
        );
    }
    lib_tools(c, 204);
    grid(
        c,
        72,
        280,
        374,
        334,
        224,
        rgb(0xffffff),
        rgb(0x9fb4bb),
        rgb(0x69ea82),
    );
}
fn lib_b(c: &mut C) {
    side_b(c);
    detail_b(c);
    let k = pal(c);
    c.bx(750, 100, 320, 42, 10, k.card);
    c.t(770, 127, "Rechercher un titre ou un chemin…", 15.0, k.dim);
    button(c, 1084, 100, 156, "Importer…", true, None);
    c.b(288, 64, "Bibliothèque", 34.0, rgb(0xffffff));
    for f in 0..3 {
        c.chip(
            288 + f as i32 * 142,
            100,
            128,
            CONS[f],
            c.st.filter == f,
            rgb(0x1a2028),
            rgb(0xaab4c0),
            rgb(0xeef2f5),
            rgb(0x10151b),
            Act::Filter(f),
        );
    }
    grid(
        c,
        288,
        178,
        240,
        216,
        270,
        rgb(0xf2f5f7),
        rgb(0x7d8998),
        rgb(0x2fe3a0),
    );
}
fn lib_c(c: &mut C) {
    c.fb.clear(rgb(0xf4f7f5));
    c.logo(64, 30, 48);
    c.b(124, 64, "PeaceEmu", 24.0, rgb(0x10241f));
    nav_c(c);
    c.b(64, 160, "Bibliothèque", 40.0, rgb(0x10241f));
    for f in 0..3 {
        c.chip(
            64 + f as i32 * 166,
            190,
            150,
            CONS[f],
            c.st.filter == f,
            rgb(0xffffff),
            rgb(0x3c554d),
            rgb(0x10241f),
            rgb(0xffffff),
            Act::Filter(f),
        );
    }
    lib_tools(c, 190);
    grid(
        c,
        64,
        268,
        378,
        338,
        230,
        rgb(0x10241f),
        rgb(0x6d8179),
        rgb(0x23a877),
    );
}
/// palette des pages communes, selon le style
#[derive(Clone, Copy)]
struct Pal {
    card: Color,
    inner: Color,
    fg: Color,
    dim: Color,
    acc: Color,
    onacc: Color,
    line: Color,
    x: i32,
    w: u32,
    y: i32,
}
const ACCENTS: [u32; 4] = [0x2fe3a0, 0x00caf0, 0x9b87f5, 0xf59e5b];
fn pal(c: &C) -> Pal {
    let acc = rgb(ACCENTS[c.st.accent]);
    match c.st.style {
        0 => Pal {
            card: rgba(0xffffff, 20),
            inner: rgba(0xffffff, 22),
            fg: rgb(0xffffff),
            dim: rgb(0x9fb4bb),
            acc,
            onacc: rgb(0x04141a),
            line: rgba(0xffffff, 34),
            x: 72,
            w: 1456,
            y: 150,
        },
        1 => Pal {
            card: rgb(0x171d25),
            inner: rgb(0x222b35),
            fg: rgb(0xf2f5f7),
            dim: rgb(0x8d99a8),
            acc,
            onacc: rgb(0x06150f),
            line: rgb(0x2a333f),
            x: 288,
            w: 1272,
            y: 40,
        },
        _ => Pal {
            card: rgb(0xffffff),
            inner: rgb(0xeaf1ee),
            fg: rgb(0x10241f),
            dim: rgb(0x5a6e68),
            acc,
            onacc: rgb(0x06150f),
            line: rgb(0xdde7e2),
            x: 64,
            w: 1472,
            y: 140,
        },
    }
}
fn shell(c: &mut C) {
    match c.st.style {
        0 => {
            c.grad(0, 0, W, H, 0, 0x0e3a4a, 0x05090f, None);
            c.logo(56, 36, 58);
            c.b(128, 72, "PeaceEmu", 28.0, rgb(0xffffff));
            nav_a(c);
        }
        1 => side_b(c),
        _ => {
            c.fb.clear(rgb(0xf4f7f5));
            c.logo(64, 30, 48);
            c.b(124, 64, "PeaceEmu", 24.0, rgb(0x10241f));
            nav_c(c);
        }
    }
}
fn button(c: &mut C, x: i32, y: i32, w: u32, label: &str, primary: bool, a: Option<Act>) {
    let k = pal(c);
    let (bg, fg) = if primary {
        (k.acc, k.onacc)
    } else {
        (k.inner, k.fg)
    };
    c.bx(x, y, w, 42, 12, bg);
    let tw = c.med.measure(label, 15.0).width;
    c.m(x + ((w as f32 - tw) / 2.0) as i32, y + 26, label, 15.0, fg);
    if let Some(a) = a {
        c.hit(x, y, w, 42, a)
    }
}
fn badge(c: &mut C, x: i32, y: i32, label: &str, on: bool) -> i32 {
    let k = pal(c);
    let w = c.med.measure(label, 13.0).width as u32 + 24;
    c.bx(x, y, w, 28, 14, k.inner);
    c.m(x + 12, y + 19, label, 13.0, if on { k.fg } else { k.dim });
    x + w as i32 + 10
}
fn card(c: &mut C, x: i32, y: i32, w: u32, h: u32) {
    let k = pal(c);
    c.bx(x, y, w, h, 18, k.card)
}
fn header(c: &mut C, title: &str, desc: &str) {
    let k = pal(c);
    c.b(k.x, k.y + 36, title, 34.0, k.fg);
    c.t(k.x, k.y + 68, desc, 16.0, k.dim)
}
/// recherche, import et lancement dans les bibliothèques sans panneau latéral
fn lib_tools(c: &mut C, y: i32) {
    let k = pal(c);
    c.bx(700, y, 430, 42, 21, k.card);
    c.t(
        722,
        y + 27,
        "Rechercher un titre ou un chemin…",
        15.0,
        k.dim,
    );
    button(c, 1146, y, 180, "Importer des jeux…", false, None);
    button(c, 1342, y, 186, "▶  Lancer", true, Some(Act::Play));
}
const STEP: i32 = 96;
fn game(c: &mut C) {
    let k = pal(c);
    let (x, w, y) = (k.x, k.w, k.y);
    header(
        c,
        "Moniteur de session",
        "Cycle de vie de la session et capacités multimédias.",
    );
    button(
        c,
        x + w as i32 - 430,
        y + 10,
        205,
        "Gérer les sessions",
        false,
        Some(Act::Page(3)),
    );
    button(
        c,
        x + w as i32 - 210,
        y + 10,
        210,
        "Ouvrir la bibliothèque",
        false,
        Some(Act::Page(1)),
    );
    card(c, x, y + STEP, w, 140);
    if let Some((g, paused)) = c.st.session {
        c.b(
            x + 24,
            y + STEP + 38,
            &format!("{} · {} · Session 1", G[g].0, CONS[console(g)]),
            19.0,
            k.fg,
        );
        badge(
            c,
            x + 520,
            y + STEP + 18,
            if paused { "En pause" } else { "En cours" },
            true,
        );
        button(
            c,
            x + 24,
            y + STEP + 56,
            170,
            if paused { "Reprendre (P)" } else { "Pause (P)" },
            true,
            Some(Act::Pause),
        );
        for (i, l) in [
            "Sauver l'état (F5)",
            "Charger l'état (F8)",
            "Sauver la partie",
            "Réinitialiser (F1)",
        ]
        .iter()
        .enumerate()
        {
            button(
                c,
                x + 208 + i as i32 * 196,
                y + STEP + 56,
                182,
                l,
                false,
                None,
            );
        }
        button(
            c,
            x + 992,
            y + STEP + 56,
            130,
            "Arrêter",
            false,
            Some(Act::Stop),
        );
        let mut bx = x + 24;
        for l in [
            "Vidéo : disponible",
            "Audio : lecture intégrée",
            "Sauvegardes en jeu : disponibles",
            "Entrée : clavier",
        ] {
            bx = badge(c, bx, y + STEP + 106, l, true);
        }
    } else {
        c.b(
            x + 24,
            y + STEP + 42,
            "Aucune session de jeu active",
            20.0,
            k.fg,
        );
        c.t(
            x + 24,
            y + STEP + 70,
            "Lance un jeu depuis la bibliothèque pour ouvrir une session.",
            15.0,
            k.dim,
        );
        button(
            c,
            x + 24,
            y + STEP + 86,
            230,
            "Ouvrir la bibliothèque",
            true,
            Some(Act::Page(1)),
        );
    }
    card(c, x, y + 252, w, 440);
    let sx = x + 36;
    c.bx(sx, y + 276, 560, 392, 12, rgb(0x05070a));
    c.m(
        sx + 175,
        y + 478,
        if c.st.session.is_some() {
            "IMAGE DU JEU (démo)"
        } else {
            "APERÇU DU MONITEUR"
        },
        16.0,
        rgb(0x8d99a8),
    );
    c.b(x + 640, y + 320, "Commandes", 22.0, k.fg);
    for (i, (key, act)) in [
        ("Flèches", "Déplacement"),
        ("Z / X", "Boutons A et B"),
        ("Entrée", "Démarrer"),
        ("Retour", "Sélection"),
    ]
    .iter()
    .enumerate()
    {
        let yy = y + 352 + i as i32 * 56;
        c.bx(x + 640, yy, 150, 38, 8, k.inner);
        c.m(x + 660, yy + 24, key, 15.0, k.fg);
        c.t(x + 810, yy + 24, act, 16.0, k.dim);
    }
    c.t(
        x,
        y + 728,
        "État des médias : en attente du cœur. Le son est lu si le cœur émet de l'audio.",
        14.0,
        k.dim,
    );
}
fn sessions(c: &mut C) {
    let k = pal(c);
    let (x, w, y) = (k.x, k.w, k.y);
    header(
        c,
        "Gestionnaire de sessions",
        "Suis l'état des sessions et contrôle leur cycle de vie.",
    );
    let Some((g, paused)) = c.st.session else {
        card(c, x, y + STEP, w, 300);
        c.b(x + 40, y + STEP + 110, "Aucune session ouverte", 28.0, k.fg);
        c.t(
            x + 40,
            y + STEP + 150,
            "Ouvre une session à partir d'un jeu importé pour consulter son état et ses capacités.",
            17.0,
            k.dim,
        );
        button(
            c,
            x + 40,
            y + STEP + 184,
            240,
            "Ouvrir la bibliothèque",
            true,
            Some(Act::Page(1)),
        );
        return;
    };
    button(
        c,
        x + w as i32 - 170,
        y + 10,
        170,
        "Tout fermer",
        false,
        Some(Act::Close),
    );
    card(c, x, y + STEP, w, 200);
    c.grad(x + 24, y + STEP + 24, 152, 152, 12, G[g].1, G[g].2, Some(2));
    c.b(x + 204, y + STEP + 56, G[g].0, 26.0, k.fg);
    c.t(x + 204, y + STEP + 84, CONS[console(g)], 15.0, k.dim);
    badge(
        c,
        x + 204,
        y + STEP + 100,
        if paused { "En pause" } else { "En cours" },
        true,
    );
    button(
        c,
        x + 204,
        y + STEP + 140,
        150,
        if paused {
            "Reprendre"
        } else {
            "Mettre en pause"
        },
        true,
        Some(Act::Pause),
    );
    for (i, l) in [
        "Sauvegarder",
        "Charger l'état",
        "Sauver la partie",
        "Réinitialiser",
    ]
    .iter()
    .enumerate()
    {
        button(
            c,
            x + 368 + i as i32 * 166,
            y + STEP + 140,
            152,
            l,
            false,
            None,
        );
    }
    button(
        c,
        x + 1032,
        y + STEP + 140,
        96,
        "Arrêter",
        false,
        Some(Act::Stop),
    );
    button(
        c,
        x + 1140,
        y + STEP + 140,
        96,
        "Fermer",
        false,
        Some(Act::Close),
    );
    card(c, x, y + 312, w, 420);
    c.b(x + 24, y + 354, "Diagnostics de session", 20.0, k.fg);
    for (i, (a, b)) in [
        ("Identifiant de session", "1"),
        ("Sélectionnée par l'hôte", "Oui"),
        (
            "État du cycle de vie",
            if paused { "En pause" } else { "En cours" },
        ),
        ("Contenu chargé", "Oui"),
        ("Capacité de sortie vidéo", "Disponible"),
        ("Capacité de sortie audio", "Disponible"),
        ("Dernière erreur d'exécution/média", "Aucune"),
        ("Diagnostic du cœur", "Aucun"),
    ]
    .iter()
    .enumerate()
    {
        let yy = y + 394 + i as i32 * 36;
        c.t(x + 24, yy, a, 15.0, k.dim);
        c.m(x + 420, yy, b, 15.0, k.fg);
        c.bx(x + 24, yy + 12, w - 48, 1, 0, k.line);
    }
    button(
        c,
        x + 24,
        y + 676,
        290,
        "Copier le diagnostic de session",
        false,
        None,
    );
}
fn systems(c: &mut C) {
    let k = pal(c);
    let (x, w, y) = (k.x, k.w, k.y);
    header(
        c,
        "Systèmes et modules",
        "Installe un module pour ajouter sa console ; son installation l'active automatiquement.",
    );
    let m = c.st.module;
    let n = if m { "1" } else { "0" };
    let cw = (w - 40) / 3;
    for (i, (t, v, d)) in [
        ("CŒURS", "0", "enregistrés dans cette compilation"),
        ("INSTALLÉS", n, "modules prêts à l'emploi"),
        ("PAQUETS", n, "paquets installés"),
    ]
    .iter()
    .enumerate()
    {
        let xx = x + i as i32 * (cw as i32 + 20);
        card(c, xx, y + STEP, cw, 130);
        c.m(xx + 24, y + STEP + 34, t, 13.0, k.dim);
        c.b(xx + 24, y + STEP + 80, v, 40.0, k.fg);
        c.t(xx + 24, y + STEP + 108, d, 14.0, k.dim);
    }
    c.b(x, y + 280, "Modules disponibles", 22.0, k.fg);
    card(c, x, y + 300, w, 230);
    c.b(x + 24, y + 342, "PeaceEmu NES", 22.0, k.fg);
    c.t(
        x + 24,
        y + 370,
        "Cœur d'émulation Nintendo Entertainment System",
        15.0,
        k.dim,
    );
    badge(
        c,
        x + 24,
        y + 386,
        if m {
            "Installé · Activé"
        } else {
            "Non installé"
        },
        m,
    );
    c.m(x + 24, y + 446, "CAPACITÉS", 13.0, k.dim);
    let mut bx = x + 24;
    for l in [
        "Contenu",
        "Entrées",
        "Vidéo",
        "États de sauvegarde",
        "Sauvegardes persistantes",
    ] {
        bx = badge(c, bx, y + 462, l, true);
    }
    button(
        c,
        x + w as i32 - 204,
        y + 322,
        180,
        if m { "Désinstaller" } else { "Installer" },
        !m,
        Some(Act::Module),
    );
    c.b(x, y + 582, "Modules installés", 22.0, k.fg);
    card(c, x, y + 602, w, 90);
    if m {
        c.m(x + 24, y + 640, "PeaceEmu NES", 17.0, k.fg);
        c.t(x + 24, y + 666, "Paquet externe", 14.0, k.dim);
    } else {
        c.t(
            x + 24,
            y + 652,
            "Aucun paquet de module externe n'est enregistré comme installé.",
            15.0,
            k.dim,
        );
    }
}
fn settings(c: &mut C) {
    let k = pal(c);
    let (x, y) = (k.x, k.y);
    header(
        c,
        "Paramètres",
        "Préférences de l'application, enregistrées sur cet ordinateur.",
    );
    for (i, l) in ["Apparence", "Commandes", "Application"].iter().enumerate() {
        button(
            c,
            x + i as i32 * 176,
            y + 90,
            164,
            l,
            c.st.tab == i,
            Some(Act::Tab(i)),
        );
    }
    match c.st.tab {
        0 => looks(c),
        1 => controls(c),
        _ => application(c),
    }
}
fn looks(c: &mut C) {
    let k = pal(c);
    let (x, w, y) = (k.x, k.w, k.y + 150);
    let st = c.st;
    c.b(x, y + 22, "Style de l'interface", 20.0, k.fg);
    let names = ["Console de salon", "Launcher de bureau", "Clair et épuré"];
    let cw = (w - 40) / 3;
    let ch = cw * 9 / 16;
    for i in 0..3 {
        let xx = x + i as i32 * (cw as i32 + 20);
        if st.style == i {
            c.bx(xx - 4, y + 36, cw + 8, ch + 52, 16, k.acc);
        } else {
            card(c, xx, y + 40, cw, ch + 44);
        }
        c.st = St {
            style: i,
            page: 0,
            ..st
        };
        let saved = std::mem::replace(&mut c.fb, Framebuffer::new(W, H, Color::BLACK).unwrap());
        let n = c.hits.len();
        home(c);
        c.hits.truncate(n);
        let shot = std::mem::replace(&mut c.fb, saved);
        let tx = Texture::new(W, H, shot.pixels().to_vec()).unwrap();
        c.st = st;
        draw_texture_clipped(
            &mut c.fb,
            &tx,
            r(xx + 8, y + 48, cw - 16, (cw - 16) * 9 / 16),
            TextureFilter::Bilinear,
            r(0, 0, W, H),
        );
        c.m(
            xx + 16,
            y + ch as i32 + 70,
            names[i],
            17.0,
            if st.style == i { k.onacc } else { k.fg },
        );
        c.hit(xx, y + 40, cw, ch + 44, Act::Style(i));
    }
    let y = y + ch as i32 + 94;
    card(c, x, y - 4, w, 160);
    c.m(x + 24, y + 28, "Thème de l'interface", 17.0, k.fg);
    button(
        c,
        x + 420,
        y + 2,
        110,
        "Clair",
        st.style == 2,
        Some(Act::Style(2)),
    );
    button(
        c,
        x + 544,
        y + 2,
        110,
        "Sombre",
        st.style != 2,
        Some(Act::Style(1)),
    );
    c.m(x + 24, y + 76, "Couleur d'accentuation", 17.0, k.fg);
    for (i, a) in ACCENTS.iter().enumerate() {
        let cx = x + 442 + i as i32 * 56;
        if st.accent == i {
            fill_circle_aa(&mut c.fb, Point::new(cx, y + 70), 22, k.fg);
        }
        fill_circle_aa(&mut c.fb, Point::new(cx, y + 70), 17, rgb(*a));
        c.hit(cx - 20, y + 50, 40, 40, Act::Accent(i));
    }
    c.m(x + 24, y + 124, "Langue de l'application", 17.0, k.fg);
    button(c, x + 420, y + 98, 160, "Français", false, None);
    button(
        c,
        x + 700,
        y + 98,
        290,
        "Rétablir les valeurs par défaut",
        false,
        Some(Act::Accent(0)),
    );
}
fn controls(c: &mut C) {
    let k = pal(c);
    let (x, w, y) = (k.x, k.w, k.y + 150);
    card(c, x, y, w, 520);
    c.b(x + 24, y + 42, "Manette NES — Joueur 1", 20.0, k.fg);
    c.t(x+24,y+70,"Une configuration clavier par console. Clique sur un bouton, puis appuie sur la nouvelle touche.",15.0,k.dim);
    let px = x + 24;
    c.bx(px, y + 96, 640, 270, 24, rgb(0xdcdee2));
    c.bx(px + 22, y + 150, 596, 194, 12, rgb(0x18191c));
    c.bx(px + 78, y + 218, 132, 44, 6, rgb(0x3a3c42));
    c.bx(px + 122, y + 174, 44, 132, 6, rgb(0x3a3c42));
    for i in 0..2 {
        c.bx(px + 246 + i * 92, y + 266, 74, 24, 12, rgb(0x55585f));
    }
    c.m(px + 248, y + 316, "SELECT", 13.0, rgb(0xbe3e48));
    c.m(px + 344, y + 316, "START", 13.0, rgb(0xbe3e48));
    for (i, l) in ["B", "A"].iter().enumerate() {
        let cx = px + 478 + i as i32 * 88;
        fill_circle_aa(&mut c.fb, Point::new(cx, y + 256), 34, rgb(0xbe3e48));
        c.b(cx - 7, y + 264, l, 22.0, rgb(0xffffff));
    }
    for (i, (a, key)) in [
        ("Haut", "↑"),
        ("Bas", "↓"),
        ("Gauche", "←"),
        ("Droite", "→"),
        ("A", "X"),
        ("B", "Z"),
        ("Start", "Entrée"),
        ("Select", "Retour arrière"),
    ]
    .iter()
    .enumerate()
    {
        let yy = y + 96 + i as i32 * 50;
        let cap = c.st.capture == Some(i);
        c.t(x + 710, yy + 26, a, 16.0, k.fg);
        button(
            c,
            x + 850,
            yy,
            200,
            if cap { "Appuie sur une touche…" } else { key },
            cap,
            Some(Act::Key(i)),
        );
    }
    button(c, x + 24, y + 456, 170, "Réinitialiser", false, None);
}
fn application(c: &mut C) {
    let k = pal(c);
    let (x, w, y) = (k.x, k.w, k.y + 150);
    let h = (w - 20) / 2;
    let x2 = x + h as i32 + 20;
    card(c, x, y, h, 170);
    c.b(x + 24, y + 40, "À propos", 20.0, k.fg);
    c.b(x + 24, y + 84, "PeaceEmu 0.3.0", 24.0, k.fg);
    c.t(
        x + 24,
        y + 114,
        "Les chemins et les préférences visuelles sont",
        15.0,
        k.dim,
    );
    c.t(
        x + 24,
        y + 136,
        "enregistrés dans ta configuration utilisateur.",
        15.0,
        k.dim,
    );
    card(c, x2, y, h, 170);
    c.b(x2 + 24, y + 40, "Paramètres du cœur", 20.0, k.fg);
    badge(c, x2 + 24, y + 58, "Bientôt", false);
    c.t(
        x2 + 24,
        y + 118,
        "Aucun réglage matériel propre au cœur",
        15.0,
        k.dim,
    );
    c.t(x2 + 24, y + 140, "n'est actuellement proposé.", 15.0, k.dim);
    card(c, x, y + 186, h, 380);
    c.b(x + 24, y + 226, "Mises à jour", 20.0, k.fg);
    badge(c, x + 24, y + 244, "Non vérifié", false);
    for (i, (a, b)) in [
        ("Version installée", "0.3.0"),
        ("Version du manifeste", "—"),
        ("Notes de version", "—"),
    ]
    .iter()
    .enumerate()
    {
        let yy = y + 310 + i as i32 * 38;
        c.t(x + 24, yy, a, 15.0, k.dim);
        c.m(x + 260, yy, b, 15.0, k.fg);
    }
    button(
        c,
        x + 24,
        y + 430,
        290,
        "Rechercher des mises à jour",
        true,
        None,
    );
    button(
        c,
        x + 24,
        y + 486,
        340,
        "Télécharger et vérifier la mise à jour",
        false,
        None,
    );
    card(c, x2, y + 186, h, 380);
    c.b(x2 + 24, y + 226, "Diagnostic", 20.0, k.fg);
    for (i, (a, b)) in [
        ("Plateforme", "—"),
        ("Éléments de la bibliothèque", "8"),
        (
            "Sessions ouvertes",
            if c.st.session.is_some() { "1" } else { "0" },
        ),
        ("Erreurs d'exécution", "Aucune"),
        ("Fichier de configuration", "—"),
        ("État des médias", "—"),
    ]
    .iter()
    .enumerate()
    {
        let yy = y + 270 + i as i32 * 36;
        c.t(x2 + 24, yy, a, 15.0, k.dim);
        c.m(x2 + 290, yy, b, 15.0, k.fg);
    }
    button(
        c,
        x2 + 24,
        y + 500,
        200,
        "Copier le diagnostic",
        false,
        None,
    );
}
fn home(c: &mut C) {
    match c.st.style {
        0 => a(c),
        1 => home_b(c),
        _ => cc(c),
    }
}
fn draw(c: &mut C) {
    c.fb.clear(Color::BLACK);
    c.hits.clear();
    match (c.st.page, c.st.style) {
        (0, _) => home(c),
        (1, 0) => lib_a(c),
        (1, 1) => lib_b(c),
        (1, _) => lib_c(c),
        (p, _) => {
            shell(c);
            match p {
                2 => game(c),
                3 => sessions(c),
                4 => systems(c),
                _ => settings(c),
            }
        }
    }
}
fn apply(st: &mut St, a: Act) {
    if !matches!(a, Act::Key(_)) {
        st.capture = None;
    }
    match a {
        Act::Style(s) => st.style = s,
        Act::Page(p) => st.page = p,
        Act::Game(g) => st.sel = g,
        Act::Filter(f) => {
            st.filter = f;
            st.page = 1;
            let v = visible(f);
            if !v.contains(&st.sel) {
                st.sel = v[0];
            }
        }
        Act::Tab(t) => st.tab = t,
        Act::Play => {
            st.session = Some((st.sel, false));
            st.page = 2
        }
        Act::Pause => {
            if let Some(x) = st.session.as_mut() {
                x.1 = !x.1
            }
        }
        Act::Stop | Act::Close => st.session = None,
        Act::Module => st.module = !st.module,
        Act::Key(k) => st.capture = Some(k),
        Act::Accent(n) => st.accent = n,
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let f = |b: &[u8]| FontFace::from_bytes(b).unwrap();
    let bird = decode_texture(include_bytes!("../assets/bird.png")).unwrap();
    let pref = "peaceemu-style.txt";
    let style = fs::read_to_string(pref)
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .filter(|&s: &usize| s < 3)
        .unwrap_or(1);
    let mut c = C {
        fb: Framebuffer::new(W, H, Color::BLACK)?,
        reg: f(include_bytes!("../assets/Inter-Regular.otf")),
        med: f(include_bytes!("../assets/Inter-Medium.otf")),
        bold: f(include_bytes!("../assets/Inter-Bold.otf")),
        bird,
        hits: vec![],
        st: start(style, 0),
    };
    if std::env::args().any(|a| a == "--test") {
        for s in 0..3 {
            for (p, t, ses) in [
                (0, 0, false),
                (1, 0, false),
                (2, 0, true),
                (2, 0, false),
                (3, 0, true),
                (3, 0, false),
                (4, 0, false),
                (5, 0, false),
                (5, 1, false),
                (5, 2, false),
            ] {
                c.st = St {
                    tab: t,
                    session: if ses { Some((0, false)) } else { None },
                    ..start(s, p)
                };
                draw(&mut c);
                for (_, act) in c.hits.clone() {
                    let old = c.st;
                    let mut st = old;
                    apply(&mut st, act);
                    c.st = st;
                    draw(&mut c);
                    c.st = old;
                    draw(&mut c);
                }
            }
        }
        for filt in 0..3 {
            assert!(visible(filt)
                .iter()
                .all(|&i| filt == 0 || console(i) == filt));
        }
        println!("test des clics : OK");
        return Ok(());
    }
    let mut dirty = true;
    DesktopHost::run_with_host_events_control(
        "PeaceEmu — prototype GhostEngine",
        W,
        H,
        move |out, events, _| {
            let mut input = InputState::default();
            for e in events {
                match e {
                    HostEvent::CloseRequested => return HostRunControl::Exit,
                    HostEvent::Input(i) => input = i,
                    _ => {}
                }
            }
            if input.escape_down {
                return HostRunControl::Exit;
            }
            let (ow, oh) = (out.width().max(1), out.height().max(1));
            // mise à l'échelle 16:9 avec bandes
            let k = (ow as f32 / W as f32).min(oh as f32 / H as f32);
            let (dw, dh) = (
                ((W as f32 * k) as u32).max(1),
                ((H as f32 * k) as u32).max(1),
            );
            let (dx, dy) = ((ow - dw.min(ow)) / 2, (oh - dh.min(oh)) / 2);
            if input.left_mouse_pressed {
                if let Some(p) = input.mouse_position {
                    let mx = ((p.x as f32 - dx as f32) / k) as i64;
                    let my = ((p.y as f32 - dy as f32) / k) as i64;
                    let found = c
                        .hits
                        .iter()
                        .rev()
                        .find(|(q, _)| {
                            mx >= q.x as i64
                                && my >= q.y as i64
                                && mx < (q.x + q.width) as i64
                                && my < (q.y + q.height) as i64
                        })
                        .map(|h| h.1);
                    if let Some(a) = found {
                        apply(&mut c.st, a);
                        if let Act::Style(s) = a {
                            if let Err(e) = fs::write(pref, s.to_string()) {
                                eprintln!("préférence non enregistrée : {e}");
                            }
                        }
                        dirty = true;
                    }
                }
            }
            if dirty {
                draw(&mut c);
                dirty = false;
            }
            out.clear(Color::BLACK);
            let tx = Texture::new(W, H, c.fb.pixels().to_vec()).unwrap();
            draw_texture_clipped(
                out,
                &tx,
                r(dx as i32, dy as i32, dw, dh),
                TextureFilter::Bilinear,
                Rect::new(0, 0, ow, oh),
            );
            HostRunControl::Wait
        },
    )?;
    Ok(())
}
