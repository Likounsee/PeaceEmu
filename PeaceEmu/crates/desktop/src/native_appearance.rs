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
pub fn build(selection: AppearanceSelection) -> Result<ComponentTree, ghostengine::ComponentTreeError> {
    let accent_names = ["Indigo", "Blue", "Teal", "Green", "Orange", "Rose"];
    let mut children = vec![
        UiComponent::label(ComponentId(1_000), "Apparence")
            .with_layout_item(LayoutItem::fixed(44)),
        UiComponent::label(ComponentId(1_003), "Thème")
            .with_layout_item(LayoutItem::fixed(ROW_HEIGHT)),
        UiComponent::radio_button(
            LIGHT_MODE,
            "Clair",
            1,
            !selection.dark_mode,
        )
        .with_layout_item(LayoutItem::fixed(ROW_HEIGHT)),
        UiComponent::radio_button(
            DARK_MODE,
            "Sombre",
            1,
            selection.dark_mode,
        )
        .with_layout_item(LayoutItem::fixed(ROW_HEIGHT)),
        UiComponent::label(ComponentId(1_004), "Couleur d’accentuation")
            .with_layout_item(LayoutItem::fixed(ROW_HEIGHT)),
    ];

    for (index, (id, name)) in ACCENT_ACTIONS.iter().zip(accent_names).enumerate() {
        children.push(
            UiComponent::radio_button(*id, name, 2, selection.accent == index)
                .with_layout_item(LayoutItem::fixed(ROW_HEIGHT)),
        );
    }

    children.extend([
        UiComponent::label(ComponentId(1_021), "Langue")
            .with_layout_item(LayoutItem::fixed(ROW_HEIGHT)),
        UiComponent::combo_box(
            LANGUAGE,
            vec!["Français".to_owned(), "English".to_owned()],
        )
        .with_layout_item(LayoutItem::fixed(ROW_HEIGHT)),
        UiComponent::button(RESET, "Rétablir les paramètres par défaut")
            .with_layout_item(LayoutItem::fixed(ROW_HEIGHT)),
    ]);

    ComponentTree::try_new(vec![
        UiComponent::panel(
            ComponentId(1_000_0),
            StackLayout::new(LayoutDirection::Vertical)
                .with_padding(Insets::all(24))
                .with_gap(8),
        )
        .with_layout_item(LayoutItem::flexible())
        .with_children(children),
    ])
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
            assert!(tree.find(id).is_some(), "missing appearance control: {}", id.0);
        }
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
    }
}
