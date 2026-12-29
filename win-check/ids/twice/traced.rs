
fn tell_row(rig: &Rig, step: &str) {
    let x = SPOTS[3];
    let short = |url: &str| url.trim_start_matches("https://").replace(".example", "").replace("/page", "");
    let mut out = String::new();
    for (n, name) in ["A", "B", "C"].iter().enumerate() {
        let s = rig.m[n].store.snapshot();
        let members = crate::adapters::pinned::pinned_members(&s);
        out += &format!(" {name}:");
        for w in s.windows.values() {
            let here = w.tab_ids.iter().filter_map(|id| s.tabs.get(id));
            let here = here.filter(|t| t.url == x || t.pin_home() == x || t.url == ELSEWHERE);
            let here = here.map(|t| {
                let folder = s.groups.values().filter(|g| g.tab_ids.contains(&t.id)).map(|g| g.name.clone()).collect::<Vec<_>>().join("/");
                let pin = if t.pin.is_some() || members.contains(&t.id) { format!("PIN({folder}) ") } else { String::new() };
                format!("{pin}{}{} <{}{}>", short(&t.url), if t.page.has_page() { " live" } else { "" }, t.id, t.pin_key.as_ref().map_or(String::new(), |k| format!(" key {k}")))
            });
            out += &format!("[{}]", here.collect::<Vec<_>>().join(", "));
        }
        let inner = rig.m[n].engine.inner.lock();
        for scope in inner.scopes.values() {
            for (k, r) in scope.records.iter().filter(|(k, _)| k.starts_with("pin:t:")) {
                let tab = k.trim_start_matches("pin:t:");
                let ours = r.v.get("u").and_then(serde_json::Value::as_str) == Some(x);
                let was = scope.base.get(k).is_some_and(|b| b.contains(x));
                if ours || was || r.v.is_null() { out += &format!(" {tab}={}@{}/{}{}", if r.v.is_null() { "GONE" } else { "x" }, &r.h[4..], &r.o.0[..4], if was { " base" } else { "" }); }
            }
        }
        drop(inner);
        out += &format!(" noted {}", noted_there(&rig.m[n].engine));
    }
    println!("ROW {step} |{out}");
}

