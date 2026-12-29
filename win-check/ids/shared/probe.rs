
fn all_of(m: &Mac) -> String {
    let s = m.store.snapshot();
    let members = pinned_group_members(&s.groups);
    let mut found = Vec::new();
    for w in s.windows.values() {
        let mut here: Vec<String> = Vec::new();
        for t in w.tab_ids.iter().filter_map(|id| s.tabs.get(id)) {
            let page = t.url.trim_start_matches("https://").trim_end_matches(".example/").to_owned();
            if ["mail", "changed", "third"].contains(&page.as_str()) {
                let kind = if t.pin.is_some() || members.contains(&t.id) { "PIN " } else { "" };
                here.push(format!("{kind}{page}"));
            }
        }
        here.sort();
        found.push(here.join("+"));
    }
    found.join(" | ")
}

fn go(m: &Mac, tab: &TabId, url: &str, asleep: bool) {
    edit(m, Action::ActivateTab { tab: tab.clone() });
    let update = PageUpdate { url: Some(url.into()), ..PageUpdate::default() };
    edit(m, Action::UpdatePage { tab: tab.clone(), update });
    if asleep {
        let window = m.store.snapshot().tabs[tab].window_id.clone();
        open(m, &window, OTHER);
        edit(m, Action::SleepTabs { tabs: vec![tab.clone()] });
    }
}

#[test]
fn probe_shared() {
    const THIRD: &str = "https://third.example/";
    for scene in ["pin returns", "pin returns, C on a third page", "pin returns twice", "B pins it on the other page", "B pins it on the same page"] {
        for both_had_it in [false, true] {
            for asleep in [false, true] {
                for windows in [1, 2] {
                    let folder = tmp();
                    let macs = [mac("pc-a"), mac("pc-b"), mac("pc-c")];
                    let [a, b, c] = &macs;
                    pin_and_folder(a);
                    if both_had_it { pin_and_folder(b) } else { open_win(&b.store, &default_profile(), Some(OTHER)); }
                    if windows == 2 {
                        open_win(&b.store, &default_profile(), Some(OTHER));
                        edit(b, Action::UpdateSettings { patch: SettingsPatch::new().set("shareTabsAcrossWindows", true), from_sync: false });
                    }
                    open_win(&c.store, &default_profile(), Some(OTHER));
                    let path = pstr(folder.path());
                    a.engine.turn_on(&path).unwrap();
                    a.cycles(2);
                    for m in [b, c] { m.engine.enter_phrase(&path, &a.words()).unwrap(); settle(&[m, a]); }
                    let patch = ProfilePatch { sync_tabs: Some(true), ..ProfilePatch::default() };
                    edit(a, Action::UpdateProfile { profile: default_profile(), patch });
                    settle(&[a, b, c]); settle(&[a, b, c]);
                    let left = [a, b, c].map(|m| { let tab = pinned_tab(m, MAIL); edit(m, Action::ActivateTab { tab: tab.clone() }); tab });
                    let returns = scene.starts_with("pin returns");
                    if returns { a.engine.stop(false); }
                    edit(c, Action::SetPin { tab: left[2].clone(), pin: None });
                    settle(&[c, b]);
                    if !returns { settle(&[a, b, c]); }
                    let start = [a, b, c].map(all_of);
                    if scene.contains("third") { go(c, &left[2], THIRD, asleep); }
                    if scene != "B pins it on the same page" { go(b, &left[1], CHANGED, asleep); }
                    if returns {
                        settle(&[b, c]);
                        for round in 0..if scene.contains("twice") { 2 } else { 1 } {
                            if round == 1 {
                                a.engine.stop(false);
                                let tab = pinned_tab(c, MAIL);
                                edit(c, Action::ActivateTab { tab: tab.clone() });
                                let _ = tab; unpin_by_hand(c);
                                settle(&[c, b]);
                            }
                            while a.engine.edit_clock.lock().last() <= c.engine.edit_clock.lock().last() { a.engine.edit_clock.lock().tick(); }
                            let tabs = vec![pinned_tab(a, MAIL)];
                            let name = format!("New {round}");
                            edit(a, Action::GroupTabs { tabs, name, pinned: true });
                            a.engine.enter_phrase(&path, &c.words()).unwrap();
                            settle(&[a, b, c]); settle(&[a, b, c]);
                        }
                    } else {
                        edit(b, Action::SetPin { tab: left[1].clone(), pin: Some(TabPin::Row) });
                        settle(&[b, a, c]); settle(&[b, a, c]);
                    }
                    let end = [a, b, c].map(all_of);
                    println!("SHARE {scene} | both had it {both_had_it} | asleep {asleep} | windows {windows} || start {start:?} || END {end:?}");
                }
            }
        }
    }
}
