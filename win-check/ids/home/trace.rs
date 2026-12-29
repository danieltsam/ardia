
fn homes_told(m: &Mac) -> String {
    let s = m.store.snapshot();
    let members = pinned_group_members(&s.groups);
    let short = |url: &str| url.trim_start_matches("https://").trim_end_matches('/').to_owned();
    let mut tabs = Vec::new();
    for t in s.tabs.values().filter(|t| t.url != OTHER && t.pin_home() != DOCS) {
        let pin = if t.pin.is_some() || members.contains(&t.id) { "PIN " } else { "" };
        let folder = s.group_of(t.id.as_str()).map_or(String::new(), |g| format!(" in {}", g.name));
        let own = t.pinned_url.as_deref().map_or("-".to_owned(), short);
        let state = if t.page.has_page() { "live" } else if t.page.is_asleep() { "asleep" } else { "idle" };
        tabs.push(format!("{pin}{} own={own}{folder} {state} <{} {}>", short(&t.url), t.id, t.pin_key()));
    }
    let inner = m.engine.inner.lock();
    let mut records = Vec::new();
    for scope in inner.scopes.values() {
        for (k, r) in scope.records.iter().filter(|(k, _)| k.starts_with("pgh:") || k.starts_with("pin:t:")) {
            let v = r.v.get("u").and_then(Value::as_str).or(r.v.as_str()).map_or("GONE".to_owned(), short);
            if v.contains("docs") { continue; }
            let base = scope.base.get(k).map_or("none".to_owned(), |b| b.chars().filter(|c| *c != '"').take(44).collect());
            records.push(format!("{k}={v} by {} base {base}", &r.o.0[..4]));
        }
    }
    records.sort();
    format!("{tabs:?} RECORDS {records:?}")
}

#[test]
fn trace_homes() {
    for case in 0..144 {
        let [turned_off, shares, b_had_it] = [1, 2, 4].map(|bit| case & bit != 0);
        let on_b = ["open", "asleep", "closed"][case / 8 % 3];
        let (macs, folder) = three_with_a_folder(b_had_it, false);
        let [a, b, c] = &macs;
        let path = pstr(folder.path());
        if shares {
            let patch = ProfilePatch { sync_tabs: Some(true), ..ProfilePatch::default() };
            edit(a, Action::UpdateProfile { profile: default_profile(), patch });
            settle(&[a, b, c]);
            settle(&[a, b, c]);
        }
        let group = |m: &Mac| m.store.snapshot().group_of(pinned_tab(m, DOCS).as_str()).expect("Work").id.clone();
        edit(a, Action::DropIntoGroup { group: group(a), tabs: vec![pinned_tab(a, MAIL)] });
        settle(&[a, b, c]);
        let device = |m: &Mac| m.engine.doc.lock().device_id.clone().unwrap()[..4].to_owned();
        println!("HOME DEVICES case {case} a={} b={} c={}", device(a), device(b), device(c));
        let name = format!("HOME off {turned_off} | open tabs {shares} | b had it {b_had_it} | {on_b}");
        for m in &macs { println!("{name} | start | {} {}", m.name, homes_told(m)); }
        let left = pinned_tab(b, MAIL);
        edit(b, Action::ActivateTab { tab: left.clone() });
        if turned_off { a.engine.stop(false); }
        let tab = pinned_tab(a, MAIL);
        go_on(a, &tab, CHANGED, true);
        println!("{name} | A browsed | {} {}", a.name, homes_told(a));
        unpin_by_hand(c);
        settle(&[c, b]);
        if b.store.snapshot().tabs.contains_key(&left) {
            let tabs = vec![left.clone()];
            match on_b {
                "asleep" => {
                    let window = b.store.snapshot().tabs[&left].window_id.clone();
                    open(b, &window, OTHER);
                    edit(b, Action::SleepTabs { tabs });
                }
                "closed" => edit(b, Action::CloseTabs { tabs, last_closes_window: false }),
                _ => {}
            }
        }
        settle(&[b, c]);
        println!("{name} | removed | {} {}", b.name, homes_told(b));
        wait_for_later_time(&macs);
        let tab = pinned_tab(a, MAIL);
        let tabs = vec![tab.clone()];
        let how = "folder in the folder";
        if how != "folder in the folder" {
            edit(a, Action::RemoveFromGroups { tabs: tabs.clone() });
            edit(a, Action::SetPin { tab, pin: Some(TabPin::Row) });
        }
        if how != "loose row" {
            edit(a, Action::GroupTabs { tabs, name: "Again".to_owned(), pinned: true });
        }
        let name = format!("{name} | {how}");
        println!("{name} | A brings it back | {} {}", a.name, homes_told(a));
        if turned_off { a.engine.enter_phrase(&path, &c.words()).unwrap(); }
        let orders = ["abcabc", "abbcab", "accbac", "abcbca", "abcbcbca", "acbbca"];
        let order = orders[case / 24];
        let name = format!("{name} {order}");
        for (round, who) in order.chars().enumerate() {
            let m = match who { 'a' => a, 'b' => b, _ => c };
            m.cycles(1);
            for m in &macs { println!("{name} | {round}{who} | {} {}", m.name, homes_told(m)); }
        }
        settle(&[a, b, c]);
        settle(&[a, b, c]);
        let own: Vec<String> = macs.iter().map(|m| {
            let s = m.store.snapshot();
            let members = pinned_group_members(&s.groups);
            let pins = s.tabs.values().filter(|t| (t.pin.is_some() || members.contains(&t.id)) && t.pin_home() != DOCS);
            let pins: Vec<&str> = pins.map(|t| if t.pin_home() == MAIL { "right" } else { "WRONG" }).collect();
            format!("{} {pins:?}", m.name)
        }).collect();
        println!("{name} | END | {}", own.join(", "));
    }
}
