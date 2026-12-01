// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Clovercut contributors
use slint::{Model, ModelRc, SharedString, VecModel};
slint::include_modules!();
mod ui {
    pub use super::{
        CaptionsSheetData, ChainChoiceData, ExportData, RelinkData, SettingsData, StartData,
        TransitionChoiceData,
    };
}
include!("publish_helpers.rs");
fn main() {
    i_slint_backend_testing::init_no_event_loop();
    let choice = |label: &str, current| TransitionChoiceData {
        options: ModelRc::new(VecModel::from(vec![SharedString::from(label)])),
        values: ModelRc::new(VecModel::from(vec![1.0])),
        current,
        ..Default::default()
    };
    let model = VecModel::from(vec![choice("Soft", 0)]);
    let held = model.row_data(0).unwrap().options;
    sync_with(&model, vec![choice("Soft", 0)], same_transition_choice);
    assert!(
        held == model.row_data(0).unwrap().options,
        "equal nested rows retain model identity"
    );
    sync_with(&model, vec![choice("Hard", 0)], same_transition_choice);
    assert_eq!(
        model.row_data(0).unwrap().options.row_data(0).unwrap(),
        "Hard"
    );
    sync_with(&model, vec![choice("Hard", 1)], same_transition_choice);
    assert_eq!(
        model.row_data(0).unwrap().current,
        1,
        "non-model fields still update"
    );
    let chain = |label: &str| ChainChoiceData {
        options: ModelRc::new(VecModel::from(vec![SharedString::from(label)])),
        values: ModelRc::new(VecModel::from(vec![1.0])),
        ..Default::default()
    };
    let chain_model = VecModel::from(vec![chain("Matte")]);
    let held = chain_model.row_data(0).unwrap().options;
    sync_with(&chain_model, vec![chain("Matte")], same_chain_choice);
    assert!(held == chain_model.row_data(0).unwrap().options);
    sync_with(&chain_model, vec![chain("Result")], same_chain_choice);
    assert_eq!(
        chain_model
            .row_data(0)
            .unwrap()
            .options
            .row_data(0)
            .unwrap(),
        "Result"
    );
    let exporting = |codec| ExportData {
        codec,
        rates: ModelRc::new(VecModel::from(vec![SharedString::from("30 fps")])),
        ..Default::default()
    };
    let changes = std::cell::Cell::new(0);
    set_changed(exporting(0), exporting(0), same_export, |_| {
        changes.set(changes.get() + 1)
    });
    assert_eq!(
        changes.get(),
        0,
        "equal dialog data does not reset the form"
    );
    set_changed(exporting(0), exporting(1), same_export, |_| {
        changes.set(changes.get() + 1)
    });
    assert_eq!(changes.get(), 1, "real dialog edits are published");
    editor_controls();
    println!(
        "actual publish helpers: unchanged nested models/dialogs retained; real option/current/codec changes published"
    );
}

fn editor_controls() {
    use slint::ComponentHandle;
    use slint::platform::{PointerEventButton, WindowEvent};
    let app = EditorControlsProbe::new().unwrap();
    let mut selected = SelectedClipData {
        present: true,
        kind: ClipKind::Video,
        name: "Clip".into(),
        ..Default::default()
    };
    app.set_selected(selected.clone());
    app.show().unwrap();
    let enhance =
        i_slint_backend_testing::ElementHandle::find_by_accessible_label(&app, "common.enhance")
            .next()
            .expect("the real inspector's Enhance tab");
    let at = enhance.absolute_position();
    let size = enhance.size();
    let position = slint::LogicalPosition::new(at.x + size.width / 2.0, at.y + size.height / 2.0);
    app.window()
        .dispatch_event(WindowEvent::PointerMoved { position });
    app.window().dispatch_event(WindowEvent::PointerPressed {
        position,
        button: PointerEventButton::Left,
    });
    for frame in 0..60 {
        selected.name = format!("Clip at frame {frame}").into();
        app.set_selected(selected.clone());
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(16));
    }
    app.window().dispatch_event(WindowEvent::PointerReleased {
        position,
        button: PointerEventButton::Left,
    });
    assert!(
        i_slint_backend_testing::ElementHandle::find_by_element_type_name(&app, "EnhancePanel")
            .next()
            .is_some(),
        "playback publication between press and release must not eat the tab click"
    );
    app.set_menu_items(ModelRc::new(VecModel::from(vec![MenuItemData {
        id: "test".into(),
        label: "Test".into(),
        enabled: true,
        ..Default::default()
    }])));
    app.set_menu_token(1);
    i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(1));
    assert!(app.get_menu_open(), "the popup reports its open state");
    app.window().dispatch_event(WindowEvent::KeyPressed {
        text: slint::platform::Key::Escape.into(),
    });
    app.window().dispatch_event(WindowEvent::KeyReleased {
        text: slint::platform::Key::Escape.into(),
    });
    i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(1));
    assert!(
        !app.get_menu_open(),
        "Escape must clear the state driving the menu highlight"
    );
    app.hide().unwrap();
    println!("Inspector press/playback/release and menu dismissal passed");
}
