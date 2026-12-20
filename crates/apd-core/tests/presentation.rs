use apd_core::model::Model;
use apd_core::presentation::{animation_colors, animation_presentation, BatteryBadge, Scene, Status, ViewModel};
use apd_core::State;

#[test]
fn presents_lifecycle_states() {
    let mut view_model = ViewModel::default();
    let presentation = view_model.present();
    assert_eq!(presentation.status, Status::Unavailable);
    assert!(presentation.title.is_none() && !presentation.show_bind_button && presentation.animation.is_none());

    view_model.available();
    assert_eq!(view_model.present().status, Status::Disconnected);

    view_model.unbind();
    let presentation = view_model.present();
    assert_eq!(presentation.status, Status::Unbound);
    assert!(presentation.show_bind_button);

    // The scanner reports itself on every start; that alone binds nothing.
    view_model.disconnect();
    assert_eq!(view_model.present(), presentation);

    view_model.bind();
    assert_eq!(view_model.present().status, Status::Disconnected);
}

fn pro_2(left: u8, right: u8) -> State {
    let mut state = State { model: Model::AirPodsPro2, display_name: "Office AirPods".into(), ..State::default() };
    state.pods.left.battery.0 = Some(left);
    state.pods.right.battery.0 = Some(right);
    state
}

#[test]
fn presents_device_state() {
    let mut state = pro_2(80, 60);
    state.pods.left.is_charging = true;
    let mut view_model = ViewModel::default();
    view_model.update_state(state);
    let presentation = view_model.present();
    assert_eq!(presentation.title.as_deref(), Some("Office AirPods"));
    assert!(presentation.animation.is_some());
    assert!(presentation.left_battery.visible && presentation.left_battery.charging);
    assert_eq!(presentation.left_battery.value, 80);
    assert_eq!(presentation.right_battery.value, 60);
    assert_eq!(presentation.left_battery.badge, BatteryBadge::Left);
    assert_eq!(presentation.right_battery.badge, BatteryBadge::Right);
    assert!(!presentation.case_battery.visible);
}

#[test]
fn merges_matching_pod_batteries() {
    let mut state = pro_2(95, 95);
    state.case_box.battery.0 = Some(99);
    let mut view_model = ViewModel::default();
    view_model.update_state(state.clone());
    let presentation = view_model.present();
    assert!(!presentation.left_battery.visible);
    assert_eq!(presentation.right_battery.value, 95);
    assert_eq!(presentation.right_battery.badge, BatteryBadge::None);
    assert_eq!(presentation.case_battery.badge, BatteryBadge::Case);

    state.case_box.is_both_pods_in_case = true;
    state.pods.left.is_in_case = true;
    state.pods.right.is_in_case = true;
    view_model.update_state(state.clone());
    assert_eq!(view_model.present().case_battery.badge, BatteryBadge::None);
    assert_eq!(view_model.present().scene, Scene::PodsInCase);
    assert_eq!(view_model.present().lid_opened, Some(false));

    state.case_box.is_both_pods_in_case = false;
    state.pods.left.is_in_case = false;
    state.pods.right.is_in_case = false;
    state.pods.right.is_charging = true;
    view_model.update_state(state);
    let presentation = view_model.present();
    assert_eq!(presentation.left_battery.badge, BatteryBadge::Left);
    assert_eq!(presentation.right_battery.badge, BatteryBadge::Right);
}

#[test]
fn presents_scenes_from_pod_placement() {
    let mut state = pro_2(80, 60);
    state.pods.right.is_charging = true;
    state.case_box.battery.0 = Some(99);
    let mut view_model = ViewModel::default();

    state.pods.left.is_in_case = true;
    state.pods.right.is_in_case = true;
    state.case_box.is_both_pods_in_case = true;
    view_model.update_state(state.clone());
    let presentation = view_model.present();
    assert_eq!(presentation.scene, Scene::PodsInCase);
    assert!(!presentation.left_battery.visible);
    assert_eq!(presentation.right_battery.value, 60);
    assert_eq!(presentation.case_battery.badge, BatteryBadge::None);

    state.pods.right.is_in_case = false;
    state.case_box.is_both_pods_in_case = false;
    view_model.update_state(state.clone());
    let presentation = view_model.present();
    assert_eq!(presentation.scene, Scene::OnePodOut);
    assert_eq!(presentation.lid_opened, None);
    assert!(presentation.left_battery.visible && presentation.right_battery.visible);
    assert_eq!(presentation.case_battery.badge, BatteryBadge::Case);

    state.pods.left.is_in_case = false;
    view_model.update_state(state.clone());
    let presentation = view_model.present();
    assert_eq!(presentation.scene, Scene::BothPodsOut);
    assert_eq!(presentation.case_battery.value, 99);

    // The ear state does not change the scene.
    state.pods.left.is_in_ear = true;
    state.pods.right.is_in_ear = true;
    view_model.update_state(state);
    assert_eq!(view_model.present(), presentation);
}

#[test]
fn collapses_headsets_to_one_battery() {
    let mut state = State { model: Model::AirPodsMax, ..State::default() };
    state.pods.left.battery.0 = Some(70);
    state.pods.right.battery.0 = Some(70);
    let mut view_model = ViewModel::default();
    view_model.update_state(state);
    let presentation = view_model.present();
    assert_eq!(presentation.scene, Scene::Headset);
    assert!(!presentation.left_battery.visible && !presentation.case_battery.visible);
    assert_eq!(presentation.right_battery.value, 70);
    assert!(presentation.animation.unwrap().still.is_none());
}

#[test]
fn shows_the_advertised_color_render() {
    assert_eq!(animation_presentation(Model::AirPodsMax, 2).video, "animations/AirPods_Max/2.webm");
    // An unknown code falls back to the default color, which is listed first.
    assert_eq!(animation_presentation(Model::AirPodsMax, 0x63).video, "animations/AirPods_Max/16.webm");
    assert_eq!(animation_colors(Model::AirPodsMax)[0], 16);
    assert_eq!(animation_presentation(Model::AirPods5, 0).video, "animations/AirPods_4_ANC.webm");
    assert_eq!(animation_colors(Model::AirPods3), vec![0]);
}

/// Every model and color maps to assets that exist in the frontend.
#[test]
fn maps_every_model_to_existing_assets() {
    let public = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../public");
    if !public.join("animations").exists() {
        eprintln!("public/animations not generated yet, skipping");
        return;
    }
    for model in Model::ALL {
        for color in animation_colors(model) {
            let animation = animation_presentation(model, color);
            let mut files = vec![animation.video.clone(), animation.poster.clone()];
            if let Some(still) = &animation.still {
                files.extend([still.left.clone(), still.right.clone(), still.case_box.clone()]);
            }
            for file in files {
                assert!(public.join(&file).is_file(), "{model:?} color {color}: {file} missing");
            }
            assert!(animation.pods_center > 0.0 && animation.pods_center < 1.0);
        }
    }
}
