
fn told_folders(m: &Mac) -> String {
    let s = m.store.snapshot();
    let groups = s.groups.values().filter(|g| g.profile_id == default_profile());
    let groups = groups.map(|g| {
        let tabs = g.tab_ids.iter().filter_map(|id| s.tabs.get(id));
        let tabs: Vec<String> = tabs.map(|t| t.pin_home().trim_start_matches("https://").to_owned()).collect();
        let parent = g.parent_id.as_ref().and_then(|p| s.groups.get(p)).map_or("-", |p| p.name.as_str());
        format!("{}{} in {parent} {tabs:?}", if g.pinned { "" } else { "ORDINARY " }, g.name)
    });
    let groups: Vec<String> = groups.collect();
    format!("pins {:?} folders {groups:?}", pins(&s))
}

#[test]
fn second_round() {
    for turns_sync_off in [false, true] {
        for second in ["group", "row", "rename"] {
            let (macs, folder) = three_with_a_folder(false, false);
            let [a, b, c] = &macs;
            let path = pstr(folder.path());
            for name in ["New", "Newer"] {
                let on_b = pinned_tab(b, MAIL);
                edit(b, Action::ActivateTab { tab: on_b });
                if turns_sync_off { a.engine.stop(false); }
                unpin_by_hand(c);
                println!("SECOND off {turns_sync_off} {second} {name} | C removed   | {}", told_folders(c));
                settle(&[c, b]);
                wait_for_later_time(&macs);
                match (name, second) {
                    ("Newer", "row") => {
                        let tab = pinned_tab(a, MAIL);
                        edit(a, Action::RemoveFromGroups { tabs: vec![tab.clone()] });
                        edit(a, Action::SetPin { tab, pin: Some(TabPin::Row) });
                    }
                    ("Newer", "rename") => {
                        let tab = pinned_tab(a, MAIL);
                        edit(a, Action::RenameTab { tab, title: Some("Post".into()) });
                    }
                    _ => put_into(a, name),
                }
                println!("SECOND off {turns_sync_off} {second} {name} | A changed   | {}", told_folders(a));
                if turns_sync_off { a.engine.enter_phrase(&path, &b.words()).unwrap(); }
                settle(&[a, b, c]);
                settle(&[a, b, c]);
                for m in &macs {
                    println!("SECOND off {turns_sync_off} {second} {name} | {} in the end | {}", m.name, told_folders(m));
                }
                if macs.iter().any(|m| !told_folders(m).contains("mail")) { break; }
            }
        }
    }
}
