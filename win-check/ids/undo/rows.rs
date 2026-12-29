
fn sync_in_order(macs: &[Mac; 3], order: &str) {
    for who in order.bytes() {
        macs[usize::from(who - b'a')].cycles(1);
    }
}

const UNDO_ORDERS: [&str; 3] = ["aabca", "aacba", "aaca"];

fn undo_row(way: usize) -> String {
    let [turned_off, in_folder, b_had_it, renames] = [1, 2, 4, 8].map(|bit| way & bit != 0);
    let who = way / 16 % 3;
    let order = UNDO_ORDERS[way / 48 % 3];
    let state = ["loaded", "asleep", "idle"][way / 144];
    let name = ["a", "b", "c"];
    let label = format!("off/on {turned_off} | in a folder before {in_folder} | b had it {b_had_it} | {} by {} | order {order} {state}{}", if renames { "renamed" } else { "moved" }, name[who], "");
    let (macs, folder) = three_with_a_folder(b_had_it, false);
    let [a, b, c] = &macs;
    if in_folder { put_into(a, "Old"); }
    settle(&[a, b, c]);
    for m in [b, c] { let tab = pinned_tab(m, MAIL); if state == "idle" { edit(m, Action::ActivateTab { tab }); } else { go_on(m, &tab, MAIL, state == "loaded"); } }
    settle(&[c, a, b]);
    let left = [pinned_tab(b, MAIL), pinned_tab(c, MAIL)];
    if turned_off { a.engine.stop(false); }
    let tab = pinned_tab(a, MAIL);
    go_on(a, &tab, CHANGED, true);
    unpin_by_hand(c);
    settle(&[c, b]);
    wait_for_later_time(&macs);
    edit(a, Action::GroupTabs { tabs: vec![tab], name: "New".into(), pinned: true });
    if turned_off { a.engine.enter_phrase(&pstr(folder.path()), &c.words()).unwrap(); }
    sync_in_order(&macs, order);
    let pin_of = |m: &Mac| {
        let s = m.store.snapshot();
        let members = pinned_group_members(&s.groups);
        s.tabs.values().find(|t| (t.pin.is_some() || members.contains(&t.id)) && t.pin_home() != DOCS).cloned()
    };
    let look = |m: &Mac| pin_of(m).map_or("none".to_owned(), |t| format!("{}{} {}", if t.custom_title.is_some() { "NAMED " } else { "" }, m.store.snapshot().group_of(t.id.as_str()).map_or("loose".to_owned(), |g| g.name.clone()), t.url.trim_start_matches("https://")));
    let all = || macs.iter().map(look).collect::<Vec<_>>().join(" / ");
    let taken = [(b, &left[0]), (c, &left[1])].map(|(m, id)| pin_of(m).is_some_and(|t| t.id == *id));
    let before = all();
    let mover = &macs[who];
    let Some(pin) = pin_of(mover).map(|t| t.id.clone()) else { return format!("NO PIN | {label} | {before}") };
    wait_for_later_time(&macs);
    if renames { edit(mover, Action::RenameTab { tab: pin, title: Some("Post".into()) }); } else { edit(mover, Action::GroupTabs { tabs: vec![pin], name: "Moved".into(), pinned: true }); }
    mover.cycles(1);
    for _ in 0..4 { sync_in_order(&macs, "cba"); }
    let after = all();
    let want = if renames { "NAMED" } else { "Moved" };
    let kept = after.split(" / ").all(|one| one.contains(want));
    let on_c = pin_of(c).map(|t| t.id.clone());
    let went_on = on_c.is_some_and(|id| {
        go_on(c, &id, NEWS, true);
        for _ in 0..3 { sync_in_order(&macs, "cba"); }
        macs.iter().all(|m| {
            let inner = m.engine.inner.lock();
            inner.scopes.values().flat_map(|scope| scope.records.iter()).any(|(key, r)| key.starts_with(PIN_TAB) && r.v.get("u").and_then(Value::as_str) == Some(NEWS))
        })
    });
    format!("{} | {label} | taken b {} c {} | goes on {} | {before} -> {after}", if kept { "KEPT" } else { "UNDONE" }, taken[0], taken[1], if went_on { "SENT" } else { "NOT SENT" })
}

#[test]
fn undo_rows() {
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| loop {
                let way = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if way >= 432 { break; }
                let row = std::panic::catch_unwind(|| undo_row(way)).unwrap_or_else(|e| format!("PANIC {}", e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default().replace('\n', " ")));
                println!("UNDO {way:03} {row}");
            });
        }
    });
}
