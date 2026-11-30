//! Native GhostEngine component tree for the Appearance settings page.
//!
//! This is the first production screen being moved away from egui. The
//! application controller remains the owner of persisted preferences; this
//! module only describes the native controls and stable action IDs.

use ghostengine::{
    ComponentId, ComponentTree, Insets, LayoutDirection, LayoutItem, StackLayout, UiComponent,
};

pub const DARK_MODE: ComponentId = ComponentId(1_001);
pub const LIGHT_MODE: ComponentId = ComponentId(1_002);
pub const ACCENT_INDIGO: ComponentId = ComponentId(1_010);
pub const ACCENT_BLUE: ComponentId = ComponentId(1_011);
pub const ACCENT_TEAL: ComponentId = ComponentId(1_012);
pub const ACCENT_GREEN: ComponentId = ComponentId(1_013);
pub const ACCENT_ORANGE: ComponentId = ComponentId(1_014);
pub const ACCENT_ROSE: ComponentId = ComponentId(1_015);
pub const LANGUAGE: ComponentId = ComponentId(1_020);
pub const RESET: ComponentId = ComponentId(1_030);

const ROW_HEIGHT: u32 = 42;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppearanceSelection {
    pub dark_mode: bool,
    /// Index into ACCENT_ACTIONS.
    pub accent: usize,
    /// 0 = French, 1 = English.
    pub language: usize,
}

const ACCENT_ACTIONS: [ComponentId; 6] = [
    ACCENT_INDIGO,
    ACCENT_BLUE,
    ACCENT_TEAL,
    ACCENT_GREEN,
    ACCENT_ORANGE,
    ACCENT_ROSE,
];

/// Build the real Appearance controls using GhostEngine's retained UI system.
/// The returned IDs are stable so the host can route actions to preference
/// updates without coupling the view to the application controller.
pub fn build(
    selection: AppearanceSelection,
) -> Result<ComponentTree, ghostengine::ComponentTreeError> {
    let english = selection.language == 1;
    let (page_title, theme_label, accent_label, language_label, reset_label) = if english {
        (
            "Appearance",
            "Theme",
            "Accent colour",
            "Language",
            "Restore defaults",
        )
    } else {
        (
            "Apparence",
            "Thème",
            "Couleur d’accentuation",
            "Langue",
            "Rétablir les paramètres par défaut",
        )
    };
    let accent_names = if english {
        ["Indigo", "Blue", "Teal", "Green", "Orange", "Rose"]
    } else {
        ["Indigo", "Bleu", "Sarcelle", "Vert", "Orange", "Rose"]
    };
    let mut children = vec![
        UiComponent::label(ComponentId(1_000), page_title).with_layout_item(LayoutItem::fixed(44)),
        UiComponent::label(ComponentId(1_003), theme_label)
            .with_layout_item(LayoutItem::fixed(ROW_HEIGHT)),
        UiComponent::radio_button(
            LIGHT_MODE,
            if english { "Light" } else { "Clair" },
            1,
            !selection.dark_mode,
        )
        .with_layout_item(LayoutItem::fixed(ROW_HEIGHT)),
        UiComponent::radio_button(
            DARK_MODE,
            if english { "Dark" } else { "Sombre" },
            1,
            selection.dark_mode,
        )
        .with_layout_item(LayoutItem::fixed(ROW_HEIGHT)),
        UiComponent::label(ComponentId(1_004), accent_label)
            .with_layout_item(LayoutItem::fixed(ROW_HEIGHT)),
    ];

    for (index, (id, name)) in ACCENT_ACTIONS.iter().zip(accent_names).enumerate() {
        children.push(
            UiComponent::radio_button(*id, name, 2, selection.accent == index)
                .with_layout_item(LayoutItem::fixed(ROW_HEIGHT)),
        );
    }

    children.extend([
        UiComponent::label(ComponentId(1_021), language_label)
            .with_layout_item(LayoutItem::fixed(ROW_HEIGHT)),
        UiComponent::combo_box(LANGUAGE, vec!["Français".to_owned(), "English".to_owned()])
            .with_layout_item(LayoutItem::fixed(ROW_HEIGHT)),
        UiComponent::button(RESET, reset_label).with_layout_item(LayoutItem::fixed(ROW_HEIGHT)),
    ]);

    let mut tree = ComponentTree::try_new(vec![UiComponent::panel(
        ComponentId(10_000),
        StackLayout::new(LayoutDirection::Vertical)
            .with_padding(Insets::all(24))
            .with_gap(8),
    )
    .with_layout_item(LayoutItem::flexible())
    .with_children(children)])?;
    // GhostEngine combo boxes start without a committed selection. Restore the
    // persisted language so the control reflects the application's real state.
    tree.set_combo_box_selected(LANGUAGE, Some(selection.language.min(1)));
    Ok(tree)
}

