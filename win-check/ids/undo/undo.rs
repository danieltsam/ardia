
fn undo_row(way: usize) -> String {
    let [turned_off, b_had_it, moves_first, renames, by_b] = [1, 2, 4, 8, 16].map(|bit| way & bit != 0);
    let left = ["loaded", "asleep", "closed"][way / 32 % 3];
    let label = format!("off/on {turned_off} | b had it {b_had_it} | moved while away {moves_first} | then {} by {} | remover's tab {left}", if renames { "renamed" } else { "moved" }, if by_b { "b" } else { "a" });
    let (macs, folder) = three_with_a_folder(b_had_it, false);
    let [a, b, c] = &macs;
    let work = |m: &Mac| m.store.snapshot().group_of(pinned_tab(m, DOCS).as_str()).expect(DOCS).id.clone();
    let tab = pinned_tab(a, MAIL);
    edit(a, Action::DropIntoGroup { group: work(a), tabs: vec![tab.clone()] });
    settle(&[a, b, c]);
    let on_c = pinned_tab(c, MAIL);
    edit(c, Action::ActivateTab { tab: on_c.clone() });
    if left == "loaded" { go_on(c, &on_c, MAIL, true); }
    settle(&[c, a, b]);
    if turned_off { a.engine.stop(false); }
    unpin_by_hand(c);
    if left == "closed" { edit(c, Action::CloseTabs { tabs: vec![on_c.clone()], last_closes_window: false }); }
    settle(&[c, b]);
    wait_for_later_time(&macs);
    go_on(a, &tab, CHANGED, true);
    if moves_first { edit(a, Action::GroupTabs { tabs: vec![tab.clone()], name: "First".into(), pinned: true }); }
    if turned_off { a.engine.enter_phrase(&pstr(folder.path()), &c.words()).unwrap(); }
    sync_in_order(&macs, "abca");
    let look = |m: &Mac| {
        let s = m.store.snapshot();
        let members = pinned_group_members(&s.groups);
        let pins = s.tabs.values().filter(|t| (t.pin.is_some() || members.contains(&t.id)) && t.pin_home() != DOCS);
        pins.map(|t| format!("{}{}{}", if t.pin_home() == MAIL { "OWN" } else { "WRONG" }, if t.custom_title.is_some() { " NAMED" } else { "" }, s.group_of(t.id.as_str()).map_or(String::new(), |g| format!(" in {}", g.name)))).collect::<Vec<_>>().join("+")
    };
    let all = || macs.iter().map(look).collect::<Vec<_>>().join(" / ");
    let was_taken = macs.iter().find(|m| m.name == "pc-c").is_some_and(|m| { let s = m.store.snapshot(); let members = pinned_group_members(&s.groups); s.tabs.get(&on_c).is_some_and(|t| t.pin.is_some() || members.contains(&t.id)) });
    let before = all();
    let who = if by_b { b } else { a };
    let s = who.store.snapshot();
    let members = pinned_group_members(&s.groups);
    let Some(pin) = s.tabs.values().find(|t| members.contains(&t.id) && t.pin_home() != DOCS).map(|t| t.id.clone()) else { return format!("NO PIN | {label} | {before}") };
    if renames { edit(who, Action::RenameTab { tab: pin, title: Some("Post".into()) }); } else { edit(who, Action::GroupTabs { tabs: vec![pin], name: "Moved".into(), pinned: true }); }
    sync_in_order(&macs, if by_b { "bcab" } else { "acba" });
    for _ in 0..3 { sync_in_order(&macs, "abc"); }
    let after = all();
    let want = if renames { "NAMED" } else { "in Moved" };
    let kept = after.split(" / ").all(|one| one.contains(want));
    let right = after.split(" / ").all(|one| one.contains("OWN"));
    format!("{} | {} | {label} | taken {was_taken} | {before} -> {after}", if kept { "KEPT" } else { "UNDONE" }, if right { "address right" } else { "address wrong" })
}

#[test]
fn undo_rows() {
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| loop {
                let way = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if way >= 96 { break; }
                let row = std::panic::catch_unwind(|| undo_row(way)).unwrap_or_else(|_| format!("PANIC {way}"));
                println!("UNDO {way:02} {row}");
            });
        }
    });
}
