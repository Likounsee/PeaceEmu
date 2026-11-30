use crate::backend::{Action, Backend, Page};
use crate::draw::Canvas;
use crate::{pages, preferences};

#[test]
fn real_preferences_are_read_updated_and_never_lose_paths() {
    let root = std::env::temp_dir().join(format!("peaceemu-ui-test-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let root = std::fs::canonicalize(root).unwrap();
    let config = root.join("config.conf");
    let games: Vec<_> = (0..11).map(|i| {
        let p = root.join(format!("Jeu {i}.{}", if i % 3 == 0 { "gb" } else { "nes" }));
        std::fs::write(&p, b"NES\x1a0000").unwrap();
        p
    }).collect();
    let mut saved = games.clone();
    saved.push(root.join("absent.nes"));
    let options = preferences::PreferenceWriteOptions { language: "fr", turbo_speed: 2.0, turbo_mute_audio: true };
    preferences::write_preferences_with_language_turbo_and_audio(&config, false, 1.0, [1, 2, 3], options, &saved).unwrap();

    let mut app = Backend::new(Some(config.clone()));
    assert_eq!(app.games.len(), 11);
    assert_eq!((app.dark, app.accent, app.turbo_speed, app.turbo_mute), (false, [1, 2, 3], 2.0, true));
    assert_eq!(app.consoles(), ["Toutes", "Game Boy", "NES"]);
    app.apply(Action::Filter(1));
    assert!(app.visible().iter().all(|&i| app.games[i].console == "Game Boy"));
    app.apply(Action::Filter(0));

    // tous les écrans, tous les styles, avec et sans défilement
    let mut canvas = Canvas::new().unwrap();
    for style in 0..3 {
        app.style = style;
        for (page, tab) in [(Page::Home, 0), (Page::Library, 0), (Page::Game, 0), (Page::Sessions, 0), (Page::Systems, 0), (Page::Settings, 0), (Page::Settings, 1), (Page::Settings, 2)] {
            app.page = page;
            app.tab = tab;
            pages::render(&mut canvas, &mut app);
            assert!(!canvas.hits.is_empty());
            if let Ok(dir) = std::env::var("SHOTS") {
                let mut out = b"P6\n1600 900\n255\n".to_vec();
                for p in canvas.fb.pixels() { out.extend([p.r, p.g, p.b]); }
                std::fs::write(format!("{dir}/{style}-{page:?}-{tab}.ppm"), out).unwrap();
            }
        }
    }
    app.page = Page::Library;
    app.apply(Action::Scroll(1));
    assert_eq!(app.scroll, 1);

    // retrait en deux clics ; le chemin absent et le fichier du jeu sont conservés
    let victim = app.selected.clone().unwrap();
    app.apply(Action::Remove);
    assert_eq!(app.games.len(), 11);
    app.apply(Action::Remove);
    assert_eq!(app.games.len(), 10);
    assert!(victim.is_file());
    let reread = preferences::load_preferences(&config).unwrap().unwrap();
    assert_eq!(reread.paths.len(), 11);
    assert!(reread.paths.contains(&root.join("absent.nes")));
    assert!(!reread.paths.contains(&victim));
    assert_eq!((reread.accent_rgb, reread.turbo_speed), ([1, 2, 3], 2.0));

    // jeu non NES : aucun lancement simulé
    let gb = app.games.iter().position(|g| g.console == "Game Boy").unwrap();
    app.apply(Action::Select(gb));
    app.apply(Action::Play);
    assert!(app.sessions.is_empty());

    // une configuration illisible n'est jamais écrasée
    let broken = root.join("broken").join("config.conf");
    std::fs::create_dir_all(broken.parent().unwrap()).unwrap();
    std::fs::write(&broken, [0xff, 0xfe, 0x00]).unwrap();
    let mut app = Backend::new(Some(broken.clone()));
    app.apply(Action::Accent(1));
    assert_eq!(std::fs::read(&broken).unwrap(), [0xff, 0xfe, 0x00]);
    std::fs::remove_dir_all(root).unwrap();
}
