
fn by_window(m: &Mac) -> String {
    let s = m.store.snapshot();
    let members = pinned_group_members(&s.groups);
    let mut out = Vec::new();
    for w in s.windows.values() {
        let here = w.tab_ids.iter().filter_map(|id| s.tabs.get(id));
        let here = here.filter(|t| t.url == MAIL || t.url == CHANGED || t.pin_home() == MAIL);
        let here = here.map(|t| {
            let pin = if t.pin.is_some() || members.contains(&t.id) { "PIN " } else { "" };
            let page = if t.url == CHANGED { "changed" } else { "mail" };
            let live = if t.page.has_page() { " live" } else if t.page.is_asleep() { " asleep" } else { "" };
            format!("{pin}{page}{live} id={} key={}", t.id, t.pin_key())
        });
        out.push(format!("[{}]", here.collect::<Vec<_>>().join(", ")));
    }
    out.join(" | ")
}

#[test]
fn probe_twice() {
    for both_had_it in [false, true] {
        for windows in ["one", "own", "shared"] {
            for state in ["one live", "all live", "asleep", "changed"] {
                if windows == "one" && state == "all live" {
                    continue;
                }
                let folder = tmp();
                let macs = [mac("pc-a"), mac("pc-b"), mac("pc-c")];
                let [a, b, c] = &macs;
                pin_and_folder(a);
                if both_had_it {
                    pin_and_folder(b);
                } else {
                    open_win(&b.store, &default_profile(), Some(OTHER));
                }
                if windows != "one" {
                    open_win(&b.store, &default_profile(), Some(OTHER));
                }
                if windows == "shared" {
                    let patch = SettingsPatch::new().set("shareTabsAcrossWindows", true);
                    edit(b, Action::UpdateSettings { patch, from_sync: false });
                }
                open_win(&c.store, &default_profile(), Some(OTHER));
                let path = pstr(folder.path());
                a.engine.turn_on(&path).unwrap();
                a.cycles(2);
                for m in [b, c] {
                    m.engine.enter_phrase(&path, &a.words()).unwrap();
                    settle(&[m, a]);
                }
                settle(&[a, b, c]);
                let name = format!("both {both_had_it} | {windows} | {state}");
                println!("TWICE {name} || pinned   {}", by_window(b));
                let s = b.store.snapshot();
                let in_order = s.windows.values().flat_map(|w| w.tab_ids.iter());
                let mails = in_order.filter(|id| s.tabs.get(*id).is_some_and(|t| t.pin_home() == MAIL));
                let mails: Vec<TabId> = mails.cloned().collect();
                let n = if state == "all live" { mails.len() } else { 1 };
                for tab in mails.into_iter().take(n) {
                    edit(b, Action::ActivateTab { tab });
                }
                a.engine.stop(false);
                unpin_by_hand(c);
                settle(&[c, b]);
                println!("TWICE {name} || removed  {}", by_window(b));
                println!("TWICE {name} || noted    {}", noted(b));
                let s = b.store.snapshot();
                let left = s.tabs.values().find(|t| t.url == MAIL).map(|t| t.id.clone());
                if let Some(left) = left {
                    match state {
                        "changed" => go_on(b, &left, CHANGED, true),
                        "asleep" => go_on(b, &left, MAIL, false),
                        _ => {}
                    }
                }
                settle(&[b, c]);
                println!("TWICE {name} || before   {}", by_window(b));
                wait_for_later_time(&macs);
                put_into(a, "New");
                a.engine.enter_phrase(&path, &c.words()).unwrap();
                settle(&[a, b, c]);
                b.cycles(3);
                println!("TWICE {name} || returned {}", by_window(b));
                println!("TWICE {name} || others   {} || {}", by_window(a), by_window(c));
            }
        }
    }
}