/// Apply a stable control activation to the current appearance preferences.
/// Returns `None` for controls owned by another page or for unknown IDs.
pub fn apply_activation(
    selection: AppearanceSelection,
    activated: ComponentId,
) -> Option<AppearanceSelection> {
    let mut next = selection;
    match activated {
        DARK_MODE => next.dark_mode = true,
        LIGHT_MODE => next.dark_mode = false,
        ACCENT_INDIGO => next.accent = 0,
        ACCENT_BLUE => next.accent = 1,
        ACCENT_TEAL => next.accent = 2,
        ACCENT_GREEN => next.accent = 3,
        ACCENT_ORANGE => next.accent = 4,
        ACCENT_ROSE => next.accent = 5,
        RESET => {
            next.dark_mode = true;
            // Match the existing application's DEFAULT_ACCENT (Indigo).
            // Resetting appearance must not silently change the UI language.
            next.accent = 0;
        }
        _ => return None,
    }
    Some(next)
}

/// Reads the native language selector after GhostEngine processes its input.
pub fn selected_language(tree: &ComponentTree) -> Option<usize> {
    tree.combo_box_selected(LANGUAGE)
        .filter(|index| *index <= 1)
}

/// Copies a validated native language selection into the preference state.
/// Invalid or absent combo-box values leave the existing language unchanged.
pub fn apply_language_selection(
    selection: AppearanceSelection,
    language: Option<usize>,
) -> AppearanceSelection {
    let Some(language) = language.filter(|index| *index <= 1) else {
        return selection;
    };
    AppearanceSelection {
        language,
        ..selection
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearance_tree_contains_every_preference_control() {
        let tree = build(AppearanceSelection {
            dark_mode: true,
            accent: 2,
            language: 0,
        })
        .expect("appearance component IDs must be unique");

        for id in [
            DARK_MODE,
            LIGHT_MODE,
            ACCENT_INDIGO,
            ACCENT_BLUE,
            ACCENT_TEAL,
            ACCENT_GREEN,
            ACCENT_ORANGE,
            ACCENT_ROSE,
            LANGUAGE,
            RESET,
        ] {
            assert!(
                tree.find(id).is_some(),
                "missing appearance control: {}",
                id.0
            );
        }
    }

    #[test]
    fn appearance_actions_update_only_their_own_preference() {
        let initial = AppearanceSelection {
            dark_mode: true,
            accent: 2,
            language: 1,
        };
        assert_eq!(
            apply_activation(initial, LIGHT_MODE),
            Some(AppearanceSelection {
                dark_mode: false,
                ..initial
            })
        );
        assert_eq!(
            apply_activation(initial, ACCENT_ROSE),
            Some(AppearanceSelection {
                accent: 5,
                ..initial
            })
        );
        assert_eq!(apply_activation(initial, ComponentId(99_999)), None);
    }

    #[test]
    fn every_accent_action_selects_the_matching_radio_option() {
        let initial = AppearanceSelection {
            dark_mode: true,
            accent: 0,
            language: 0,
        };

        for (expected_index, action) in ACCENT_ACTIONS.iter().enumerate() {
            let updated = apply_activation(initial, *action)
                .expect("every accent control must be handled");
            assert_eq!(updated.accent, expected_index);

            let tree = build(updated).expect("appearance tree must remain valid");
            for (index, candidate) in ACCENT_ACTIONS.iter().enumerate() {
                assert_eq!(
                    matches!(
                        tree.find(*candidate).map(|component| component.kind()),
                        Some(ghostengine::ComponentKind::RadioButton { selected: true, .. })
                    ),
                    index == expected_index,
                    "accent radio selection mismatch for index {expected_index}"
                );
            }
        }
    }

    #[test]
    fn reset_restores_the_application_defaults() {
        let initial = AppearanceSelection {
            dark_mode: false,
            accent: 5,
            language: 1,
        };
        assert_eq!(
            apply_activation(initial, RESET),
            Some(AppearanceSelection {
                dark_mode: true,
                accent: 0,
                language: 1,
            })
        );
    }

    #[test]
    fn appearance_selection_is_reflected_in_radio_controls() {
        let tree = build(AppearanceSelection {
            dark_mode: true,
            accent: 4,
            language: 1,
        })
        .expect("appearance component IDs must be unique");

        assert!(matches!(
            tree.find(DARK_MODE).map(|component| component.kind()),
            Some(ghostengine::ComponentKind::RadioButton { selected: true, .. })
        ));
        assert!(matches!(
            tree.find(ACCENT_ORANGE).map(|component| component.kind()),
            Some(ghostengine::ComponentKind::RadioButton { selected: true, .. })
        ));
        assert_eq!(selected_language(&tree), Some(1));
    }

    #[test]
    fn language_selection_updates_only_for_supported_values() {
        let initial = AppearanceSelection {
            dark_mode: false,
            accent: 4,
            language: 0,
        };
        assert_eq!(
            apply_language_selection(initial, Some(1)),
            AppearanceSelection {
                language: 1,
                ..initial
            }
        );
        assert_eq!(apply_language_selection(initial, Some(2)), initial);
        assert_eq!(apply_language_selection(initial, None), initial);
    }

    #[test]
    fn language_selector_restores_and_reads_persisted_value() {
        let mut tree = build(AppearanceSelection {
            dark_mode: false,
            accent: 0,
            language: 0,
        })
        .expect("appearance component IDs must be unique");
        assert_eq!(selected_language(&tree), Some(0));
        assert!(tree.set_combo_box_selected(LANGUAGE, Some(1)));
        assert_eq!(selected_language(&tree), Some(1));
        assert!(!tree.set_combo_box_selected(LANGUAGE, Some(2)));
        assert_eq!(selected_language(&tree), Some(1));
    }
}
