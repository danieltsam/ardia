
fn seen(m: &Mac) -> String {
    let s = m.store.snapshot();
    let members = pinned_group_members(&s.groups);
    let mut out = Vec::new();
    for w in s.windows.values() {
        let here = w.tab_ids.iter().filter_map(|id| s.tabs.get(id));
        let here = here.filter(|t| t.url != OTHER && t.url != DOCS && t.pin_home() != DOCS);
        let here = here.map(|t| {
            let pin = if t.pin.is_some() || members.contains(&t.id) { "PIN " } else { "" };
            let page = t.url.trim_start_matches("https://").trim_end_matches(".example/");
            let live = if t.page.has_page() { " live" } else { "" };
            format!("{pin}{page}{live} <{} key {:?}>", t.id, t.pin_key)
        });
        out.push(format!("[{}]", here.collect::<Vec<_>>().join(", ")));
    }
    let inner = m.engine.inner.lock();
    let records = inner.scopes.values().flat_map(|scope| scope.records.iter());
    let records = records.filter(|(k, _)| k.starts_with("pin:t:") || k.starts_with("pinrow:"));
    let mut records: Vec<String> = records
        .map(|(k, r)| {
            let v = r.v.get("u").and_then(Value::as_str).map_or(r.v.to_string(), str::to_owned);
            format!("{k}={} @{} by {}", v.trim_start_matches("https://"), r.h, r.o.0)
        })
        .filter(|r| !r.contains("docs"))
        .collect();
    records.sort();
    format!("{} RECORDS {records:?}", out.join(" | "))
}

fn windows_of(m: &Mac) -> Vec<WindowId> {
    m.store.snapshot().windows.keys().cloned().collect()
}

fn mails_in(m: &Mac, window: &WindowId) -> Vec<TabId> {
    let s = m.store.snapshot();
    let members = pinned_group_members(&s.groups);
    let here = s.windows[window].tab_ids.iter();
    let loose = here.filter(|id| {
        let t = &s.tabs[*id];
        t.url == MAIL && t.pin.is_none() && !members.contains(&t.id)
    });
    loose.cloned().collect()
}

fn load(m: &Mac, tab: &TabId) -> TabId {
    let ids = ardia_state::ids::IdGen::with_launch(format!("w-{}", uuid::Uuid::new_v4().simple()));
    let loaded = m.store.edit(|s| {
        let now = ardia_state::store::now_ms();
        if s.tabs.get(tab)?.page.has_page() {
            return Some((s.clone(), tab.clone()));
        }
        if let Some((next, live)) = ardia_state::pin_share::handed_off(s, tab) {
            return Some((next.settled_after(s, now, &ids), live));
        }
        let mut next = s.clone();
        let t = Arc::make_mut(&mut next.tabs).get_mut(tab)?;
        Arc::make_mut(t).page = ardia_state::model::TabPage::LOADED;
        Some((next.settled_after(s, now, &ids), tab.clone()))
    });
    loaded.unwrap_or_else(|| tab.clone())
}

fn share_windows(m: &Mac, on: bool) {
    let patch = SettingsPatch::new().set("shareTabsAcrossWindows", on);
    edit(m, Action::UpdateSettings { patch, from_sync: false });
}

#[test]
fn trace_lost() {
    for (both_had_it, goes_on_in) in [(true, 0), (true, 1), (false, 0), (false, 1)] {
        let folder = tmp();
        let macs = [mac("pc-a"), mac("pc-b"), mac("pc-c")];
        let [a, b, c] = &macs;
        pin_and_folder(a);
        if both_had_it {
            pin_and_folder(b);
        } else {
            open_win(&b.store, &default_profile(), Some(OTHER));
        }
        share_windows(b, true);
        open_win(&b.store, &default_profile(), Some(OTHER));
        open_win(&c.store, &default_profile(), Some(OTHER));
        let path = pstr(folder.path());
        a.engine.turn_on(&path).unwrap();
        a.cycles(2);
        for m in [b, c] {
            m.engine.enter_phrase(&path, &a.words()).unwrap();
            settle(&[m, a]);
        }
        settle(&[a, b, c]);
        let say = |step: &str| println!("LOST both {both_had_it} in {goes_on_in} | {step} | B {} | noted {}", seen(b), noted(b));
        let windows = windows_of(b);
        let s = b.store.snapshot();
        for window in &windows {
            let mut own = s.windows[window].tab_ids.iter();
            let own = own.find(|id| s.tabs[*id].pin_home() == MAIL).cloned();
            load(b, &own.expect("the pin in every window"));
        }
        say("pinned");
        unpin_by_hand(c);
        settle(&[c, b]);
        say("removed");
        let mine = mails_in(b, &windows[goes_on_in]).first().cloned();
        let Some(mine) = mine else { println!("LOST none left"); continue };
        let mine = load(b, &mine);
        let update = PageUpdate { url: Some(CHANGED.into()), ..PageUpdate::default() };
        edit(b, Action::UpdatePage { tab: mine, update });
        settle(&[b, c]);
        say("moved on");
        share_windows(b, false);
        say("sharing off");
        settle(&[b, c]);
        say("sharing off, synced");
        wait_for_later_time(&macs);
        put_into(a, "Shelf");
        let tab = pinned_tab(a, MAIL);
        edit(a, Action::RemoveFromGroups { tabs: vec![tab.clone()] });
        edit(a, Action::SetPin { tab, pin: Some(TabPin::Row) });
        println!("LOST both {both_had_it} in {goes_on_in} | A brought it back | A {}", seen(a));
        for round in 0..5 {
            for m in [c, b, a] {
                m.cycles(1);
                println!("LOST both {both_had_it} in {goes_on_in} | round {round} after {} | A {}", m.name, seen(a));
                say(&format!("round {round} after {}", m.name));
            }
        }
        println!("LOST both {both_had_it} in {goes_on_in} | END pins A {:?} B {:?} C {:?}", pins(&a.store.snapshot()), pins(&b.store.snapshot()), pins(&c.store.snapshot()));
    }
}