fn traced_row(kind: usize, mode: usize, many: usize, asleep: bool, live: usize, route: usize, place: usize, d: usize, e: usize) -> String {
    ardia_state::store::set_ticks(0);
    let real = ardia_state::store::now_ms();
    ardia_state::store::set_ticks(real);
    let (mut rig, _first) = shelf_start(kind, false, 0);
    let turns = |rig: &Rig, n: usize, there: &[usize]| for round in 0..n { for d in there { rig.m[*d].cycles(1); tell_row(rig, &format!("round {round} {}", ["A", "B", "C"][*d])); } };
    let b = 3 - d - e;
    let x = SPOTS[3];
    let share = |rig: &Rig, on: bool| full(rig, b, Action::UpdateSettings { patch: ardia_state::settings::SettingsPatch::new().set("shareTabsAcrossWindows", on), from_sync: false }) && rig.m[b].store.snapshot().settings.share_tabs_across_windows == on;
    if (mode == 1 || mode == 3) && !share(&rig, true) { return "NOT REACHED switching on".into(); }
    while rig.windows(b).len() < many { open_win(&rig.m[b].store, &rig.p[b], Some(&format!("https://front{}.example/", rig.windows(b).len()))); }
    turns(&rig, 6, &[2, 1, 0]);
    let wins = rig.windows(b);
    let front = |rig: &Rig| full(rig, b, Action::FocusWindow { window: wins[0].clone() });
    front(&rig); tell_row(&rig, "START");
    if wins.iter().any(|w| window_pins(&rig.m[b].store.snapshot(), w, x) != 1) { return "NOT REACHED the pin in every window".into(); }
    let others: Vec<usize> = (0..3).filter(|n| *n != d).collect();
    if route == 0 { rig.m[d].engine.stop(false); }
    let Some(on_e) = rig.find(e, x) else { return "NOT REACHED pin".into() };
    if ordinary(&rig.m[b].store.snapshot(), &wins[0], x).is_empty() {
        for w in &wins {
            let s = rig.m[b].store.snapshot();
            let Some(own) = s.windows[w].tab_ids.iter().find(|id| s.tabs[*id].pin_home() == x).cloned() else { continue };
            if w == &wins[live] { make_live(&rig.m[b].store, &own); }
        }
    }
    tell_row(&rig, "LOADED"); full(&rig, e, Action::SetPin { tab: on_e, pin: None }); tell_row(&rig, "REMOVED");
    turns(&rig, 6, &others);
    let s = rig.m[b].store.snapshot();
    let left: Vec<usize> = wins.iter().map(|w| ordinary(&s, w, x).len()).collect();
    let mine = ordinary(&s, &wins[live], x).first().cloned().or_else(|| wins.iter().find_map(|w| ordinary(&s, w, x).first().cloned()));
    let Some(mine) = mine else { return "NOT REACHED no leftover tab".into() };
    let mine = make_live(&rig.m[b].store, &mine);
    let mut did = full(&rig, b, Action::UpdatePage { tab: mine, update: page_to(ELSEWHERE) }); tell_row(&rig, "MOVED ON");
    turns(&rig, 4, &others);
    if mode >= 2 { did &= share(&rig, mode == 2); tell_row(&rig, "SHARING OFF"); turns(&rig, 4, &others); }
    if asleep {
        for w in &wins {
            let s = rig.m[b].store.snapshot();
            let other = s.windows[w].tab_ids.iter().find(|id| s.tabs.get(*id).is_some_and(|t| t.url.contains("front") || t.url.contains("filler"))).cloned();
            if let Some(tab) = other { full(&rig, b, Action::ActivateTab { tab }); }
        }
        let s = rig.m[b].store.snapshot();
        let tabs: Vec<TabId> = wins.iter().flat_map(|w| ordinary(&s, w, ELSEWHERE)).collect();
        did &= full(&rig, b, Action::SleepTabs { tabs: tabs.clone() });
        did &= tabs.iter().all(|t| rig.m[b].store.snapshot().tabs.get(t).is_some_and(|t| !t.page.has_page()));
    }
    front(&rig);
    let look = |rig: &Rig| -> (Vec<[usize; 3]>, String) {
        let s = rig.m[b].store.snapshot();
        let n: Vec<[usize; 3]> = wins.iter().map(|w| [ordinary(&s, w, ELSEWHERE).len(), window_pins(&s, w, x), ordinary(&s, w, x).len()]).collect();
        let text: Vec<String> = wins.iter().zip(&n).map(|(w, n)| {
            let kinds: Vec<&str> = ordinary(&s, w, ELSEWHERE).iter().map(|id| match s.tabs[id].page.kind { ardia_state::model::PageKind::Idle => "idle", ardia_state::model::PageKind::Asleep => "asleep", ardia_state::model::PageKind::Frozen { .. } => "shown elsewhere", _ => "live" }).collect();
            format!("page {} pin {} X {} ({})", n[0], n[1], n[2], kinds.join("+"))
        }).collect();
        (n, text.join(" / "))
    };
    let (before, start) = look(&rig);
    let (was, before_link) = linked(&rig.m[b].store.snapshot(), &wins);
    let moved = rig.find(d, x).is_some_and(|t| match place { 0 => into(&rig, d, 3, &["Shelf"]) && loosened(&rig, d, 3), 1 => into(&rig, d, 3, &["Shelf"]), _ => full(&rig, d, Action::SetPin { tab: t, pin: Some(TabPin::TILE) }) });
    tell_row(&rig, "BROUGHT BACK");
    if route == 0 { let _ = rig.m[d].engine.enter_phrase(&pstr(rig.folder.path()), &rig.m[e].words()); }
    turns(&rig, 14, &[2, 1, 0]);
    let shares = rig.m[b].store.snapshot().settings.share_tabs_across_windows;
    let judge = |rig: &Rig| -> (Vec<&'static str>, String, String) {
        let (now, text) = look(rig);
        let (still, link) = linked(&rig.m[b].store.snapshot(), &wins);
        let away = [d, e].iter().any(|c| rig.m[*c].store.snapshot().tabs.values().any(|t| t.url == ELSEWHERE));
        let mut bad = Vec::new();
        if now.iter().all(|n| n[0] == 0) { bad.push("PAGE GONE"); } else {
            if now.iter().any(|n| n[0] > 1) { bad.push("PAGE TWICE IN A WINDOW"); }
            if now.iter().zip(&before).any(|(n, was)| n[0] < was[0]) { bad.push("PAGE MISSING IN A WINDOW"); }
            if shares && !still { bad.push("NOT LINKED"); }
        }
        if now.iter().any(|n| n[1] != 1) { bad.push("PIN NOT ONCE PER WINDOW"); }
        if away { bad.push("PAGE ON ANOTHER COMPUTER"); }
        (bad, text, link)
    };
    let (bad, after, after_link) = judge(&rig);
    turns(&rig, 10, &[2, 1, 0]);
    let more = look(&rig).1;
    for c in 0..3 { rig.restart(c); }
    turns(&rig, 8, &[2, 1, 0]);
    let same = wins.iter().all(|w| rig.m[b].store.snapshot().windows.contains_key(w));
    let (bad_end, end, end_link) = judge(&rig);
    let pins: Vec<usize> = (0..3).map(|c| pins_at(&rig, c, x)).collect();
    let verdict = if !did || !moved || before.iter().all(|n| n[0] == 0) || !same { "NOT REACHED".to_owned() } else if pins == [0, 0, 0] { "pin stays removed".to_owned() } else if bad.is_empty() && bad_end.is_empty() { "right".to_owned() } else if bad == bad_end { bad.join(" + ") } else { format!("{} THEN AFTER A RESTART {}", if bad.is_empty() { "right".into() } else { bad.join(" + ") }, if bad_end.is_empty() { "right".into() } else { bad_end.join(" + ") }) };
    let name = |c: usize| ["A", "B", "C"][c];
    format!("{verdict} | {} | {} | {many} windows | {} | {} | {} | {} | {} removes, {} brings it back, windows on {} | X LEFT {left:?} did {did} moved {moved} | START {start} | LINKED BEFORE {was} {before_link} | AFTER {after} | LINK {after_link} | 10 MORE {more} | RESTART {end} | LINK {end_link} | SHARES {shares}/{} | PINS {pins:?}", ["only A had X before", "old keys", "old keys, C changed a page", "A and B had X before"][kind], SHARING[mode], if asleep { "asleep" } else { "awake" }, if live == 0 { "used in the front window" } else { "used in the other window" }, ["sync off and on", "only offline"][route], ["loose row", "into Shelf", "Top App"][place], name(e), name(d), name(b), rig.m[b].store.snapshot().settings.share_tabs_across_windows)
}

#[test]
fn trace_one_row() {
    println!("ROW END {}", traced_row(1, 3, 2, false, 1, 1, 0, 0, 2));
}
