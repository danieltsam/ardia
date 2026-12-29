use ardia_state::TabId;
use ardia_state::actions::{Action, PageUpdate};
use ardia_state::model::{Orientation, TabPin};
use ardia_state::settings::SettingsPatch;
use serde_json::json;

use crate::common::Harness;

fn harness() -> Harness {
    let h = Harness::new("moves");
    h.settings(SettingsPatch::new().set("cliControl", true));
    h
}

fn move_top(h: &Harness, tab: &TabId, pin: Option<TabPin>) {
    let answer = h
        .app
        .answer_control(
            "apply",
            &json!({
                "ops": [{"op": "tab.move", "tabs": [tab.as_str()], "group": null}]
            }),
        )
        .expect("apply answers");
    h.pump();
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(answer["applied"], 1, "{answer}");
    assert_eq!(answer["results"][0]["tabs"], json!([tab.as_str()]));
    let state = h.state();
    assert!(state.group_of(tab.as_str()).is_none());
    assert_eq!(state.tabs[tab].pin, pin);
}

fn out_of_group(pinned: bool, nested: bool) {
    let h = harness();
    let window = h.window();
    let moving = h.open(&window, "https://moving.example/");
    let kept = h.open(&window, "https://kept.example/");
    let next = h.open(&window, "https://next.example/");
    let group = |tabs| {
        h.act(Action::GroupTabs {
            tabs,
            name: String::new(),
            pinned,
        })
        .group
        .expect("group")
    };
    group(vec![moving.clone(), kept.clone()]);
    if nested {
        group(vec![moving.clone()]);
    }
    group(vec![next.clone()]);
    let order = || {
        let state = h.state();
        state.windows[&window]
            .tab_ids
            .iter()
            .filter(|id| [&moving, &kept, &next].contains(id))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(order(), [moving.clone(), kept.clone(), next.clone()]);
    move_top(&h, &moving, pinned.then_some(TabPin::Row));
    assert_eq!(order(), [kept, moving, next]);
}

#[test]
fn top_between_pinned_groups_becomes_a_row() {
    out_of_group(true, false);
}

#[test]
fn top_leaves_every_pinned_group() {
    out_of_group(true, true);
}

#[test]
fn top_leaves_every_unpinned_group() {
    out_of_group(false, false);
    out_of_group(false, true);
}

#[test]
fn top_preserves_top_level_sections() {
    let h = harness();
    for pin in [None, Some(TabPin::Row), Some(TabPin::TILE)] {
        let tab = h.open(&h.window(), "https://top.example/");
        h.act(Action::SetPin {
            tab: tab.clone(),
            pin: pin.clone(),
        });
        move_top(&h, &tab, pin);
    }
}

#[test]
fn after_the_last_tab_moves_the_whole_selection_to_the_end_in_order() {
    let h = harness();
    let window = h.window();
    let a = h.open(&window, "https://a.example/");
    let b = h.open(&window, "https://b.example/");
    let last = h.open(&window, "https://last.example/");
    let answer = h.app.answer_control("apply", &json!({
        "ops": [{"op": "tab.move", "tabs": [b.as_str(), a.as_str()], "after": last.as_str()}]
    })).expect("apply answers");
    h.pump();
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(answer["applied"], 1, "{answer}");
    assert!(h.state().windows[&window].tab_ids.ends_with(&[last, b, a]));
}

#[test]
fn a_pin_the_command_moves_into_a_folder_keeps_its_own_address() {
    const HOME: &str = "https://docs.example/";
    const AWAY: &str = "https://docs.example/chapter-2";
    let mut lost = Vec::new();
    let cases = ["row", "tile", "folder", "nested", "split"]
        .into_iter()
        .flat_map(|from| {
            ["tab.move", "group.create", "group.create inside"]
                .into_iter()
                .flat_map(move |op| [false, true].map(|elsewhere| (from, op, elsewhere)))
        });
    for (from, op, elsewhere) in cases {
        let refused = match from {
            "tile" => op != "tab.move" || elsewhere,
            "nested" => op == "group.create" && !elsewhere,
            "split" => elsewhere,
            _ => false,
        };
        if refused {
            continue;
        }
        let h = harness();
        let window = h.window();
        let page = h.open(&window, HOME);
        let partner = h.open(&window, "https://partner.example/");
        let mate = h.open(&window, "https://mate.example/");
        let profile = if elsewhere {
            h.act(Action::CreateProfile {
                name: "Work".into(),
                color: None,
                icon: None,
            })
            .profile
            .expect("a profile")
        } else {
            h.profile()
        };
        let opened = h
            .app
            .answer_control(
                "apply",
                &json!({ "ops": [{
                    "op": "open",
                    "urls": ["https://other.example/"],
                    "window": window.as_str(),
                    "profile": profile.as_str(),
                }] }),
            )
            .expect("apply answers");
        h.pump();
        assert_eq!(opened["ok"], true, "{opened}");
        let other = TabId::new(opened["results"][0]["tabs"][0].as_str().expect("a tab"));
        let folder = |tabs| {
            h.act(Action::GroupTabs {
                tabs,
                name: String::new(),
                pinned: true,
            })
            .group
            .expect("a folder")
        };
        let group = folder(vec![other]);
        match from {
            "row" | "tile" => {
                h.act(Action::SetPin {
                    tab: page.clone(),
                    pin: Some(if from == "row" {
                        TabPin::Row
                    } else {
                        TabPin::TILE
                    }),
                });
            }
            "split" => {
                folder(vec![page.clone(), partner.clone(), mate]);
                h.act(Action::SplitTabs {
                    tabs: vec![page.clone(), partner.clone()],
                    orientation: Orientation::Horizontal,
                });
            }
            _ => {
                folder(vec![page.clone(), mate]);
                if from == "nested" {
                    folder(vec![page.clone()]);
                }
            }
        }
        h.act(Action::UpdatePage {
            tab: page.clone(),
            update: PageUpdate {
                url: Some(AWAY.into()),
                ..PageUpdate::default()
            },
        });
        assert_eq!(h.state().tabs[&page].pinned_url.as_deref(), Some(HOME));
        let tabs = json!([page.as_str()]);
        let step = match op {
            "tab.move" => json!({"op": "tab.move", "tabs": tabs, "group": group.as_str()}),
            "group.create" => json!({
                "op": "group.create",
                "tabs": tabs,
                "pinned": true,
                "profile": profile.as_str(),
            }),
            _ => json!({"op": "group.create", "tabs": tabs, "parent": group.as_str()}),
        };
        let answer = h
            .app
            .answer_control("apply", &json!({ "ops": [step] }))
            .expect("apply answers");
        h.pump();
        assert_eq!(answer["ok"], true, "{from} {op}: {answer}");
        let state = h.state();
        let page = TabId::new(answer["results"][0]["tabs"][0].as_str().expect("a tab"));
        assert_eq!(state.tabs[&page].profile_id, profile, "{from} {op}");
        let home = state.group_of(page.as_str()).expect("in a folder");
        assert!(home.pinned, "{from} {op}");
        if op == "group.create" {
            assert!(home.parent_id.is_none(), "{from} {op}");
            let mut moved = vec![page.clone()];
            moved.extend((from == "split").then_some(partner));
            assert_eq!(home.tab_ids, moved, "{from} {op}");
            let order: Vec<&TabId> = state.windows[&window]
                .tab_ids
                .iter()
                .filter(|t| state.tabs[*t].profile_id == profile)
                .filter(|t| state.in_pinned_container(t.as_str()))
                .collect();
            assert!(
                order.ends_with(&moved.iter().collect::<Vec<_>>()),
                "{from} {op}: {order:?}"
            );
        }
        if state.tabs[&page].pinned_url.as_deref() != Some(HOME) {
            lost.push(format!(
                "{from} {op} {elsewhere}: {:?}",
                state.tabs[&page].pinned_url
            ));
        }
    }
    assert!(lost.is_empty(), "{lost:#?}");
}

#[test]
fn a_pane_moved_to_another_profiles_folder_leaves_its_partner_in_place() {
    const HOME: &str = "https://docs.example/";
    const AWAY: &str = "https://docs.example/chapter-2";
    let h = harness();
    let window = h.window();
    let [page, partner, mate] =
        [HOME, "https://partner.example/", "https://mate.example/"].map(|url| h.open(&window, url));
    let work = h
        .act(Action::CreateProfile {
            name: "Work".into(),
            color: None,
            icon: None,
        })
        .profile
        .expect("a profile");
    let apply = |op: serde_json::Value| {
        let answer = h
            .app
            .answer_control("apply", &json!({ "ops": [op] }))
            .expect("apply answers");
        h.pump();
        assert_eq!(answer["ok"], true, "{answer}");
        answer
    };
    let opened = apply(json!({
        "op": "open",
        "urls": ["https://other.example/"],
        "window": window.as_str(),
        "profile": work.as_str(),
    }));
    let other = TabId::new(opened["results"][0]["tabs"][0].as_str().expect("a tab"));
    let folder = |tabs| {
        h.act(Action::GroupTabs {
            tabs,
            name: String::new(),
            pinned: true,
        })
        .group
        .expect("a folder")
    };
    let to = folder(vec![other]);
    let from = folder(vec![page.clone(), partner.clone(), mate.clone()]);
    h.act(Action::SplitTabs {
        tabs: vec![page.clone(), partner.clone()],
        orientation: Orientation::Horizontal,
    });
    h.act(Action::UpdatePage {
        tab: page.clone(),
        update: PageUpdate {
            url: Some(AWAY.into()),
            ..PageUpdate::default()
        },
    });
    apply(json!({"op": "tab.move", "tabs": [page.as_str()], "group": to.as_str()}));
    let state = h.state();
    assert_eq!(state.tabs[&page].profile_id, work);
    assert_eq!(state.tabs[&page].pinned_url.as_deref(), Some(HOME));
    assert!(state.groups[&to].tab_ids.contains(&page));
    assert_eq!(state.groups[&from].tab_ids, [partner.clone(), mate]);
    assert_eq!(state.tabs[&partner].pin, None);
}
