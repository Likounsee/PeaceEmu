use crate::backend::{Action, Backend, Page};
use crate::draw::Canvas;
use crate::{key_bindings::Key, pages, preferences};

#[test]
fn gba_bios_is_required_only_for_gba_cartridges() {
    assert!(crate::backend::requires_gba_bios("gba"));
    assert!(crate::backend::requires_gba_bios("AGB"));
    assert!(!crate::backend::requires_gba_bios("gb"));
    assert!(!crate::backend::requires_gba_bios("GBC"));
    assert!(!crate::backend::requires_gba_bios("nes"));
}

#[test]
fn real_preferences_are_read_updated_and_never_lose_paths() {
    let root = std::env::temp_dir().join(format!("peaceemu-ui-test-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let root = std::fs::canonicalize(root).unwrap();
    let config = root.join("config.conf");
    let games: Vec<_> = (0..11)
        .map(|i| {
            let p = root.join(format!("Jeu {i}.{}", if i % 3 == 0 { "gb" } else { "nes" }));
            std::fs::write(&p, b"NES\x1a0000").unwrap();
            p
        })
        .collect();
    let mut saved = games.clone();
    saved.push(root.join("absent.nes"));
    let options = preferences::PreferenceWriteOptions {
        language: "fr",
        turbo_speed: 2.0,
        turbo_mute_audio: true,
    };
    preferences::write_preferences_with_language_turbo_and_audio(
        &config,
        false,
        1.0,
        [1, 2, 3],
        options,
        &saved,
    )
    .unwrap();

    let mut app = Backend::new(Some(config.clone()));
    assert_eq!(app.games.len(), 11);
    assert_eq!(
        (app.dark, app.accent, app.turbo_speed, app.turbo_mute),
        (true, [1, 2, 3], 2.0, true)
    );
    assert_eq!(app.consoles(), ["Toutes", "NES", "Game Boy"]);
    app.apply(Action::Filter(2));
    assert!(app
        .visible()
        .iter()
        .all(|&i| app.games[i].console == "Game Boy"));
    app.apply(Action::Filter(0));

    // Plus de page Sessions : les commandes de la partie sont dans la bibliothèque.
    assert_eq!(pages::NAV.len(), 4);
    assert!(pages::NAV.iter().any(|(page, _)| *page == Page::Library));

    // tous les écrans et réglages dans l'unique disposition Console de salon
    let mut canvas = Canvas::new().unwrap();
    for (page, tab) in [
        (Page::Home, 0),
        (Page::Library, 0),
        (Page::Systems, 0),
        (Page::Settings, 0),
        (Page::Settings, 1),
        (Page::Settings, 2),
        (Page::Settings, 3),
    ] {
        app.page = page;
        app.tab = tab;
        pages::render(&mut canvas, &mut app);
        assert!(!canvas.hits.is_empty());
        shot(&canvas, &format!("{page:?}-{tab}"));
    }
    app.page = Page::Library;
    app.apply(Action::Scroll(1));
    assert_eq!(app.scroll, 1);

    // recherche à plusieurs mots
    app.search = "jeu 10".into();
    assert!(app
        .visible()
        .iter()
        .any(|&i| app.games[i].title == "Jeu 10"));
    app.search = "jeu introuvable-xyz".into();
    assert!(app.visible().is_empty());
    app.search.clear();

    // langue enregistrée dans la configuration partagée
    app.apply(Action::ToggleLanguageMenu);
    assert!(app.language_menu_open);
    app.apply(Action::SetLanguage(1));
    assert!(!app.language_menu_open);
    assert_eq!(
        preferences::load_preferences(&config)
            .unwrap()
            .unwrap()
            .language,
        "en"
    );
    for (page, tab) in [
        (Page::Library, 0),
        (Page::Settings, 0),
        (Page::Settings, 1),
        (Page::Systems, 0),
    ] {
        app.page = page;
        app.tab = tab;
        pages::render(&mut canvas, &mut app);
        shot(&canvas, &format!("en-{page:?}-{tab}"));
    }
    assert_eq!(crate::i18n::translate(true, "Bibliothèque"), "Library");
    app.apply(Action::SetLanguage(0));

    // fenêtre « Modifier le jeu » : renommer, rétablir, annuler
    app.page = Page::Library;
    app.selected = Some(games[1].clone());
    app.apply(Action::EditGame);
    assert!(app.editing && app.typing == crate::backend::Typing::Rename);
    app.edit = "Nom perso".to_owned();
    pages::render(&mut canvas, &mut app);
    shot(&canvas, "edit");
    app.apply(Action::SaveEdit);
    assert!(!app.editing && app.typing == crate::backend::Typing::None);
    assert_eq!(app.current().map(|g| g.title.as_str()), Some("Nom perso"));
    assert!(app.has_custom_name(&games[1]));
    app.apply(Action::EditGame);
    app.edit = "Autre".to_owned();
    app.apply(Action::CancelEdit);
    assert_eq!(app.current().map(|g| g.title.as_str()), Some("Nom perso"));
    app.apply(Action::EditGame);
    app.apply(Action::ResetName);
    assert!(!app.has_custom_name(&games[1]));
    app.apply(Action::CancelEdit);
    assert!(!app.editing);

    // partie en cours : commandes dans la bibliothèque, disparition à l'arrêt
    #[cfg(unix)]
    {
        app.attach_fake_session(games[1].clone());
        app.apply(Action::Session(0, "TOGGLE_TURBO"));
        assert_eq!(app.running_index(&games[1]), Some(0));
        app.selected = Some(games[1].clone());
        app.page = Page::Library;
        pages::render(&mut canvas, &mut app);
        shot(&canvas, "running");
        app.apply(Action::Session(0, "QUIT"));
        app.shutdown_one_for_test(0);
        app.tick();
        assert!(app.sessions.is_empty(), "une partie arrêtée disparaît");
        app.shutdown();
        app.sessions.clear();
    }
    app.updates.status = (
        "PeaceEmu 9.9.9 est disponible.".into(),
        "PeaceEmu 9.9.9 is available.".into(),
    );
    app.updates.prompt = true;
    pages::render(&mut canvas, &mut app);
    shot(&canvas, "prompt");
    app.apply(Action::DismissUpdate);
    assert!(!app.updates.prompt);

    // retrait immédiat, comme l'application actuelle
    let victim = app.selected.clone().unwrap();
    app.apply(Action::Remove);
    assert_eq!(app.games.len(), 10);
    assert!(victim.is_file());
    let reread = preferences::load_preferences(&config).unwrap().unwrap();
    assert_eq!(reread.paths.len(), 11);
    assert!(reread.paths.contains(&root.join("absent.nes")));
    assert!(!reread.paths.contains(&victim));
    assert_eq!((reread.accent_rgb, reread.turbo_speed), ([1, 2, 3], 2.0));

    // import : mêmes règles que l'application actuelle
    let gba = root.join("Nouveau.gba");
    let agb = root.join("Ancien.agb");
    let gbc = root.join("Couleur.gbc");
    std::fs::write(&gba, b"data").unwrap();
    std::fs::write(&agb, b"data").unwrap();
    std::fs::write(&gbc, b"data").unwrap();
    let empty = root.join("vide.nes");
    std::fs::write(&empty, b"").unwrap();
    let text = root.join("note.txt");
    std::fs::write(&text, b"x").unwrap();
    app.import_files(vec![gba, agb, gbc, empty, text]);
    assert_eq!(app.games.len(), 13);
    assert!(app.consoles().iter().any(|c| c == "Game Boy Color"));
    assert!(app.consoles().iter().any(|c| c == "Game Boy Advance"));
    assert!(app.import_warning.is_some());
    pages::render(&mut canvas, &mut app);
    shot(&canvas, "import-warning");
    assert_eq!(canvas.hits.len(), 1, "la fenêtre bloque le reste");
    app.apply(Action::DismissWarning);

    // couleur personnalisée au format hexadécimal
    app.apply(Action::HexAccent);
    app.edit = "#0A0B0C".into();
    app.keyboard(&ghostengine::InputState {
        enter_pressed: true,
        ..Default::default()
    });
    assert_eq!(
        preferences::load_preferences(&config)
            .unwrap()
            .unwrap()
            .accent_rgb,
        [10, 11, 12]
    );

    // touches : flèches, touches de fonction et modificateurs
    let press = |input: ghostengine::InputState| crate::backend::pressed_key(&input);
    assert_eq!(
        press(ghostengine::InputState {
            left_pressed: true,
            ..Default::default()
        }),
        Some(Key::ArrowLeft)
    );
    assert_eq!(
        press(ghostengine::InputState {
            enter_pressed: true,
            ..Default::default()
        }),
        Some(Key::Enter)
    );
    app.apply(Action::Capture(4));
    app.keyboard(&ghostengine::InputState {
        shift_down: true,
        ..Default::default()
    });
    app.language = "fr".into();
    assert_eq!(app.key_label(4), "Maj");
    app.keyboard(&ghostengine::InputState::default());
    app.apply(Action::Capture(0));
    app.keyboard(&ghostengine::InputState {
        shortcut_keys: vec!['b'],
        ..Default::default()
    });
    assert_eq!(app.key_label(0), "B");
    app.apply(Action::ResetKeys);
    assert_eq!(app.key_label(0), "↑");

    // turbo, confirmation de désinstallation, informations du fichier
    app.apply(Action::TurboSet(23));
    assert_eq!(
        preferences::load_preferences(&config)
            .unwrap()
            .unwrap()
            .turbo_speed,
        2.3
    );
    app.apply(Action::Uninstall);
    assert!(app.confirm_uninstall);
    pages::render(&mut canvas, &mut app);
    shot(&canvas, "uninstall");
    app.apply(Action::CancelUninstall);
    assert!(!app.confirm_uninstall && app.job_label().is_none());
    app.page = Page::Library;
    app.show_info = true;
    pages::render(&mut canvas, &mut app);
    shot(&canvas, "info");
    app.show_info = false;
    app.progress = Some((40, "download", "peaceemu-nes.zip".into()));
    app.page = Page::Systems;
    pages::render(&mut canvas, &mut app);
    shot(&canvas, "progress");
    app.progress = None;

    // jeu non NES : aucun lancement simulé
    let gb = app
        .games
        .iter()
        .position(|g| g.console == "Game Boy")
        .unwrap();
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

/// Image de contrôle facultative (variable SHOTS).
fn shot(canvas: &Canvas, name: &str) {
    if let Ok(dir) = std::env::var("SHOTS") {
        let mut out = b"P6\n1600 900\n255\n".to_vec();
        for p in canvas.fb.pixels() {
            out.extend([p.r, p.g, p.b]);
        }
        std::fs::write(std::path::Path::new(&dir).join(format!("{name}.ppm")), out).unwrap();
    }
}
